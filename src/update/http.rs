//! The HTTPS client of the updater and of the trial downloads.

use std::io::Read;
#[cfg(not(target_os = "emscripten"))]
use std::time::Duration;

#[cfg(not(target_os = "emscripten"))]
use super::{DOWNLOAD_SECONDS, REDIRECTS, STALL, Stalling, VERSION};
#[cfg(not(target_os = "emscripten"))]
use crate::stats;

/// The HTTPS client of the updater: `seconds` in all (0: no limit), a few redirects, HTTPS only
/// unless `https_only` is off (tests). Looking up the host, connecting and waiting for the answer
/// each give up after [`STALL`], so a server that never answers fails the try (and the mirror
/// gets its turn) instead of holding it for `seconds`.
#[cfg(not(target_os = "emscripten"))]
pub(crate) fn http(
    seconds: u32,
    https_only: bool,
) -> impl Fn(&str) -> Result<Box<dyn Read>, String> {
    client(seconds, https_only, STALL)
}

#[cfg(not(target_os = "emscripten"))]
fn client(
    seconds: u32,
    https_only: bool,
    phase: Duration,
) -> impl Fn(&str) -> Result<Box<dyn Read>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global((seconds > 0).then(|| Duration::from_secs(seconds.into())))
        .timeout_resolve(Some(phase))
        .timeout_connect(Some(phase))
        .timeout_recv_response(Some(phase))
        .max_redirects(REDIRECTS)
        .https_only(https_only)
        .user_agent(stats::user_agent(
            VERSION,
            std::env::consts::OS,
            std::env::consts::ARCH,
        ))
        .build()
        .into();
    move |url| {
        let response = agent.get(url).call().map_err(|e| e.to_string())?;
        let body = response.into_body().into_reader();
        Ok(if seconds == DOWNLOAD_SECONDS {
            Box::new(Stalling::new(body, STALL))
        } else {
            Box::new(body)
        })
    }
}

/// The web build has no network.
#[cfg(target_os = "emscripten")]
pub(crate) fn http(_: u32, _: bool) -> impl Fn(&str) -> Result<Box<dyn Read>, String> {
    |_: &str| Err(crate::crash::NO_NETWORK.to_string())
}

#[cfg(all(test, not(target_os = "emscripten")))]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_server_that_never_answers_fails_the_try_instead_of_holding_it() {
        // It takes the connection and says nothing, for the whole test.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (kept, held) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = kept.send(stream);
            }
        });
        // The download client has an hour in all: only the wait for the answer can end this.
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let get = client(DOWNLOAD_SECONDS, false, Duration::from_millis(300));
            let _ = tx.send(get(&url).map(drop));
        });
        let ended = rx.recv_timeout(Duration::from_secs(10));
        assert!(ended.is_ok_and(|r| r.is_err()), "the try is still waiting");
        drop(held);
    }
}
