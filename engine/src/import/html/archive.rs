//! A web page that a browser saved in one file (MHTML): what its scripts had made of it, its style
//! sheets and its pictures.

use super::files::Files;
use base64::{Engine as _, prelude::BASE64_STANDARD};
use std::collections::HashMap;

type Head = HashMap<String, String>;

/// The lines up to an empty one as names and values, and what follows.
fn head(text: &str) -> (Head, &str) {
    let (mut out, mut rest, mut last) = (Head::new(), text, String::new());
    loop {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        let line = line.trim_end_matches('\r');
        rest = after;
        if line.is_empty() {
            return (out, rest);
        }
        if line.starts_with([' ', '\t']) {
            // A long value goes on in the next line.
            out.entry(last.clone()).or_default().push_str(line.trim());
        } else if let Some((name, value)) = line.split_once(':') {
            last = name.trim().to_ascii_lowercase();
            out.insert(last.clone(), value.trim().to_owned());
        } else {
            return (Head::new(), "");
        }
    }
}

fn boundary(head: &Head) -> Option<&str> {
    let kind = head.get("content-type").filter(|kind| kind.to_ascii_lowercase().starts_with("multipart/related"))?;
    let at = kind.to_ascii_lowercase().find("boundary=")? + "boundary=".len();
    let value = &kind[at..];
    Some(value.strip_prefix('"').map_or_else(|| value.split(';').next().unwrap_or_default().trim(), |v| v.split('"').next().unwrap_or_default())).filter(|b| !b.is_empty())
}

pub fn is_archive(text: &str) -> bool {
    // Other texts have no such lines at their start, or end here soon.
    let start = text.trim_start_matches('\u{feff}').trim_start();
    !start.starts_with(['<', '{']) && boundary(&head(start).0).is_some()
}

fn from_quoted(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        if bytes[i] != b'=' {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let end = bytes[i + 1..].iter().position(|c| *c == b'\n').map(|n| i + 1 + n);
        match (end, text.get(i + 1..i + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            // The line goes on in the next one.
            (Some(end), _) if bytes[i + 1..end].iter().all(u8::is_ascii_whitespace) => i = end + 1,
            (_, Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            _ => {
                out.push(b'=');
                i += 1;
            }
        }
    }
    out
}

fn content(head: &Head, body: &str) -> Vec<u8> {
    match head.get("content-transfer-encoding").map(|way| way.to_ascii_lowercase()).as_deref() {
        Some("quoted-printable") => from_quoted(body),
        Some("base64") => BASE64_STANDARD.decode(body.bytes().filter(|c| !c.is_ascii_whitespace()).collect::<Vec<_>>()).unwrap_or_default(),
        _ => body.as_bytes().to_vec(),
    }
}

/// The HTML of the page and the files that belong to it. Their `base` is the address of the page.
pub fn read(text: &str) -> Result<(String, Files), String> {
    let (top, body) = head(text.trim_start_matches('\u{feff}').trim_start());
    let line = format!("--{}", boundary(&top).ok_or("the web archive has no parts")?);
    let mut files = Files::default();
    let mut page = None;
    for part in body.split(line.as_str()).skip(1).take_while(|part| !part.starts_with("--")) {
        let (head, body) = head(part.trim_start_matches(['\r', '\n']));
        let kind = head.get("content-type").map_or("", String::as_str);
        let bytes = content(&head, body);
        let place = head.get("content-location").map(String::as_str);
        if page.is_none() && (kind.starts_with("text/html") || kind.starts_with("application/xhtml")) {
            files.base = top.get("snapshot-content-location").map(String::as_str).or(place).unwrap_or_default().to_owned();
            page = Some(String::from_utf8_lossy(&bytes).replace("\r\n", "\n"));
            continue;
        }
        let id = head.get("content-id").map(|id| format!("cid:{}", id.trim_matches(['<', '>'])));
        if let Some(id) = id {
            files.add(&id, kind, bytes.clone());
        }
        if let Some(place) = place {
            files.add(place, kind, bytes);
        }
    }
    Ok((page.ok_or("the web archive has no page")?, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_decoded_and_found_by_their_address() {
        let text = "From: <Saved by Blink>\r\nSnapshot-Content-Location: https://a.test/p?x=1\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related;\r\n\ttype=\"text/html\";\r\n\tboundary=\"--B--\"\r\n\r\n\r\n----B--\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: quoted-printable\r\nContent-Location: https://a.test/p\r\n\r\n<p class=3D\"a\">=ED=95=9C=\r\n=EA=B8=80 = 1</p>\r\n----B--\r\nContent-Type: image/png\r\nContent-ID: <i@b>\r\nContent-Transfer-Encoding: base64\r\nContent-Location: https://a.test/a.png\r\n\r\nAQI\r\nD\r\n----B----\r\n";
        assert!(is_archive(text));
        let (page, files) = read(text).unwrap();
        assert_eq!((page.trim(), files.base.as_str()), ("<p class=\"a\">한글 = 1</p>", "https://a.test/p?x=1"));
        for url in ["a.png", "https://a.test/a.png#x", "cid:i@b"] {
            assert_eq!(files.get(url), Some(("image/png", &[1, 2, 3][..])), "{url}");
        }
        for other in ["<html></html>", "{}", "graph TD\n a-->b", "# A heading\n\nContent-Type: multipart/related; boundary=x\n\n", "", "Content-Type: text/html\n\n<p>"] {
            assert!(!is_archive(other), "{other}");
        }
        assert!(read("Content-Type: multipart/related; boundary=x\n\n--x\nContent-Type: image/png\n\nA\n--x--").is_err());
    }
}
