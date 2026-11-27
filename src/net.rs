//! Fetching, politely: one agent with a generic name, bounded waits, a pause between requests to the same host,
//! and a few retries when a server says it is busy.

use std::io::Read;
use std::time::Duration;

pub const AGENT: &str = concat!("esim-data/", env!("CARGO_PKG_VERSION"));

/// One agent for the whole run, so requests to the same host share a connection. Some servers reset a client
/// that opens a new connection for every request.
pub fn agent() -> ureq::Agent {
    static A: std::sync::OnceLock<ureq::Agent> = std::sync::OnceLock::new();
    A.get_or_init(|| ureq::AgentBuilder::new().user_agent(AGENT).timeout_connect(Duration::from_secs(30)).timeout(Duration::from_secs(600)).build()).clone()
}

fn body(r: ureq::Response) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    r.into_reader().take(2 << 30).read_to_end(&mut v).map_err(|e| format!("reading the answer: {e}"))?;
    Ok(v)
}

pub fn get(url: &str) -> Result<Vec<u8>, String> {
    let a = agent();
    let mut last = String::new();
    for attempt in 0..4 {
        if attempt > 0 { std::thread::sleep(Duration::from_secs(8 * attempt)); }
        match a.get(url).call() {
            Ok(r) => return body(r),
            Err(ureq::Error::Status(c, _)) if c == 429 || c >= 500 => last = format!("{url}: status {c}"),
            Err(ureq::Error::Status(c, _)) => return Err(format!("{url}: status {c}")),
            Err(e) => last = format!("{url}: {e}"),
        }
    }
    Err(last)
}

/// A form post (Overpass takes its query this way, so a long query is not a long address), given up after `secs`.
pub fn post_form(url: &str, field: &str, value: &str, secs: u64) -> Result<Vec<u8>, String> {
    let a = ureq::AgentBuilder::new().user_agent(AGENT).timeout_connect(Duration::from_secs(20)).timeout(Duration::from_secs(secs)).build();
    match a.post(url).send_form(&[(field, value)]) {
        Ok(r) => body(r),
        Err(ureq::Error::Status(c, _)) => Err(format!("{url}: status {c}")),
        Err(e) => Err(format!("{url}: {e}")),
    }
}

pub fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char) } else { o.push_str(&format!("%{b:02X}")) }
    }
    o
}
