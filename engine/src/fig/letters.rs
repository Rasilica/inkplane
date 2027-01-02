//! Letters that a file keeps of fonts that are not here.

use super::Origin;
use crate::{
    blobs::Blobs,
    doc::Document,
    fields::{apply, items, name_at, num_at, read_path, read_vector},
    kiwi::{Fields, Value},
    network,
    node::{AlignH, Font, Node, PropField, PropValue, Style, Text, TextBlock, TextCase},
    scene::assigned,
    text::{Fonts, Letter, Letters, edit::style_at, line_height, spacing},
};
use rustc_hash::FxHashMap;
use std::sync::Arc;

/// Where records hold changes to the texts inside them, and how those were drawn.
const INSIDE: [[&[&str]; 2]; 2] = [
    [&["symbolData", "symbolOverrides"], &["derivedSymbolData"]],
    [&["nodeGenerationData", "overrides"], &["derivedImmutableFrameData", "overrides"]],
];

#[derive(Default)]
struct Found {
    letters: Letters,
    /// Which letter an outline is, to tell when a text shows others than it has.
    drawn: FxHashMap<u32, char>,
}

/// What is known of a text besides its characters.
enum Look<'a> {
    Whole(&'a TextBlock),
    /// Only the font, if the text has just one.
    Font(Font),
}

/// Let texts whose fonts are missing be shown with the letters that the file stores for them.
pub(crate) fn keep(doc: &Document, origin: &Origin, fonts: &mut Fonts) {
    let mut found: FxHashMap<Font, Found> = FxHashMap::default();
    for node in doc.nodes() {
        let Some(text) = node.text() else { continue };
        let lacks = std::iter::once(&text.style).chain(text.runs.iter().map(|r| &r.style)).any(|s| !fonts.has(&s.font.family));
        if lacks && let Some(record) = origin.raw_of(node) && let Some(drawn) = record.get("derivedTextData") {
            take(&mut found, drawn, &text.characters, &Look::Whole(text), &doc.blobs, fonts);
        }
    }
    if found.is_empty() {
        return;
    }
    for node in doc.nodes() {
        let changes = node.instance().is_some_and(|i| !i.overrides.is_empty() || !i.assignments.is_empty());
        if (changes || origin.is_board && node.kind == crate::node::Kind::Other) && let Some(record) = origin.raw_of(node) {
            inside(&mut found, doc, node, &record, fonts);
        }
    }
    for (font, Found { letters, .. }) in found {
        fonts.keep(&font, &letters);
    }
}

fn inside(found: &mut FxHashMap<Font, Found>, doc: &Document, node: &Node, record: &Fields, fonts: &mut Fonts) {
    let list = |path: &[&str]| {
        let first = record.get(path[0])?;
        Some(items(path[1..].iter().try_fold(first, |value, key| value.get(key))?))
    };
    for [changed, drawn] in INSIDE {
        let (Some(changed), Some(drawn)) = (list(changed), list(drawn)) else { continue };
        for entry in drawn {
            let Some(letters) = entry.get("derivedTextData") else { continue };
            let same = |o: &&Value| o.get("guidPath").is_some() && o.get("guidPath") == entry.get("guidPath");
            let text = changed.iter().filter(same).find_map(|o| name_at(o.get("textData")?, "characters")).map(Text::from);
            if let (Some(text), [one]) = (text.or_else(|| given(doc, node, entry)), letters.get("fontMetaData").map_or(&[][..], items)) && let Some(font) = font_of(one) {
                take(found, letters, &text, &Look::Font(font), &doc.blobs, fonts);
            }
        }
    }
}

/// What a component property writes into a text inside an instance.
fn given(doc: &Document, node: &Node, entry: &Value) -> Option<Text> {
    let path = read_path(entry)?;
    let (text, above) = path.split_last()?;
    let def = doc.get(*text)?.extra.prop_refs.iter().find(|r| r.field == PropField::Text)?.def;
    let mut owner = above.last().map_or(Some(node), |id| doc.get(*id).map(|n| &**n))?.clone();
    for change in node.instance()?.overrides.iter().filter(|o| !above.is_empty() && *o.path == *above) {
        apply(&mut owner, &change.fields, &doc.blobs);
    }
    let instance = owner.instance()?;
    match assigned(doc, doc.get(instance.main)?, instance).remove(&def)? {
        PropValue::Text(text) => Some(text),
        _ => None,
    }
}

