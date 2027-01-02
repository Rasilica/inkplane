//! A snapshot of a web page. Importing, reopening and drawing it need no network.

use super::{Viewport, archive, files::Files, layout};
use crate::{
    api::{Args, Object, place_drawing, round},
    doc::Result,
    edit::Tx,
    id::Id,
};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

/// The source is a label, never a request. Keep neither credentials nor a search or fragment.
pub(super) fn address(text: &str) -> Result<&str> {
    let url = text.split(['?', '#']).next().unwrap_or_default();
    let bad = "use an HTTP or HTTPS address without credentials";
    let (scheme, rest) = url.split_once("://").ok_or(bad)?;
    let authority = rest.split('/').next().unwrap_or_default();
    if !matches!(scheme, "http" | "https") || url.len() > 4096 || url.contains('\\')
        || url.chars().any(|c| c.is_whitespace() || c.is_control()) || authority.contains('@')
    {
        return Err(bad.into());
    }
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !authority.ends_with(']') => {
            if port.is_empty() || !port.bytes().all(|c| c.is_ascii_digit()) || port.parse::<u16>().is_err() {
                return Err(bad.into());
            }
            host
        }
        _ => authority,
    };
    let valid = match host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        Some(ip) => ip.parse::<std::net::Ipv6Addr>().is_ok(),
        None => host.len() <= 253 && host.trim_end_matches('.').split('.').all(|label| {
            (1..=63).contains(&label.len()) && !label.starts_with('-') && !label.ends_with('-')
                && label.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        }),
    };
    valid.then_some(url).ok_or_else(|| bad.into())
}

fn length(value: &Value, max: u64) -> Result<u64> {
    value.as_u64().filter(|n| (240..=max).contains(n)).ok_or_else(|| format!("the window length must be a whole number from 240 to {max}"))
}

pub(crate) fn check(source: &Value) -> Result<()> {
    let exact = |v: &Value| v.as_object().is_some_and(|fields| fields.len() == 2);
    let screen = &source["viewport"];
    let url = source["url"].as_str().unwrap_or_default();
    if !exact(source) || !exact(screen) || address(url)? != url {
        return Err("webPage needs a viewport and an address without a query or fragment".into());
    }
    length(&screen["width"], 7680)?;
    length(&screen["height"], 4320)?;
    Ok(())
}

/// Top right of the content with room between the two designs.
fn beside(tx: &Tx, parent: Id) -> [f64; 2] {
    tx.doc.children(parent).iter().filter_map(|id| tx.doc.get(*id)).filter(|n| n.visible)
        .map(|n| n.transform.affine().transform_rect_bbox(n.rect()))
        .reduce(|a, b| a.union(b)).map_or([0.0, 0.0], |r| [r.x1 + 80.0, r.y0])
}

/// Style sheets and pictures that were read beside the page.
fn supplied(args: Args, files: &mut Files) -> Result<()> {
    for file in args.get("files").map_or(Ok(&[][..]), |v| v.as_array().map(Vec::as_slice).ok_or("files has to be a list"))? {
        let (Some(url), Some(kind)) = (file["url"].as_str(), file["type"].as_str()) else {
            return Err("a file needs its url and its type".into());
        };
        let bytes = match (file["text"].as_str(), file["data"].as_str()) {
            (Some(text), _) => text.as_bytes().to_vec(),
            (None, Some(data)) => BASE64_STANDARD.decode(data.trim()).map_err(|e| format!("data is not base64: {e}"))?,
            _ => return Err("a file needs text or data".into()),
        };
        files.add(url, kind, bytes);
    }
    Ok(())
}

/// A page with the files that came with it, its address and the size of its window.
struct Source<'a> {
    body: String,
    files: Files,
    /// Not there for an archive of a page that was not on the web.
    url: Option<std::borrow::Cow<'a, str>>,
    window: [u64; 2],
}

fn source(args: Args<'_>) -> Result<Source<'_>> {
    let html = args.text("html")?;
    let (body, mut files) = if archive::is_archive(html) { archive::read(html)? } else { (html.to_owned(), Files::default()) };
    let own = files.base.clone();
    let given = args.maybe_text("url")?;
    let url = match given {
        Some(given) => Some(address(given)?.into()),
        None if own.starts_with("file:") => None,
        None => Some(address(&own)?.to_owned().into()),
    };
    files.base = if own.is_empty() { given.unwrap_or_default().to_owned() } else { own };
    supplied(args, &mut files)?;
    let width = args.get("width").map_or(Ok(1440), |v| length(v, 7680))?;
    let height = args.get("height").map_or(Ok(900), |v| length(v, 4320))?;
    Ok(Source { body, files, url, window: [width, height] })
}

/// The addresses of style sheets and pictures that the page needs and that did not come with it.
/// Sheets can name more of them, so this is asked again with those that were found.
pub(crate) fn missing(args: Args) -> Result<Value> {
    let Source { body, files, window: [width, height], .. } = source(args)?;
    Ok(json!({"files": layout(&body, files, Viewport { width: width as f32, height: height as f32 })?.files.missing()}))
}

pub(crate) fn import(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let Source { body, files, url, window: [width, height] } = source(args)?;
    let viewport = Viewport { width: width as f32, height: height as f32 };
    let mut drawing = layout(&body, files, viewport)?;
    let root = &mut drawing.pages[0].1[0];
    if root["children"].as_array().is_none_or(Vec::is_empty) {
        return Err("the page has no visible content".into());
    }
    if let Some(name) = args.maybe_text("name")? {
        root["name"] = json!(name);
    }
    if let Some(url) = &url {
        root["webPage"] = json!({"url":url, "viewport":{"width":width,"height":height}});
    }
    // Measure even the parts that flow out of the body before clipping at the window edges.
    root["clipsContent"] = false.into();
    let parent = args.maybe_layer(tx, "parent")?.unwrap_or(page);
    let [x, y] = if parent == page && args.get("x").or(args.get("y")).is_none() { beside(tx, page) } else { [0.0, 0.0] };
    let place = Object::from_iter([
        ("x".into(), args.maybe_number("x")?.map_or(x, f64::from).into()),
        ("y".into(), args.maybe_number("y")?.map_or(y, f64::from).into()),
        ("parent".into(), json!(parent)),
    ]);
    let mut out = place_drawing(tx, drawing, false, Args(&place), page)?;
    let id: Id = out["ids"][0].as_str().ok_or("the imported page is missing")?.parse()?;
    tx.settle()?;
    let bottom = crate::export::bounds(tx.doc, tx.scene, id).map_or(0.0, |r| r.y1 as f32);
    tx.resize(id, [viewport.width, viewport.height.max(bottom)])?;
    tx.update(id, |n| n.clips = true)?;
    let frame = tx.node(id)?;
    out["id"] = json!(id);
    out["url"] = json!(url);
    out["name"] = json!(frame.name);
    out["width"] = round(frame.size[0]);
    out["height"] = round(frame.size[1]);
    Ok(out)
}
