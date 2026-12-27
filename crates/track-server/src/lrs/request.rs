//! Requests to the record store and its answers, apart from the HTTP library.

use std::collections::BTreeMap;

use percent_encoding::percent_decode_str;
use sha2::{Digest, Sha256, Sha384, Sha512};

use crate::log::Warning;

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub method: String,
    /// What follows the endpoint, such as `activities/state`.
    pub resource: String,
    pub query: BTreeMap<String, String>,
    /// Names are in lower case.
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn empty() -> Self {
        Self {
            status: 204,
            ..Self::default()
        }
    }

    pub fn json(value: &serde_json::Value) -> Self {
        Self::with_body("application/json", value.to_string().into_bytes())
    }

    pub fn with_body(content_type: &str, body: Vec<u8>) -> Self {
        Self {
            status: 200,
            headers: vec![("content-type", content_type.into())],
            body,
        }
    }
}

/// Why the store turned a request down.
#[derive(Clone, Debug)]
pub struct Refusal {
    pub status: u16,
    pub message: String,
    /// The same, for the call log.
    pub warnings: Vec<Warning>,
}

impl Refusal {
    pub fn new(status: u16, code: &str, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            status,
            warnings: vec![Warning::new(code, message.clone())],
            message,
        }
    }

    /// A request that xAPI doesn't allow.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(400, "request-invalid", message)
    }
}

/// Reads `a=1&b=2`. `None` if a name is there twice or the text isn't UTF-8.
pub fn parse_query(text: &str) -> Option<BTreeMap<String, String>> {
    let decode = |part: &str| {
        let spaced = part.replace('+', " ");
        let decoded = percent_decode_str(&spaced).decode_utf8().ok()?;
        Some(decoded.into_owned())
    };
    let mut query = BTreeMap::new();
    for pair in text.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if query.insert(decode(name)?, decode(value)?).is_some() {
            return None;
        }
    }
    Some(query)
}

impl Request {
    pub fn header(&self, name: &str) -> &str {
        self.headers.get(name).map_or("", String::as_str)
    }

    /// The content type without its parameters, in lower case.
    pub fn content_type(&self) -> String {
        let whole = self.header("content-type");
        let name = whole.split(';').next().unwrap_or_default();
        name.trim().to_ascii_lowercase()
    }

    /// Undoes xAPI's alternate request syntax: a POST that names another
    /// method in its address and carries everything else as a form.
    pub fn plain(mut self) -> Result<Self, Refusal> {
        if self.method != "POST" || !self.query.contains_key("method") {
            return Ok(self);
        }
        if self.query.len() > 1 {
            return Err(Refusal::invalid(
                "With \"method\" in the address, every other parameter belongs in the form.",
            ));
        }
        let form = std::str::from_utf8(&self.body).ok().and_then(parse_query);
        let Some(mut form) = form else {
            return Err(Refusal::invalid("The form in the request can't be read."));
        };
        self.method = self.query["method"].to_ascii_uppercase();
        self.body = form.remove("content").unwrap_or_default().into_bytes();
        // The form's own content type says nothing about the content in it.
        self.headers
            .insert("content-type".into(), "application/json".into());
        const HEADERS: [&str; 8] = [
            "authorization",
            "x-experience-api-version",
            "content-type",
            "content-length",
            "if-match",
            "if-none-match",
            "accept",
            "accept-language",
        ];
        for (name, value) in form {
            let lower = name.to_ascii_lowercase();
            if HEADERS.contains(&lower.as_str()) {
                self.headers.insert(lower, value);
            } else {
                self.query.insert(name, value);
            }
        }
        self.query.remove("method");
        Ok(self)
    }
}

/// One part of a multipart message.
pub struct Part {
    pub headers: BTreeMap<String, String>,
    pub body: Vec<u8>,
}

/// Splits a `multipart/mixed` body. `None` if it is not one.
pub fn parse_multipart(content_type: &str, body: &[u8]) -> Option<Vec<Part>> {
    let boundary = content_type.split(';').find_map(|parameter| {
        let (name, value) = parameter.split_once('=')?;
        (name.trim().eq_ignore_ascii_case("boundary")).then(|| value.trim().trim_matches('"'))
    })?;
    if boundary.is_empty() {
        return None;
    }
    let mark = format!("--{boundary}");
    let first = format!("{mark}\r\n");
    let between = format!("\r\n{mark}");
    let mut rest = &body[find(body, first.as_bytes())? + first.len()..];
    let mut parts = Vec::new();
    loop {
        let end = find(rest, between.as_bytes())?;
        let part = &rest[..end];
        let blank = find(part, b"\r\n\r\n")?;
        let head = std::str::from_utf8(&part[..blank]).ok()?;
        let headers = head
            .split("\r\n")
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_string()))
            .collect();
        parts.push(Part {
            headers,
            body: part[blank + 4..].to_vec(),
        });
        rest = &rest[end + between.len()..];
        if rest.starts_with(b"--") {
            return Some(parts);
        }
        rest = &rest[find(rest, b"\r\n")? + 2..];
    }
}

fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    text.windows(wanted.len()).position(|part| part == wanted)
}

/// Whether `sum`, in hexadecimal digits, is the SHA-2 sum of the data.
pub fn is_sha2_of(sum: &str, data: &[u8]) -> bool {
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let actual = match sum.len() {
        64 => hex(&Sha256::digest(data)),
        96 => hex(&Sha384::digest(data)),
        128 => hex(&Sha512::digest(data)),
        _ => return false,
    };
    actual.eq_ignore_ascii_case(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_alternate_request_syntax() {
        let request = Request {
            method: "POST".into(),
            query: parse_query("method=PUT").unwrap(),
            body: b"stateId=a+b&Authorization=Basic%20x&content=%7B%22a%22%3A1%7D".to_vec(),
            ..Request::default()
        };
        let plain = request.plain().unwrap();
        assert_eq!(plain.method, "PUT");
        assert_eq!(plain.query["stateId"], "a b");
        assert_eq!(plain.header("authorization"), "Basic x");
        assert_eq!(plain.body, b"{\"a\":1}");
        assert!(!plain.query.contains_key("method"));
    }

    #[test]
    fn splits_a_multipart_body() {
        let body = b"--x\r\nContent-Type: application/json\r\n\r\n[]\r\n\
                     --x\r\nX-Experience-API-Hash: abc\r\n\r\n\x00\r\n--x--\r\n";
        let parts = parse_multipart("multipart/mixed; boundary=\"x\"", body).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].body, b"[]");
        assert_eq!(parts[1].headers["x-experience-api-hash"], "abc");
        assert_eq!(parts[1].body, [0]);
        assert!(parse_multipart("multipart/mixed; boundary=y", body).is_none());
        assert!(parse_multipart("multipart/mixed; boundary=x", b"--x\r\n").is_none());
    }

    #[test]
    fn checks_sums() {
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(is_sha2_of(sum, b"abc"));
        assert!(!is_sha2_of(sum, b"abd"));
    }
}