fn font_of(meta: &Value) -> Option<Font> {
    let key = meta.get("key")?;
    Some(Font { family: name_at(key, "family")?.into(), style: name_at(key, "style")?.into() })
}

/// The letter that is shown for a character. Small capitals are other letters of the same character.
fn shown(c: char, case: TextCase) -> Option<char> {
    let one = |mut list: Box<dyn Iterator<Item = char>>| list.next().filter(|_| list.next().is_none());
    match case {
        TextCase::Original => Some(c),
        TextCase::Upper => one(Box::new(c.to_uppercase())),
        TextCase::Lower => one(Box::new(c.to_lowercase())),
        _ => None,
    }
}

fn take(found: &mut FxHashMap<Font, Found>, drawn: &Value, text: &str, look: &Look, blobs: &Blobs, fonts: &mut Fonts) {
    let list = |key: &str| drawn.get(key).map_or(&[][..], items);
    if list("derivedLines").iter().any(|l| name_at(l, "directionality") == Some("RTL")) {
        return;
    }
    // The format counts characters, styles are found by UTF-16 units.
    let units = text.chars().scan(0, |at, c| Some(std::mem::replace(at, *at + c.len_utf16() as u32)));
    let characters: Vec<(char, u32)> = text.chars().zip(units).collect();
    let style = |at: u32| -> Option<Arc<Style>> {
        match look {
            Look::Whole(block) => Some(style_at(block, characters.get(at as usize)?.1)),
            Look::Font(font) => Some(Arc::new(Style { font: font.clone(), ..Style::default() })),
        }
    };
    let glyphs = list("glyphs");
    let number = |glyph: &Value| glyph.get("firstCharacter").and_then(Value::as_u32);
    for (index, glyph) in glyphs.iter().enumerate() {
        let (Some(at), Some(advance), Some(blob)) = (number(glyph), num_at(glyph, "advance"), glyph.get("commandsBlob").and_then(Value::as_u32)) else { continue };
        let (before, after) = (index.checked_sub(1).and_then(|i| number(&glyphs[i])), glyphs.get(index + 1));
        let next = after.and_then(number);
        let end = next.unwrap_or(characters.len() as u32) as usize;
        let rest = characters.get(at as usize + 1..end).unwrap_or(&[]);
        // Some letters are drawn in parts and some are drawn together.
        if before == Some(at) || next == Some(at) || rest.iter().any(|(c, _)| !c.is_whitespace()) || glyph.get("emojiCodePoints").is_some() {
            continue;
        }
        let Some(style) = style(at).filter(|s| !fonts.has(&s.font.family)) else { continue };
        let Some(c) = characters.get(at as usize).and_then(|(c, _)| shown(*c, style.case)) else { continue };
        let kept = found.entry(style.font.clone()).or_default();
        if *kept.drawn.entry(blob).or_insert(c) != c {
            continue;
        }
        kept.letters.letters.entry(c).or_insert_with(|| {
            let bytes = blobs.get(blob).map_or(&[][..], |b| b);
            // A closing without a path stands at the start.
            Letter { advance, outline: network::decode_commands(bytes.strip_prefix(&[0]).unwrap_or(bytes)).unwrap_or_default() }
        });
        if let Look::Whole(block) = look
            && block.align != AlignH::Justified
            && let (Some(size), Some(after), Some(next)) = (num_at(glyph, "fontSize").filter(|s| *s > 0.0), after, next.filter(|n| *n == at + 1))
            && let (Some([x, y]), Some([right, below])) = (glyph.get("position").and_then(read_vector), after.get("position").and_then(read_vector))
            && y == below
            && let Some(other) = characters.get(next as usize).and_then(|(c, unit)| shown(*c, Some(style_at(block, *unit)).filter(|s| *s == style)?.case))
        {
            let extra = (right - x - spacing(&style)) / size - advance;
            kept.letters.pairs.entry((c, other)).or_insert(extra);
        }
    }
    if let (Look::Whole(block), [meta], [line, ..]) = (look, list("fontMetaData"), list("baselines"))
        && !block.trim
        && let Some(kept) = font_of(meta).and_then(|font| found.get_mut(&font))
        && kept.letters.lines.is_none()
    {
        kept.letters.lines = ascent(line, meta, &block.style);
    }
}

