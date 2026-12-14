//! The web build's way out: a report goes through the browser's `fetch`, the only network a page
//! has (`web/report.js`, a library of the link). The call is suspended by JSPI until the answer is
//! in.

use crate::mcp::json::Json;

unsafe extern "C" {
    /// Posts `body` as the JSON `request` says; gives 0, or the length of the reason put in `why`.
    fn rustyzoo_post(
        request: *const u8,
        request_length: usize,
        body: *const u8,
        body_length: usize,
        why: *mut u8,
        why_capacity: usize,
    ) -> usize;
}

/// The longest reason kept.
const WHY: usize = 300;

/// Posts `body` to `url` with these `Name: value` header lines, waiting at most `seconds` in all
/// (0: no limit). Any status but 2xx is an error.
pub fn post(url: &str, headers: &[String], seconds: u32, body: &[u8]) -> Result<(), String> {
    let request = Json::obj([
        ("url", Json::text(url)),
        (
            "headers",
            Json::Arr(headers.iter().map(Json::text).collect()),
        ),
        ("seconds", Json::Num(seconds.into())),
    ])
    .to_string();
    let mut why = [0u8; WHY];
    // SAFETY: every pointer is valid for its length for the call, which only reads the request and
    // the body and writes at most `WHY` bytes (a NUL included) in `why`.
    let length = unsafe {
        rustyzoo_post(
            request.as_ptr(),
            request.len(),
            body.as_ptr(),
            body.len(),
            why.as_mut_ptr(),
            WHY,
        )
    };
    match length {
        0 => Ok(()),
        n => Err(String::from_utf8_lossy(&why[..n.min(WHY)])
            .trim_end_matches('\0')
            .into()),
    }
}
