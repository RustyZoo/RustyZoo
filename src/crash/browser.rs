//! The web build's way out: a report goes through the browser's `fetch`, the only network a page
//! has (`web/report.js`, a library of the link). A post is started, then asked for until the
//! answer is in; the page is never blocked.

use crate::mcp::json::Json;

unsafe extern "C" {
    /// Starts to post `body` as the JSON `request` says; gives the number to ask the answer by.
    fn rustyzoo_post_start(
        request: *const u8,
        request_length: usize,
        body: *const u8,
        body_length: usize,
    ) -> i32;

    /// The answer of the post `id`: -1 while it goes on, 0 when the server took it, else the
    /// length of the reason put in `why`.
    fn rustyzoo_post_poll(id: i32, why: *mut u8, why_capacity: usize) -> i32;
}

/// The longest reason kept.
const WHY: usize = 300;

/// A post that goes on in the browser.
pub struct Posting(i32);

/// Posts `body` to `url` with these `Name: value` header lines, waiting at most `seconds` in all
/// (0: no limit). Any status but 2xx is an error.
pub fn start(url: &str, headers: &[String], seconds: u32, body: &[u8]) -> Posting {
    let request = Json::obj([
        ("url", Json::text(url)),
        (
            "headers",
            Json::Arr(headers.iter().map(Json::text).collect()),
        ),
        ("seconds", Json::Num(seconds.into())),
    ])
    .to_string();
    // SAFETY: the pointers are valid for their length for the call, which copies the request and
    // the body.
    Posting(unsafe {
        rustyzoo_post_start(request.as_ptr(), request.len(), body.as_ptr(), body.len())
    })
}

impl Posting {
    /// The answer, if it is in.
    pub fn poll(&mut self) -> Option<Result<(), String>> {
        let mut why = [0u8; WHY];
        // SAFETY: `why` is valid for `WHY` bytes, a NUL included, which the call writes at most.
        let answer = unsafe { rustyzoo_post_poll(self.0, why.as_mut_ptr(), WHY) };
        match usize::try_from(answer) {
            Err(_) => None,
            Ok(0) => Some(Ok(())),
            Ok(n) => Some(Err(String::from_utf8_lossy(&why[..n.min(WHY)])
                .trim_end_matches('\0')
                .into())),
        }
    }
}
