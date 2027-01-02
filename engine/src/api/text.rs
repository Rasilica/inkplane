//! Text properties from JSON, for a whole layer or a range of it.

use super::{paint::read_paints, value::*};
use crate::{
    doc::Result,
    node::*,
    text::{edit, style_name},
};
use serde_json::Value;
use std::sync::Arc;

fn length(v: &Value, what: &str) -> Result<Length> {
    match v {
        Value::String(text) if text == "AUTO" => Ok(Length::AUTO),
        Value::String(text) => {
            let number = text.strip_suffix('%').and_then(|n| n.trim().parse::<f32>().ok()).filter(|n| n.is_finite());
            let value = number.ok_or_else(|| format!("{what} has to be a number of pixels or a text such as 120%"))?;
            Ok(Length { value, unit: Unit::Percent })
        }
        other => Ok(Length::px(number(other, what)?)),
    }
}

/// Percentages of a line height are of the font size, which files keep as a multiple. There
/// `Percent` would be a share of the height the font asks for.
fn line_height(v: &Value, what: &str) -> Result<Length> {
    let given = length(v, what)?;
    let is_share = given.unit == Unit::Percent && given != Length::AUTO || v == "100%";
    Ok(if is_share { Length { value: given.value / 100.0, unit: Unit::Raw } } else { given })
}

/// Set one property of a style. Returns whether `key` names one.
fn set_style(style: &mut Style, key: &str, v: &Value) -> Result<bool> {
    match key {
        "fontFamily" => style.font.family = text(v, key)?.into(),
        "fontStyle" => {
            style.font.style = text(v, key)?.into();
            style.variations = Arc::from([]);
        }
        "fontWeight" => {
            let weight = number(v, key)?.clamp(1.0, 1000.0) as u16;
            style.font.style = style_name(weight, style.font.style.contains("Italic")).into();
        }
        "italic" => {
            let weight = crate::text::attributes(&style.font.style).0.value() as u16;
            style.font.style = style_name(weight, flag(v, key)?).into();
        }
        "fontSize" => style.size = number(v, key)?.clamp(0.1, 10_000.0),
        "lineHeight" => style.line_height = line_height(v, key)?,
        "letterSpacing" => style.letter_spacing = length(v, key)?,
        "textCase" => style.case = Named::read(v, key)?,
        "textDecoration" => style.decoration = Named::read(v, key)?,
        "fills" => style.fills = Some(read_paints(v, key)?).filter(|f| !f.is_empty()),
        "hyperlink" => style.link = if v.is_null() { None } else { Some(text(v, key)?.into()) },
        "fontVariations" => {
            let axis = |(tag, v): (&String, &Value)| {
                let tag = <[u8; 4]>::try_from(tag.as_bytes()).map_err(|_| format!("`{tag}` is not an axis such as wght"))?;
                Ok((tag, number(v, "an axis")?))
            };
            style.variations = object(v, key)?.iter().map(axis).collect::<Result<_>>()?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Set one property of a text layer. Returns whether `key` names one.
pub fn set_text(n: &mut Node, key: &str, v: &Value) -> Result<bool> {
    let Some(block) = n.text_mut() else { return Ok(false) };
    let whole = edit::units(&block.characters);
    match key {
        "characters" => {
            let new = text(v, key)?;
            let old = block.characters.clone();
            crate::scene::set_characters(block, &new.replace("\r\n", "\n").replace('\r', "\n").into());
            // The name follows the content until someone names the layer.
            if n.name.is_empty() || *n.name == *old || *n.name == *title(&old) {
                n.name = title(new).into();
            }
        }
        "textAlignHorizontal" => block.align = Named::read(v, key)?,
        "textAlignVertical" => block.valign = Named::read(v, key)?,
        "textAutoResize" => block.resize = Named::read(v, key)?,
        "paragraphSpacing" => block.paragraph_spacing = positive(v, key)?,
        "paragraphIndent" => block.paragraph_indent = number(v, key)?,
        "textTruncation" => block.truncate = text(v, key)? == "ENDING",
        "maxLines" => {
            block.max_lines = if v.is_null() { None } else { Some(positive(v, key)?.max(1.0) as u32) };
            block.truncate |= block.max_lines.is_some();
        }
        "leadingTrim" => block.trim = text(v, key)? == "CAP_HEIGHT",
        "styledRanges" => {
            block.runs = Arc::from([]);
            for range in list(v, key)? {
                let given = object(range, "a styled range")?;
                let at = |key: &str, other: u32| given.get(key).map_or(Ok(other), |v| positive(v, key).map(|n| n as u32));
                let (start, end) = (at("start", 0)?, at("end", whole)?);
                set_range(block, start, end, given)?;
            }
        }
        "lists" => {
            let line = |l: &Value| {
                let list: ListKind = Named::read(l.get("type").unwrap_or(&Value::Null), "the type of a list")?;
                let least = u64::from(list != ListKind::Plain);
                Ok(Line { list, indent: l.get("indent").and_then(Value::as_u64).unwrap_or(least).min(5) as u32 })
            };
            block.lines = list(v, key)?.iter().map(line).collect::<Result<_>>()?;
        }
        "listType" => {
            let kind: ListKind = Named::read(v, key)?;
            let line = Line { list: kind, indent: u32::from(kind != ListKind::Plain) };
            block.lines = block.characters.split('\n').map(|_| line).collect();
        }
        "fills" => return Ok(false),
        _ => {
            let mut style = Style::clone(&block.style);
            if !set_style(&mut style, key, v)? {
                return Ok(false);
            }
            block.style = Arc::new(style);
            let mut outcome = Ok(false);
            block.runs = block
                .runs
                .iter()
                .map(|run| {
                    let mut style = Style::clone(&run.style);
                    if let Err(error) = set_style(&mut style, key, v) {
                        outcome = Err(error);
                    }
                    Run { start: run.start, style: Arc::new(style) }
                })
                .collect();
            outcome?;
        }
    }
    Ok(true)
}

/// Set style properties between two offsets, counted in UTF-16 units.
pub fn set_range(block: &mut TextBlock, start: u32, end: u32, given: &Object) -> Result<()> {
    let mut probe = Style::default();
    for (key, value) in given.iter().filter(|(k, _)| !matches!(k.as_str(), "start" | "end")) {
        if !set_style(&mut probe, key, value)? {
            return Err(format!("a part of a text has no property `{key}`"));
        }
    }
    edit::restyle(block, start, end, |style| {
        for (key, value) in given {
            // Checked above.
            let _ = set_style(style, key, value);
        }
    });
    Ok(())
}

/// Layer name for a text: its beginning on one line.
pub fn title(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() > 80 { line.chars().take(80).collect() } else { line }
}
