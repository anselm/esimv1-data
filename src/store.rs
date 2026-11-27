//! Where products are kept. A store is a tree of files addressed by path: a folder on disk, an object bucket
//! (anything that speaks S3, Cloudflare R2 included), or a plain web address that serves such a tree read-only.
//! Reading needs no program on the far side, which is the point: the standing part of the service is files.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub fn sha256_hex(b: &[u8]) -> String { hex(&Sha256::digest(b)) }
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

pub fn gzip(b: &[u8]) -> Vec<u8> {
    // no time stamp in the header, so the same content always makes the same bytes
    let mut e = flate2::GzBuilder::new().mtime(0).write(Vec::new(), flate2::Compression::new(9));
    e.write_all(b).unwrap();
    e.finish().unwrap()
}
pub fn gunzip(b: &[u8]) -> Result<Vec<u8>, String> {
    let mut v = Vec::new();
    flate2::read::GzDecoder::new(b).read_to_end(&mut v).map_err(|e| format!("gunzip: {e}"))?;
    Ok(v)
}

pub enum Store { Dir(PathBuf), Web(String), S3(S3) }

impl Store {
    /// A folder path, an `http(s)://` base address, or `s3:<credentials file>[:prefix]`.
    pub fn open(spec: &str) -> Result<Store, String> {
        if let Some(rest) = spec.strip_prefix("s3:") {
            let (file, prefix) = match rest.split_once(':') { Some((f, p)) => (f, p), None => (rest, "") };
            return Ok(Store::S3(S3::from_file(Path::new(file), prefix)?));
        }
        if spec.starts_with("http://") || spec.starts_with("https://") { return Ok(Store::Web(spec.trim_end_matches('/').to_string())); }
        Ok(Store::Dir(PathBuf::from(spec)))
    }
    pub fn name(&self) -> String {
        match self { Store::Dir(d) => d.display().to_string(), Store::Web(u) => u.clone(), Store::S3(s) => format!("s3 bucket {}/{}", s.bucket, s.prefix) }
    }
    pub fn get(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        match self {
            Store::Dir(d) => match std::fs::read(d.join(path)) {
                Ok(b) => Ok(Some(b)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(format!("{path}: {e}")),
            },
            Store::Web(u) => match crate::net::agent().get(&format!("{u}/{path}")).call() {
                Ok(r) => { let mut v = Vec::new(); r.into_reader().read_to_end(&mut v).map_err(|e| e.to_string())?; Ok(Some(v)) }
                Err(ureq::Error::Status(404, _)) | Err(ureq::Error::Status(403, _)) => Ok(None),
                Err(e) => Err(format!("{u}/{path}: {e}")),
            },
            Store::S3(s) => s.get(path),
        }
    }
    pub fn put(&self, path: &str, bytes: &[u8], content_type: &str) -> Result<(), String> {
        match self {
            Store::Dir(d) => {
                let p = d.join(path);
                if let Some(parent) = p.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
                let part = p.with_extension(format!("{}.part", std::process::id()));
                std::fs::write(&part, bytes).map_err(|e| format!("{path}: {e}"))?;
                std::fs::rename(&part, &p).map_err(|e| format!("{path}: {e}"))
            }
            Store::Web(u) => Err(format!("{u} is read-only")),
            Store::S3(s) => s.put(path, bytes, content_type),
        }
    }
}

pub fn content_type(path: &str) -> &'static str {
    let p = path.trim_end_matches(".gz");
    if p.ends_with(".geojson") { "application/geo+json" } else if p.ends_with(".png") { "image/png" } else if p.ends_with(".json") { "application/json" } else if p.ends_with(".html") { "text/html; charset=utf-8" }
    else if p.ends_with(".csv") || p.ends_with(".txt") || p.ends_with(".toml") { "text/plain; charset=utf-8" }
    else if p.ends_with(".tif") || p.ends_with(".tiff") { "image/tiff" } else { "application/octet-stream" }
}

/// An S3-compatible bucket, signed with AWS Signature Version 4 (path-style addresses, which R2 takes).
pub struct S3 { endpoint: String, pub bucket: String, pub prefix: String, key: String, secret: String, region: String }