/// Ascent and descent in sizes, from where the first line stands.
fn ascent(line: &Value, meta: &Value, style: &Style) -> Option<[f32; 2]> {
    let (size, whole) = (style.size, num_at(meta, "fontLineHeight")?);
    // The stored height of a line is never less than the font asks for, unlike the real one.
    let room = line_height(style, whole * size) - whole * size;
    let [_, baseline] = line.get("position").and_then(read_vector)?;
    let up = (baseline - num_at(line, "lineY")? - room / 2.0) / size;
    (up.is_finite() && up > 0.0 && up < whole).then_some([up, whole - up])
}

#[cfg(test)]
mod tests {
    use crate::{
        api::Session,
        fields::{object, vector, wire, write_id},
        fig,
        id::Id,
        kiwi::{Fields, Value},
        network,
        text::Fonts,
    };
    use kurbo::{BezPath, Rect, Shape as _};
    use serde_json::json;

    const ADVANCE: f32 = 0.6;
    const PAIR: f32 = 0.1;

    fn record(value: Value) -> Fields {
        let Value::Object(fields) = value else { panic!() };
        fields
    }

    fn font() -> Value {
        object([("family", Value::Str("Gone Sans".into())), ("style", Value::Str("Regular".into()))])
    }

    /// What a file keeps of a text of one line whose letters are 10 tall. Blob 0 is a space.
    fn drawn(letters: &[(u32, u32, f32)], direction: &'static str) -> Value {
        let glyph = |(at, blob, x): &(u32, u32, f32)| object([
            ("commandsBlob", Value::Uint(*blob)), ("position", vector(*x, 9.0)), ("fontSize", Value::Float(10.0)),
            ("firstCharacter", Value::Uint(*at)), ("advance", Value::Float(ADVANCE)),
        ]);
        let meta = object([("key", font()), ("fontLineHeight", Value::Float(1.5))]);
        let line = object([("position", vector(0.0, 12.0)), ("lineY", Value::Float(0.0)), ("lineHeight", Value::Float(15.0))]);
        object([
            ("glyphs", Value::Array(letters.iter().map(glyph).collect())), ("fontMetaData", Value::Array(vec![meta])),
            ("baselines", Value::Array(vec![line])), ("derivedLines", Value::Array(vec![object([("directionality", wire(direction))])])),
        ])
    }

    fn text(id: u32, characters: &str, drawn: Value) -> Fields {
        record(object([
            ("guid", write_id(Id::new(1, id))), ("type", wire("TEXT")), ("name", Value::Str(characters.into())),
            ("parentIndex", object([("guid", write_id(Id::new(0, 1))), ("position", Value::Str("a".into()))])),
            ("textData", object([("characters", Value::Str(characters.into()))])), ("fontName", font()), ("fontSize", Value::Float(10.0)),
            ("textAutoResize", wire("WIDTH_AND_HEIGHT")), ("size", vector(30.0, 15.0)), ("derivedTextData", drawn),
        ]))
    }

    fn open(texts: Vec<Fields>) -> Session {
        let page = |id: u32, kind, parent: Option<Value>| {
            let mut out = record(object([("guid", write_id(Id::new(0, id))), ("type", wire(kind)), ("name", Value::Str(kind.into()))]));
            parent.into_iter().for_each(|p| _ = out.insert("parentIndex", p));
            out
        };
        let parent = object([("guid", write_id(Id::ROOT)), ("position", Value::Str("a".into()))]);
        let records = [page(0, "DOCUMENT", None), page(1, "CANVAS", Some(parent))].into_iter().chain(texts).collect();
        let outline = |path: &BezPath| [&[0], &network::encode_commands(path)[..]].concat();
        let blobs = vec![outline(&BezPath::new()), outline(&Rect::new(0.1, 0.0, 0.5, 0.7).to_path(0.1)), outline(&Rect::new(0.1, -0.2, 0.3, 0.7).to_path(0.1))];
        let mut fonts = Fonts::new(false);
        fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        Session::new(fig::open_records(records, blobs).unwrap(), fonts)
    }

    fn size(s: &mut Session, id: &str, characters: &str) -> [f64; 2] {
        s.call("update_node", &json!({"id": id, "set": {"characters": characters}})).unwrap();
        let shown = s.call("get_node", &json!({"id": id})).unwrap();
        ["width", "height"].map(|key| shown[key].as_f64().unwrap())
    }

