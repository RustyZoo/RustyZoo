//! Extracts the game from a trial installer with the cabinet reader of the engine.
//! Usage: cargo run --release --example extract_installer -- <installer.exe> <dir>
//! (ci/check-cab.sh compares the result with the tree that 7-Zip extracts).

use std::path::Path;
use std::process::ExitCode;

use rustyzoo::trials::cab::{self, Cab};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let [_, exe, dir] = args.as_slice() else {
        eprintln!("usage: extract_installer <installer.exe> <dir>");
        return ExitCode::from(2);
    };
    let result = std::fs::read(exe)
        .map_err(|e| e.to_string())
        .and_then(|bytes| {
            let cab = cab::from_installer(&bytes).map_err(|e| e.to_string())?;
            Cab::new(cab)
                .and_then(|c| c.extract_to(Path::new(dir), &|| false))
                .map_err(|e| e.to_string())
        });
    match result {
        Ok(n) => {
            println!("{n} files");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
