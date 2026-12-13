//! The web build's way out: a report goes through the page's `fetch` (`web/report.js`), the only
//! network a browser gives. The body is left in a file of the page's memory file system, the page
//! starts the request, and the engine waits for the answer, suspended by JSPI at each sleep.

use std::ffi::{CStr, CString, c_char};
use std::time::{Duration, Instant};

use crate::mcp::json::Json;

unsafe extern "C" {
    fn emscripten_run_script_string(script: *const c_char) -> *const c_char;
    fn emscripten_sleep(ms: u32);
}

/// Where the body waits for the page.
const BODY: &str = "/tmp/rustyzoo-post";

/// The pause between two looks at the answer, in milliseconds.
const LOOK: u32 = 50;

/// Runs `script` in the page and gives the text it returns.
fn ask(script: &str) -> String {
    let script = CString::new(script.replace('\0', "")).unwrap_or_default();
    // SAFETY: the script is a NUL-terminated string; the page's answer is a NUL-terminated string
    // that lives until the next call, and is copied at once.
    unsafe {
        let answer = emscripten_run_script_string(script.as_ptr());
        if answer.is_null() {
            String::new()
        } else {
            CStr::from_ptr(answer).to_string_lossy().into_owned()
        }
    }
}

/// Posts `body` to `url` with these `Name: value` header lines, waiting at most `seconds` in all
/// (0: no limit). Any status but 2xx is an error.
pub fn post(url: &str, headers: &[String], seconds: u32, body: &[u8]) -> Result<(), String> {
    std::fs::write(BODY, body).map_err(|e| e.to_string())?;
    let request = Json::obj([
        ("url", Json::text(url)),
        ("headers", Json::Arr(headers.iter().map(Json::text).collect())),
        ("seconds", Json::Num(seconds.into())),
        ("file", Json::text(BODY)),
    ]);
    // A page without the hook gives an error at once.
    let started = ask(&format!(
        "typeof rustyzooPost == 'function' ? (rustyzooPost({request}), 'ok') : ''"
    ));
    let result = if started == "ok" {
        wait(seconds)
    } else {
        Err("the page cannot send reports".into())
    };
    let _ = std::fs::remove_file(BODY);
    result
}

/// Looks at the page's answer until it comes: the request ends by itself after `seconds`, and the
/// engine gives up a few seconds later.
fn wait(seconds: u32) -> Result<(), String> {
    let limit = (seconds > 0).then(|| Instant::now() + Duration::from_secs(u64::from(seconds) + 5));
    loop {
        match ask("rustyzooPostState()").as_str() {
            "" => {}
            "ok" => return Ok(()),
            why => return Err(why.into()),
        }
        if limit.is_some_and(|l| Instant::now() >= l) {
            return Err("no answer".into());
        }
        // SAFETY: with JSPI the sleep suspends the engine and gives the browser its turn.
        unsafe { emscripten_sleep(LOOK) };
    }
}
