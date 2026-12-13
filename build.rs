// Lists the player changelog (`changelog/<version>.en.md` with its `.fr.md`) for `src/changelog.rs`
// to embed; windows also puts the application icon in the .exe (Explorer, taskbar). A missing icon
// or a changelog file without its pair fails the build.
use std::{env, fs, path::Path};

fn main() {
    for f in [
        "rustyzoo.rc",
        "packaging/icon/rustyzoo.ico",
        "build.rs",
        "web/report.js",
    ] {
        println!("cargo:rerun-if-changed={f}");
    }
    println!("cargo:rerun-if-changed=changelog");
    let root = env::current_dir().unwrap();
    let mut versions: Vec<String> = fs::read_dir("changelog")
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".en.md").map(String::from))
        .collect();
    versions.sort();
    let mut list = String::from("const FILES: &[(&str, &str, &str)] = &[\n");
    for v in &versions {
        let at = |lang: &str| root.join("changelog").join(format!("{v}.{lang}.md"));
        assert!(at("fr").exists(), "changelog/{v}.fr.md is missing");
        list += &format!(
            "    ({v:?}, include_str!({:?}), include_str!({:?})),\n",
            at("en"),
            at("fr")
        );
    }
    list += "];\n";
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("changelog.rs"),
        list,
    )
    .unwrap();
    #[cfg(windows)]
    embed_resource::compile_for_everything("rustyzoo.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
