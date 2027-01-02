//! Pictures of fills in the text: by the name the document has for them, or with their bytes.

use crate::{api::keep_image, doc::Result, fig::Origin};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde_json::Value;
use std::collections::HashSet;

/// How the writer begins the picture of a fill.
const FILL: &str = "image: \"";

/// The text with the bytes of every picture where it is first named. Its name follows from them.
pub fn embed(origin: &Origin, text: &str) -> String {
    let mut seen = HashSet::new();
    let mut parts = text.split(FILL);
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str(FILL);
        let Some((name, rest)) = part.split_once('"') else {
            out.push_str(part);
            continue;
        };
        match origin.image(name).filter(|_| seen.insert(name)) {
            Some(bytes) => {
                let kind = image::guess_format(&bytes).map_or("image/png", |f| f.to_mime_type());
                out.push_str(&format!("data:{kind};base64,"));
                BASE64_STANDARD.encode_string(&bytes, &mut out);
            }
            None => out.push_str(name),
        }
        out.push('"');
        out.push_str(rest);
    }
    out
}

/// Keep the pictures whose bytes are in the layers. Gives the names the document has no picture for.
pub fn keep(origin: &Origin, value: &mut Value, missing: &mut HashSet<String>) -> Result<()> {
    match value {
        Value::Array(list) => list.iter_mut().try_for_each(|v| keep(origin, v, missing)),
        Value::Object(map) => {
            if map.get("type").is_some_and(|kind| kind == "IMAGE")
                && let Some(Value::String(name)) = map.get_mut("image")
            {
                if let Some(data) = name.strip_prefix("data:") {
                    let data = data.split_once(";base64,").map(|(_, data)| data).ok_or("a picture has to be a base64 data URL")?;
                    let bytes = BASE64_STANDARD.decode(data).map_err(|e| format!("a picture is not base64: {e}"))?;
                    *name = keep_image(origin, &bytes)?.0;
                } else if origin.image(name).is_none() {
                    missing.insert(name.clone());
                }
            }
            map.values_mut().try_for_each(|v| keep(origin, v, missing))
        }
        _ => Ok(()),
    }
}