    #[test]
    fn texts_are_laid_out_with_the_letters_of_the_file() {
        // "A j": the space is followed by a letter that stands closer.
        let letters = [(0, 1, 0.0), (1, 0, 6.0), (2, 2, 12.0 + 10.0 * PAIR)];
        let mut s = open(vec![text(2, "A j", drawn(&letters, "LTR"))]);
        let near = |a: [f64; 2], b: [f64; 2]| assert!((a[0] - b[0]).abs() < 0.02 && a[1] == b[1], "{a:?} {b:?}");
        near(size(&mut s, "1:2", "AAjj"), [24.0, 15.0]);
        near(size(&mut s, "1:2", "A jA"), [25.0, 15.0]);
        let missing = s.ed.scene.texts.fonts.has("Gone Sans");
        assert!(!missing, "the font is still missing");
        for format in ["PNG", "SVG", "PDF"] {
            assert!(s.export(&json!({"id": "1:2", "format": format})).is_ok(), "{format}");
        }
    }

    #[test]
    fn letters_that_belong_together_or_run_backwards_are_left_out() {
        // One outline for "fi", and a text from right to left.
        let together = text(2, "fiA", drawn(&[(0, 2, 0.0), (2, 1, 6.0)], "LTR"));
        let backwards = text(3, "B", drawn(&[(0, 1, 0.0)], "RTL"));
        let mut s = open(vec![together, backwards]);
        assert_eq!(size(&mut s, "1:2", "AA"), [12.0, 15.0]);
        let other = |s: &mut Session, c: &str| (size(s, "1:3", c)[0] - 6.0).abs() > 0.1;
        assert!(other(&mut s, "f") && other(&mut s, "B"), "these come from another font");
    }

    /// A component with a text that a property may set, and an instance with these changes that
    /// stores how the letter Z looks.
    fn open_with_instance(overrides: Vec<Value>, given: Vec<Value>) -> Session {
        let id = |local| write_id(Id::new(1, local));
        let layer = |local, kind, more: Vec<(&'static str, Value)>| -> Fields {
            let parent = object([("guid", write_id(Id::new(0, 1))), ("position", Value::Str("b".into()))]);
            let base = vec![("guid", id(local)), ("type", wire(kind)), ("name", Value::Str(kind.into())), ("parentIndex", parent), ("size", vector(30.0, 15.0))];
            base.into_iter().chain(more).collect()
        };
        let label = object([("id", id(8)), ("name", Value::Str("Label".into())), ("type", wire("TEXT"))]);
        let mut inner = text(2, "A", drawn(&[(0, 1, 0.0)], "LTR"));
        inner.insert("parentIndex", object([("guid", id(3)), ("position", Value::Str("a".into()))]));
        inner.insert("componentPropRefs", Value::Array(vec![object([("defID", id(8)), ("componentPropNodeField", wire("TEXT_DATA"))])]));
        let made = object([("guidPath", path()), ("derivedTextData", drawn(&[(0, 2, 0.0)], "LTR"))]);
        let instance = vec![
            ("symbolData", object([("symbolID", id(3)), ("symbolOverrides", Value::Array(overrides))])),
            ("componentPropAssignments", Value::Array(given)), ("derivedSymbolData", Value::Array(vec![made])),
        ];
        let component = layer(3, "SYMBOL", vec![("componentPropDefs", Value::Array(vec![label]))]);
        open(vec![component, inner, layer(4, "INSTANCE", instance), text(5, "A", drawn(&[(0, 1, 0.0)], "LTR"))])
    }

    fn path() -> Value {
        object([("guids", Value::Array(vec![write_id(Id::new(1, 2))]))])
    }

    #[test]
    fn letters_inside_instances_are_found() {
        let said = || object([("characters", Value::Str("Z".into()))]);
        let over = object([("guidPath", path()), ("textData", said())]);
        let given = object([("defID", write_id(Id::new(1, 8))), ("value", object([("textValue", said())]))]);
        for (overrides, given) in [(vec![over], vec![]), (vec![], vec![given])] {
            let mut s = open_with_instance(overrides, given);
            let shown = s.call("query_nodes", &json!({"type": "TEXT", "in": "1:4", "insideInstances": true})).unwrap();
            assert_eq!(shown["nodes"][0]["characters"], "Z");
            assert_eq!(size(&mut s, "1:5", "ZZ"), [12.0, 15.0]);
        }
    }
}
