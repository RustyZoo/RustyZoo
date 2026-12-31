//! `make-ani`: the pictures of a folder become an animation set, its sprite files and its palette.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use super::{CliError, Report};
use rustyzoo::Framebuffer;
use rustyzoo::sprite::{self, MAX_DIMENSION, Picture};

/// The flags after the output folder: the name of the set, the delay and the anchor.
pub struct Flags {
    name: String,
    delay_ms: u32,
    anchor: Option<(i32, i32)>,
}

/// The time of a frame when `--delay` is not given: the one most files of the game have.
const DEFAULT_DELAY_MS: u32 = 125;

impl Flags {
    pub fn parse(mut flags: &[&str]) -> Result<Flags, CliError> {
        let (mut name, mut delay_ms, mut anchor) = (None, DEFAULT_DELAY_MS, None);
        while let [flag, value, rest @ ..] = flags {
            flags = rest;
            match *flag {
                "--name" => name = Some(value.to_string()),
                "--delay" => {
                    delay_ms = value.parse().ok().filter(|&ms| ms > 0).ok_or_else(|| {
                        format!("--delay {value}: give milliseconds from 1 to {}", u32::MAX)
                    })?
                }
                "--anchor" => {
                    anchor = value
                        .split_once(',')
                        .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))
                        .ok_or_else(|| format!("--anchor {value}: give X,Y in pixels"))?
                        .into()
                }
                _ => return Err(CliError::Usage),
            }
        }
        match (flags, name) {
            ([], Some(name)) => Ok(Flags {
                name,
                delay_ms,
                anchor,
            }),
            _ => Err(CliError::Usage),
        }
    }
}

/// Reads the PNG pictures of `pictures` and writes the set into its folder of `out`, which must be
/// empty or not exist yet.
pub fn make_ani(pictures: &Path, out: &Path, flags: &Flags) -> Result<(), CliError> {
    let pictures = read_pictures(pictures)?;
    let files = sprite::make_ani(&flags.name, &pictures, flags.delay_ms, flags.anchor)?;
    let set = out.join(&flags.name);
    if set.exists() && (!set.is_dir() || fs::read_dir(&set)?.next().is_some()) {
        return Err(format!(
            "{} is not empty: delete it to make the set again",
            set.display()
        )
        .into());
    }
    let mut report = Report::new();
    for (member, bytes) in &files {
        let path = out.join(member);
        let folder = path.parent().unwrap_or(out);
        fs::create_dir_all(folder)
            .and_then(|()| fs::write(&path, bytes))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        report.line(format_args!("{member}: {} bytes", bytes.len()));
    }
    report.finish()
}

/// Every `.png` file of the folder, by name, as its name without the extension and its pixels.
fn read_pictures(folder: &Path) -> Result<Vec<Picture>, CliError> {
    let entries = fs::read_dir(folder)
        .map_err(|e| format!("cannot read the folder {}: {e}", folder.display()))?;
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(".png"))
        .collect();
    names.sort();
    if names.is_empty() {
        return Err(format!("no .png picture in {}", folder.display()).into());
    }
    names
        .into_iter()
        .map(|name| {
            let picture = decode(&folder.join(&name)).map_err(|e| format!("{name}: {e}"))?;
            Ok((name[..name.len() - 4].to_string(), picture))
        })
        .collect()
}

/// The pixels of a PNG file as RGBA. Fails on a file that is not a PNG, or too large.
fn decode(path: &Path) -> Result<Framebuffer, Box<dyn std::error::Error>> {
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path)?));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info()?;
    let info = reader.info();
    if info.width.max(info.height) > u32::from(MAX_DIMENSION) {
        return Err(format!("larger than {MAX_DIMENSION} pixels").into());
    }
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("too large")?];
    let frame = reader.next_frame(&mut buffer)?;
    let (width, height) = (frame.width as usize, frame.height as usize);
    let data = &buffer[..frame.buffer_size()];
    let rgba = |channels: usize, color: fn(&[u8]) -> [u8; 4]| -> Vec<u8> {
        data.chunks_exact(channels).flat_map(color).collect()
    };
    let pixels = match frame.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => rgba(3, |p| [p[0], p[1], p[2], 255]),
        png::ColorType::Grayscale => rgba(1, |p| [p[0], p[0], p[0], 255]),
        png::ColorType::GrayscaleAlpha => rgba(2, |p| [p[0], p[0], p[0], p[1]]),
        png::ColorType::Indexed => return Err("a palette picture that cannot be expanded".into()),
    };
    debug_assert_eq!(pixels.len(), width * height * 4);
    Ok(Framebuffer {
        width: width as u32,
        height: height as u32,
        pixels,
    })
}
