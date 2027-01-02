//! Getting to the XML of each page.

use super::super::{diagram::entities, drawing::LARGEST};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use std::io::Read;
use usvg::roxmltree::{Document, Node};

const DEEPEST: usize = 64;

pub fn xml(bytes: &[u8]) -> Result<String, String> {
    if let Some(chunks) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") {
        return png(chunks);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "the file is not a draw.io diagram")?;
    let text = text.trim_start_matches('\u{feff}').trim();
    let head: String = text.chars().take(2000).collect();
    if !head.contains("<svg") {
        return Ok(text.to_owned());
    }
    let document = parse(text)?;
    let content = document.root_element().attribute("content").ok_or("this picture holds no diagram")?;
    Ok(if content.trim_start().starts_with('<') { content.to_owned() } else { unzip(content)? })
}

/// Parse, after refusing nesting deep enough to exhaust the stack.
pub fn parse(text: &str) -> Result<Document<'_>, String> {
    let mut depth = 0usize;
    let mut quote = None;
    let mut tag = false;
    let mut last = ' ';
    let mut closing = false;
    for c in text.chars() {
        match (tag, quote, c) {
            (true, Some(q), c) if c == q => quote = None,
            (true, None, '"' | '\'') => quote = Some(c),
            (true, None, '>') => {
                tag = false;
                if closing || last == '/' {
                    depth = depth.saturating_sub(1);
                }
                if closing {
                    depth = depth.saturating_sub(1);
                }
            }
            (true, None, '/') if last == '<' => closing = true,
            (true, None, '!' | '?') if last == '<' => depth = depth.saturating_sub(1),
            (false, _, '<') => {
                (tag, closing) = (true, false);
                depth += 1;
                // Room for the wrappers around cells.
                if depth > DEEPEST {
                    return Err("the file is nested too deeply".into());
                }
            }
            _ => {}
        }
        last = c;
    }
    Document::parse(text).map_err(|_| "the file is damaged: its xml cannot be read".into())
}

fn inflate(data: impl Read) -> Result<String, String> {
    let mut out = String::new();
    data.take(LARGEST as u64 + 1).read_to_string(&mut out).map_err(|_| "the compressed diagram is damaged")?;
    if out.len() > LARGEST {
        return Err("the diagram is too large once unpacked".into());
    }
    Ok(out)
}

fn percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%').then(|| bytes.get(at + 1..at + 3)).flatten();
        let code = code.and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn unzip(packed: &str) -> Result<String, String> {
    let bytes = BASE64_STANDARD.decode(packed.trim()).map_err(|_| "the compressed diagram is damaged")?;
    Ok(percent(&inflate(flate2::read::DeflateDecoder::new(&bytes[..]))?))
}

fn png(mut rest: &[u8]) -> Result<String, String> {
    while let Some((length, after)) = rest.split_first_chunk::<4>() {
        let length = u32::from_be_bytes(*length) as usize;
        let (Some(kind), Some(data)) = (after.get(..4), after.get(4..4usize.saturating_add(length))) else { break };
        if let Some(text) = data.strip_prefix(b"mxfile\0").or_else(|| data.strip_prefix(b"mxGraphModel\0")) {
            let text = match kind {
                b"tEXt" => String::from_utf8_lossy(text).into_owned(),
                b"zTXt" => inflate(flate2::read::ZlibDecoder::new(text.get(1..).unwrap_or_default()))?,
                b"iTXt" => international(text)?,
                _ => String::new(),
            };
            if !text.is_empty() {
                return Ok(if text.trim_start().starts_with('<') { text } else { percent(&text) });
            }
        }
        rest = after.get(8usize.saturating_add(length)..).unwrap_or_default();
    }
    Err("this picture holds no diagram".into())
}

/// After the keyword: compression flag, method, language, translated keyword, text.
fn international(data: &[u8]) -> Result<String, String> {
    let damaged = "the picture is damaged";
    let packed = *data.first().ok_or(damaged)? == 1;
    let text = data.get(2..).ok_or(damaged)?.splitn(3, |b| *b == 0).nth(2).ok_or(damaged)?;
    if packed { inflate(flate2::read::ZlibDecoder::new(text)) } else { Ok(String::from_utf8_lossy(text).into_owned()) }
}

/// Each page as its name and the XML of its `mxGraphModel`.
pub fn pages(source: &str) -> Result<Vec<(String, String)>, String> {
    let document = parse(source)?;
    let root = document.root_element();
    match root.tag_name().name() {
        "mxGraphModel" => Ok(vec![("Page 1".to_owned(), source.to_owned())]),
        "mxfile" => {
            let mut total = 0;
            let mut pages = Vec::new();
            for (at, page) in root.children().filter(|n| n.has_tag_name("diagram")).enumerate() {
                let model = model(source, page)?;
                total += model.len();
                if total > LARGEST {
                    return Err("the diagram is too large once unpacked".into());
                }
                let name = page.attribute("name").map_or_else(|| format!("Page {}", at + 1), entities);
                pages.push((name, model));
            }
            if pages.is_empty() {
                return Err("the file has no pages".into());
            }
            Ok(pages)
        }
        _ => Err("the file is not a draw.io diagram".into()),
    }
}

fn model(source: &str, page: Node) -> Result<String, String> {
    match page.children().find(Node::is_element) {
        Some(inside) => Ok(source[inside.range()].to_owned()),
        None => match page.text().map(str::trim) {
            Some(packed) if !packed.is_empty() => unzip(packed),
            _ => Ok("<mxGraphModel/>".to_owned()),
        },
    }
}
