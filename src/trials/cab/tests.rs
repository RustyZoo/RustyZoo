use super::*;

fn put16(v: &mut [u8], at: usize, value: u16) {
    v[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

/// One folder: its compression type, and its data blocks as (stored bytes, uncompressed size).
pub(crate) type Blocks = Vec<(Vec<u8>, usize)>;
/// One file: name, attributes, folder, offset in the folder, size.
pub(crate) type File<'a> = (&'a [u8], u16, u16, u32, u32);

/// A cabinet: header, folders, files, data blocks (the checksums are zero, which means none).
pub(crate) fn build(folders: &[(u16, Blocks)], files: &[File]) -> Vec<u8> {
    let names: usize = files.iter().map(|f| 16 + f.0.len() + 1).sum();
    let first_file = HEADER + 8 * folders.len();
    let data_at = first_file + names;
    let mut head = Vec::new();
    let mut body = Vec::new();
    for (kind, blocks) in folders {
        head.extend((data_at + body.len()).to_le_bytes()[..4].iter());
        head.extend((blocks.len() as u16).to_le_bytes());
        head.extend(kind.to_le_bytes());
        for (packed, size) in blocks {
            body.extend([0u8; 4]);
            body.extend((packed.len() as u16).to_le_bytes());
            body.extend((*size as u16).to_le_bytes());
            body.extend(packed);
        }
    }
    let mut list = Vec::new();
    for (name, attr, folder, offset, size) in files {
        list.extend(size.to_le_bytes());
        list.extend(offset.to_le_bytes());
        list.extend(folder.to_le_bytes());
        list.extend([0u8; 4]);
        list.extend(attr.to_le_bytes());
        list.extend(*name);
        list.push(0);
    }
    let mut cab = b"MSCF\0\0\0\0\0\0\0\0\0\0\0\0".to_vec();
    cab.extend((first_file as u32).to_le_bytes());
    cab.extend([0u8; 4]);
    cab.extend([3, 1]);
    cab.extend((folders.len() as u16).to_le_bytes());
    cab.extend((files.len() as u16).to_le_bytes());
    cab.extend([0u8; 6]);
    cab.extend(head);
    cab.extend(list);
    cab.extend(body);
    let len = cab.len() as u32;
    cab[8..12].copy_from_slice(&len.to_le_bytes());
    cab
}

/// A stored folder cut into blocks of `cut` bytes.
pub(crate) fn stored(data: &[u8], cut: usize) -> (u16, Blocks) {
    (0, data.chunks(cut).map(|c| (c.to_vec(), c.len())).collect())
}

/// An LZX stream of one uncompressed block (the format has no shorter way to write a few bytes
/// by hand): no E8 translation, block type 3 and a 24-bit size, the three repeat offsets, and the
/// bytes padded to an even count.
fn lzx_raw(data: &[u8]) -> Vec<u8> {
    let n = data.len() as u32;
    let mut v = Vec::new();
    v.extend(
        (0b0011u16 << 12 | (n >> 12) as u16)
            .to_be_bytes()
            .iter()
            .rev(),
    );
    v.extend((((n & 0xFFF) << 4) as u16).to_be_bytes().iter().rev());
    for r in [1u32, 1, 1] {
        v.extend(r.to_le_bytes());
    }
    v.extend(data);
    if data.len() % 2 == 1 {
        v.push(0);
    }
    v
}

const LZX_32K: u16 = 3 | 15 << 8;

pub(crate) fn one(files: &[File], folder: &(u16, Blocks)) -> Vec<u8> {
    build(std::slice::from_ref(folder), files)
}

#[test]
fn stored_files_across_blocks_and_folders() {
    let first = b"hello world, a cabinet";
    let second = b"second folder";
    let cab = build(
        &[stored(first, 5), stored(second, 100)],
        &[
            (b"a.txt", 0, 0, 0, 5),
            (b"sub\\dir\\b.txt", 0, 0, 5, 12),
            (b"empty", 0, 0, 17, 0),
            (b"caf\xe9.txt", 0, 0, 17, 5),
            (b"\xc3\xa9\xe2\x82\xac.txt", NAME_IS_UTF8, 1, 0, 13),
        ],
    );
    let parsed = Cab::new(&cab).unwrap();
    let names: Vec<&str> = parsed.entries().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(
        names,
        [
            "a.txt",
            "sub/dir/b.txt",
            "empty",
            "caf\u{e9}.txt",
            "\u{e9}\u{20ac}.txt"
        ]
    );
    let all = parsed.extract().unwrap();
    assert_eq!(all[0].1, b"hello");
    assert_eq!(all[1].1, b" world, a ca");
    assert_eq!(all[2].1, b"");
    assert_eq!(all[3].1, b"binet");
    assert_eq!(all[4].1, second);
    assert_eq!(parsed.file("SUB\\DIR/b.TXT").unwrap(), b" world, a ca");
    assert!(parsed.file("missing").is_err());
}

#[test]
fn extract_to_a_folder_recreates_subfolders() {
    let cab = one(
        &[(b"x.txt", 0, 0, 0, 1), (b"d\\e\\y.txt", 0, 0, 1, 2)],
        &stored(b"abc", 2),
    );
    let dir = std::env::temp_dir().join(format!("rustyzoo-cab-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(
        Cab::new(&cab).unwrap().extract_to(&dir, &|| false).unwrap(),
        2
    );
    assert_eq!(fs::read(dir.join("x.txt")).unwrap(), b"a");
    assert_eq!(fs::read(dir.join("d/e/y.txt")).unwrap(), b"bc");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn lzx_blocks_decode_and_one_file_stops_early() {
    // The second block is not LZX: the first file is read without it, the rest fails.
    let folder = (LZX_32K, vec![(lzx_raw(b"hello"), 5), (vec![0xFF; 20], 3)]);
    let cab = one(&[(b"a", 0, 0, 0, 5), (b"b", 0, 0, 5, 3)], &folder);
    let parsed = Cab::new(&cab).unwrap();
    assert_eq!(parsed.file("a").unwrap(), b"hello");
    assert!(parsed.file("b").is_err());
    assert!(parsed.extract().is_err());
    let good = (LZX_32K, vec![(lzx_raw(b"odd len"), 7)]);
    let cab = one(&[(b"a", 0, 0, 0, 7)], &good);
    assert_eq!(Cab::new(&cab).unwrap().extract().unwrap()[0].1, b"odd len");
}

#[test]
fn unsafe_names_are_refused() {
    for name in [
        &b"..\\x"[..],
        b"a\\..\\b",
        b"\\abs",
        b"/abs",
        b"C:\\x",
        b"c:x",
        b"a\\\\b",
        b"a\\",
        b".",
        b"a.",
        b"a ",
        b"a\\b:c",
        b"a|b",
        b"a\x01b",
        b"",
    ] {
        let cab = one(&[(name, 0, 0, 0, 1)], &stored(b"x", 1));
        let err = Cab::new(&cab)
            .err()
            .unwrap_or_else(|| panic!("{name:?} accepted"));
        assert!(
            err.to_string().contains("unsafe file name"),
            "{name:?}: {err}"
        );
    }
    // Not valid UTF-8 under the UTF-8 attribute.
    let cab = one(&[(b"\xff", NAME_IS_UTF8, 0, 0, 1)], &stored(b"x", 1));
    assert!(Cab::new(&cab).is_err());
}

#[test]
fn unsupported_and_damaged_cabinets_give_errors() {
    let good = one(&[(b"a", 0, 0, 0, 1)], &stored(b"x", 1));
    assert!(Cab::new(&good).is_ok());
    let damaged = |at: usize, value: u16| {
        let mut c = good.clone();
        put16(&mut c, at, value);
        Cab::new(&c).err().map(|e| e.to_string())
    };
    assert!(damaged(30, 1).unwrap().contains("spans"));
    assert!(damaged(30, 2).unwrap().contains("spans"));
    assert!(damaged(30, 4).unwrap().contains("reserved"));
    assert!(damaged(24, 0x0201).unwrap().contains("1.3"));
    assert!(damaged(26, 0xFFFF).is_some()); // more folders than the cabinet holds
    assert!(damaged(HEADER + 6, 1).unwrap().contains("compression type")); // MSZIP
    assert!(damaged(HEADER + 6, 2).unwrap().contains("compression type")); // Quantum
    assert!(damaged(HEADER + 6, 3 | 22 << 8).unwrap().contains("window"));
    assert!(damaged(HEADER + 6, 3 | 14 << 8).unwrap().contains("window"));
    let file = HEADER + 8;
    assert!(
        damaged(file + 8, 0xFFFD)
            .unwrap()
            .contains("another cabinet")
    );
    assert!(
        damaged(file + 8, 0xFFFF)
            .unwrap()
            .contains("another cabinet")
    );
    assert!(
        damaged(file + 8, 1)
            .unwrap()
            .contains("folder that does not exist")
    );
    // Truncated at every length, and a wrong signature.
    for n in 0..good.len() {
        assert!(
            Cab::new(&good[..n]).is_err() || Cab::new(&good[..n]).unwrap().extract().is_err(),
            "{n}"
        );
    }
    let mut c = good.clone();
    c[0] = b'X';
    assert!(Cab::new(&c).is_err());
    // A name longer than the format allows.
    let cab = one(&[(&[b'a'; 300], 0, 0, 0, 1)], &stored(b"x", 1));
    assert!(
        Cab::new(&cab)
            .err()
            .unwrap()
            .to_string()
            .contains("too long")
    );
}

#[test]
fn files_out_of_order_or_past_the_data_give_errors() {
    let data = stored(b"abcd", 4);
    let cab = one(&[(b"a", 0, 0, 2, 2), (b"b", 0, 0, 0, 2)], &data);
    assert!(Cab::new(&cab).unwrap().extract().is_err());
    let cab = one(&[(b"a", 0, 0, 0, 5)], &data);
    assert!(Cab::new(&cab).unwrap().extract().is_err());
    let cab = one(&[(b"a", 0, 0, 1, 2)], &data);
    assert!(Cab::new(&cab).unwrap().extract().is_err());
    // A stored block whose two sizes differ, and a block bigger than 32 KiB.
    let cab = one(&[(b"a", 0, 0, 0, 1)], &(0, vec![(b"ab".to_vec(), 1)]));
    assert!(Cab::new(&cab).unwrap().extract().is_err());
    let cab = one(&[(b"a", 0, 0, 0, 1)], &(0, vec![(vec![0; 40000], 40000)]));
    assert!(Cab::new(&cab).unwrap().extract().is_err());
    // A block count larger than the data.
    let mut cab = one(&[(b"a", 0, 0, 0, 2)], &stored(b"x", 1));
    put16(&mut cab, HEADER + 4, 9);
    assert!(Cab::new(&cab).and_then(|c| c.extract()).is_err());
}

#[test]
fn an_installer_without_the_resource_gives_an_error() {
    let err = from_installer(&crate::pe::tests::sample()).unwrap_err();
    assert!(err.to_string().contains("CABFILE"));
    assert!(from_installer(b"not a PE file").is_err());
}

#[test]
fn names_equal_ignoring_case_are_refused() {
    let data = stored(b"xy", 2);
    let cab = one(&[(b"A.txt", 0, 0, 0, 1), (b"a.TXT", 0, 0, 1, 1)], &data);
    assert!(Cab::new(&cab).is_err());
    let cab = one(&[(b"a.txt", 0, 0, 0, 1), (b"a.txt", 0, 0, 1, 1)], &data);
    assert!(Cab::new(&cab).is_err());
}

#[test]
fn windows_device_names_are_refused() {
    for name in [
        &b"con"[..],
        b"NUL.txt",
        b"sub\\aux",
        b"Com1",
        b"lpt9.x",
        b"prn.a.b",
    ] {
        let cab = one(&[(name, 0, 0, 0, 1)], &stored(b"x", 1));
        assert!(Cab::new(&cab).is_err(), "{name:?} accepted");
    }
    for name in [&b"com0"[..], b"console", b"com10", b"lpt"] {
        let cab = one(&[(name, 0, 0, 0, 1)], &stored(b"x", 1));
        assert!(Cab::new(&cab).is_ok(), "{name:?} refused");
    }
}

#[test]
fn folders_sharing_their_data_are_refused() {
    let n = 2000usize;
    let data = vec![7u8; 30000];
    let names: Vec<Vec<u8>> = (0..n).map(|i| format!("f{i}").into_bytes()).collect();
    let files: Vec<File> = names
        .iter()
        .enumerate()
        .map(|(i, nm)| (nm.as_slice(), 0u16, i as u16, 0u32, 30000u32))
        .collect();
    let folders: Vec<(u16, Blocks)> = (0..n).map(|_| stored(&data, 30000)).collect();
    let mut cab = build(&folders, &files);
    let first = [
        cab[HEADER],
        cab[HEADER + 1],
        cab[HEADER + 2],
        cab[HEADER + 3],
    ];
    for i in 0..n {
        cab[HEADER + i * 8..HEADER + i * 8 + 4].copy_from_slice(&first);
    }
    assert!(Cab::new(&cab).is_err());
}

#[test]
fn total_size_is_bounded() {
    let data = stored(b"xy", 2);
    let big = u32::MAX;
    let cab = one(&[(b"a", 0, 0, 0, big), (b"b", 0, 0, big, big)], &data);
    assert!(Cab::new(&cab).is_err());
}