impl S3 {
    /// The credentials file is `name=value` lines: access_key_id, secret_access_key, endpoint, bucket, optionally region.
    pub fn from_file(file: &Path, prefix: &str) -> Result<S3, String> {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let mut m = BTreeMap::new();
        for l in text.lines() { if let Some((k, v)) = l.split_once('=') { m.insert(k.trim().to_string(), v.trim().to_string()); } }
        let need = |k: &str| m.get(k).cloned().ok_or(format!("{}: no {k}", file.display()));
        Ok(S3 {
            endpoint: need("endpoint")?.trim_end_matches('/').to_string(), bucket: need("bucket")?,
            prefix: prefix.trim_matches('/').to_string(), key: need("access_key_id")?, secret: need("secret_access_key")?,
            region: m.get("region").cloned().unwrap_or_else(|| "auto".into()),
        })
    }
    fn object(&self, path: &str) -> String { if self.prefix.is_empty() { path.to_string() } else { format!("{}/{path}", self.prefix) } }

    fn signed(&self, method: &str, path: &str, body: &[u8], content_type: Option<&str>) -> ureq::Request {
        let host = self.endpoint.split("://").nth(1).unwrap_or(&self.endpoint).to_string();
        let uri = format!("/{}/{}", self.bucket, self.object(path).split('/').map(crate::net::enc).collect::<Vec<_>>().join("/"));
        let (date, stamp) = amz_now();
        let payload = sha256_hex(body);
        let canonical = format!("{method}\n{uri}\n\nhost:{host}\nx-amz-content-sha256:{payload}\nx-amz-date:{stamp}\n\nhost;x-amz-content-sha256;x-amz-date\n{payload}");
        let scope = format!("{date}/{}/s3/aws4_request", self.region);
        let to_sign = format!("AWS4-HMAC-SHA256\n{stamp}\n{scope}\n{}", sha256_hex(canonical.as_bytes()));
        let mac = |k: &[u8], d: &str| { let mut h = Hmac::<Sha256>::new_from_slice(k).unwrap(); h.update(d.as_bytes()); h.finalize().into_bytes().to_vec() };
        let k = mac(&mac(&mac(&mac(format!("AWS4{}", self.secret).as_bytes(), &date), &self.region), "s3"), "aws4_request");
        let auth = format!("AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature={}", self.key, hex(&mac(&k, &to_sign)));
        let mut r = crate::net::agent().request(method, &format!("{}{uri}", self.endpoint))
            .set("x-amz-date", &stamp).set("x-amz-content-sha256", &payload).set("Authorization", &auth);
        if let Some(ct) = content_type { r = r.set("Content-Type", ct); }
        r
    }
    pub fn get(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        match self.signed("GET", path, b"", None).call() {
            Ok(r) => { let mut v = Vec::new(); r.into_reader().read_to_end(&mut v).map_err(|e| e.to_string())?; Ok(Some(v)) }
            Err(ureq::Error::Status(404, _)) => Ok(None),
            Err(ureq::Error::Status(c, _)) => Err(format!("{path}: the bucket answered {c}")),
            Err(e) => Err(format!("{path}: {e}")),
        }
    }
    pub fn put(&self, path: &str, bytes: &[u8], content_type: &str) -> Result<(), String> {
        match self.signed("PUT", path, bytes, Some(content_type)).send_bytes(bytes) {
            Ok(_) => Ok(()),
            Err(ureq::Error::Status(c, _)) => Err(format!("{path}: the bucket answered {c}")),
            Err(e) => Err(format!("{path}: {e}")),
        }
    }
}

/// Days since 1970 to a civil date (Howard Hinnant's algorithm).
pub fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + if m <= 2 { 1 } else { 0 }, m, d)
}
fn now_secs() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0) }
fn amz_now() -> (String, String) {
    let s = now_secs();
    let (y, m, d) = civil(s.div_euclid(86400));
    let r = s.rem_euclid(86400);
    let date = format!("{y:04}{m:02}{d:02}");
    (date.clone(), format!("{date}T{:02}{:02}{:02}Z", r / 3600, r % 3600 / 60, r % 60))
}
/// Today in UTC, as 2026-11-27.
pub fn today() -> String { let (y, m, d) = civil(now_secs().div_euclid(86400)); format!("{y:04}-{m:02}-{d:02}") }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20784), (2026, 11, 27));
        assert_eq!(civil(11016), (2000, 2, 29));
    }
    #[test]
    fn gzip_is_repeatable_and_round_trips() {
        let a = gzip(b"the same words"); let b = gzip(b"the same words");
        assert_eq!(a, b);
        assert_eq!(gunzip(&a).unwrap(), b"the same words");
    }
}
