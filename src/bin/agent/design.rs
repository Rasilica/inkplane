#[path = "explore.rs"]
mod explore;
#[path = "feature.rs"]
mod feature;
pub(crate) use explore::explore;
#[path = "pages.rs"]
mod pages;
pub(crate) use pages::pages;
#[path = "react.rs"]
mod react;
#[path = "starter.rs"]
mod starter;
use inkplane::Project;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
pub(super) use starter::compose;
use std::collections::BTreeMap;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Brief {
    #[serde(skip)]
    direction: Option<usize>,
    #[serde(default)]
    react: bool,
    width: u16,
    height: u16,
    items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    components: Value,
    #[serde(skip)]
    instances: BTreeMap<usize, Value>,
    #[serde(default)]
    variants: Vec<Tokens>,
    #[serde(default)]
    reference: Option<Value>,
    #[serde(rename = "referenceFrame", skip_serializing_if = "Option::is_none")]
    reference_frame: Option<usize>,
    #[serde(default)]
    optimize: bool,
    #[serde(default)]
    repair: bool,
    system: Option<System>,
    measurements: Option<Vec<BTreeMap<String, Measurement>>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    key: String,
    samples: Value,
}

impl Capture {
    fn apply(self, key: &str, brief: &mut Value) -> Result<()> {
        if self.key != key
            || !self
                .samples
                .as_object()
                .is_some_and(|m| m.values().all(|s| s.get("contrast").is_some()))
        {
            return Err("mismatched view measurements");
        }
        brief["measurements"] = Value::Array(vec![self.samples]);
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Measurement {
    text: String,
    em: f64,
    contrast: Option<f64>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Item {
    id: String,
    role: String,
    text: String,
    #[serde(default)]
    indent: u16,
    #[serde(default)]
    description: String,
    #[serde(default)]
    action: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    icon: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    src: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<u16>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct Tokens {
    background: String,
    ink: String,
    accent: String,
    padding: u16,
    gap: u16,
}
impl Default for Tokens {
    fn default() -> Self {
        Self {
            background: "#ffffff".into(),
            ink: "#151515".into(),
            accent: "#164ec8".into(),
            padding: 24,
            gap: 16,
        }
    }
}
pub(super) fn detach_assets(book: &mut Value) -> Result<Option<Value>> {
    let Some(assets) = book.as_object_mut().and_then(|obj| obj.remove("assets")) else {
        return Ok(None);
    };
    let mut pixels = 0;
    for src in assets.as_object().ok_or("invalid assets")?.values() {
        pixels += starter::pixels(src.as_str().ok_or("invalid image")?)?;
        if pixels > 16_000_000 {
            return Err("image pixel budget exceeded");
        }
    }
    Ok(Some(assets))
}
fn reference_style(mut book: Value, index: usize) -> Result<Value> {
    detach_assets(&mut book)?;
    let mut project = Project::default();
    project.apply(&json!({"load":book}).to_string())?;
    project
        .analyze_frame(index)
        .ok_or("unknown reference frame")
}
fn extract(book: Value, index: usize) -> Result<Tokens> {
    let mut info = reference_style(book, index)?;
    serde_json::from_value(info["variants"][0].take()).map_err(|_| "invalid reference tokens")
}
use inkplane::analysis::{contrast, lum, readable};
fn issues(b: &Brief, t: &Tokens) -> Result<Vec<String>> {
    let bg = lum(&t.background)?;
    let mut out = vec![];
    if contrast(bg, lum(&t.ink)?) < 4.5 {
        out.push("ink.contrast".into())
    }
    if b.items
        .iter()
        .any(|i| matches!(i.role.as_str(), "button" | "card"))
        && contrast(bg, lum(&t.accent)?) < 3.
    {
        out.push("accent.contrast".into())
    }
    if t.gap < 8 {
        out.push("gap.small".into())
    }
    Ok(out)
}
#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct System {
    font: Option<Font>,
    card_heading: Option<i32>,
    center_buttons: bool,
    fit_height: bool,
    columns: i32,
    min_column: i32,
    heading: i32,
    body: i32,
    button_height: i32,
}
#[derive(Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
enum Font {
    Serif,
    SansSerif,
    SystemUi,
    Monospace,
}
impl System {
    fn section_heading(self) -> i32 {
        (self.card_heading.unwrap_or(self.heading) + 6).min(self.heading)
    }
    fn family(self) -> &'static str {
        match self.font {
            None => "Arial,sans-serif",
            Some(Font::Serif) => "serif",
            Some(Font::SansSerif) => "sans-serif",
            Some(Font::SystemUi) => "system-ui",
            Some(Font::Monospace) => "monospace",
        }
    }
}
impl Default for System {
    fn default() -> Self {
        Self {
            font: None,
            card_heading: None,
            center_buttons: false,
            fit_height: false,
            columns: 3,
            min_column: 240,
            heading: 32,
            body: 16,
            button_height: 48,
        }
    }
}
impl System {
    fn valid(self) -> bool {
        (1..=4).contains(&self.columns)
            && (120..=960).contains(&self.min_column)
            && (16..=80).contains(&self.heading)
            && (14..=24).contains(&self.body)
            && self.heading >= self.body
            && self
                .card_heading
                .is_none_or(|h| (self.body..=self.heading).contains(&h))
            && (40..=96).contains(&self.button_height)
    }
    fn breakpoints(self, width: u16, t: &Tokens) -> impl Iterator<Item = (i32, i32)> {
        let available = i32::from(width) - 2 * i32::from(t.padding);
        let gap = i32::from(t.gap);
        (2..=self.columns)
            .map(move |n| (n, n * self.min_column + (n - 1) * gap))
            .take_while(move |&(_, min)| min <= available)
    }
    fn start(self, b: &Brief, t: &Tokens, html: &mut String) -> i32 {
        let pad = t.padding;
        let gap = t.gap;
        let mut cols = 1;
        html.push_str(&format!("<section style='width:min(100%,{}px);min-height:{}px;background:{};padding:{pad}px;box-sizing:border-box;container-type:inline-size'><div class='g{gap}' style='display:grid;gap:{gap}px;grid-template-columns:repeat(var(--cols,1),minmax(0,1fr))'>",b.width,if self.fit_height {64}else{b.height},t.background));
        // Rules are scoped to this palette, whose spacing can differ from its siblings.
        let mut rules = String::new();
        for (n, required) in self.breakpoints(b.width, t) {
            cols = n;
            let balanced = if b.direction.is_some() && n != 3 {
                format!(";--four:{n}")
            } else {
                String::new()
            };
            rules.push_str(&format!(
                "@container (min-width:{required}px){{.g{gap}{{--cols:{n}{balanced}}}}}"
            ));
        }
        html.push_str(&format!("<style>{rules}</style>"));
        cols
    }
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn estimated_em(text: &str) -> f64 {
    text.chars()
        .map(|c| if c.is_ascii() { 6 } else { 10 })
        .sum::<i32>() as f64
        / 10.
}

struct Output {
    layers: Vec<Value>,
    warnings: Vec<String>,
    repair: bool,
}
impl Output {
    fn size(
        &mut self,
        key: &str,
        text: &str,
        size: i32,
        width: i32,
        sample: Option<&Measurement>,
    ) -> Result<i32> {
        let em = if let Some(m) = sample {
            if m.text != text
                || !(0.0001..=4096.).contains(&m.em)
                || m.contrast.is_some_and(|c| !(1.0..=21.).contains(&c))
            {
                return Err("invalid or stale measurement");
            }
            // Pixels describe the last capture, even when this pass changes the palette.
            match m.contrast {
                None => self.warnings.push(format!("{key}.clipped")),
                Some(c) if c < 4.5 => self.warnings.push(format!("{key}.pixel_contrast")),
                _ => {}
            }
            m.em
        } else {
            text.split('\n').map(estimated_em).fold(0.0, f64::max)
        };
        let width = f64::from(width);
        let size = if self.repair {
            size.min(((width / em + 1e-9) as i32).max(14))
        } else {
            size
        };
        if em * f64::from(size) > width + 1e-8 {
            self.warnings.push(format!("{key}.text_width"))
        }
        Ok(size)
    }
}

fn render(
    b: &Brief,
    t: &Tokens,
    html: Option<&mut String>,
    repair: bool,
    variant: usize,
) -> Result<(Value, Value)> {
    let emit = html.is_some();
    let mut scratch = String::new();
    let html = html.unwrap_or(&mut scratch);
    let samples = b.measurements.as_ref().map(|v| &v[variant]);
    let mut out = Output {
        layers: vec![],
        warnings: issues(b, t)?,
        repair,
    };
    let mut ids = BTreeMap::new();
    let pad = i32::from(t.padding);
    let gap = i32::from(t.gap);
    let width = i32::from(b.width) - 2 * pad;
    let sys = b.system.unwrap_or_default();
    let responsive = b.system.is_some();
    let cols = if responsive {
        sys.start(b, t, html)
    } else {
        html.push_str(&format!(
            "<section style='width:{}px;height:{}px;background:{}'>",
            b.width, b.height, t.background
        ));
        1
    };
    let mut y = pad;
    let button_text = readable(lum(&t.accent)?);
    let mut pair = None;
    let mut features = BTreeMap::new();
    let mut grid_cols = cols;
    let mut col = 0;
    let mut row = 0;
    for (index, i) in b.items.iter().enumerate() {
        let card = i.role == "card";
        let indent = if repair { 0 } else { i32::from(i.indent) };
        if indent != 0 {
            out.warnings.push(format!("{}.alignment", i.id))
        }
        if b.direction.is_some() && card && (index == 0 || b.items[index - 1].role != "card") {
            let count = b.items[index..]
                .iter()
                .take_while(|item| item.role == "card")
                .count() as i32;
            // Four cards use 2+2 instead of leaving one alone on the last row.
            grid_cols = if count == 4 && cols == 3 {
                2
            } else {
                cols.min(count)
            };
            let tracks = if count == 4 { "--four" } else { "--cols" };
            html.push_str(&format!("<div style='display:grid;grid-column:1/-1;gap:{gap}px;grid-template-columns:repeat(min({count},var({tracks},1)),minmax(0,1fr))'>"));
        }
        let edge = |n: i32| ((width + gap) * n + grid_cols / 2) / grid_cols;
        let mut x = pad + indent + if card { edge(col) } else { 0 };
        let mut w = if card {
            edge(col + 1) - edge(col) - gap
        } else {
            width
        } - indent;
        if let Some(style) = b.direction
            && i.role == "image"
        {
            let layout = feature::Pair::new(b, t, index, y, style, samples);
            layout.open(html, gap);
            x = layout.image_x;
            w = layout.image_width;
            pair = Some(layout);
        } else if let Some(layout) = &pair {
            x = layout.text_x;
            w = layout.text_width;
        }
        let start = out.layers.len();
        let mut top = y;
        if i.role == "image" {
            let h = i32::from(i.height.unwrap());
            if w <= 0 {
                return Err("insufficient image width");
            }
            out.layers.push(json!({"kind":"image","x":x,"y":y,"w":w,"h":h,"color":"#ffffff","image":{"id":index+1,"zoom":100,"fx":50,"fy":50}}));
            if emit {
                html.push_str(&format!(r#"<img data-id="{}" alt="{}" src="{}" style="grid-column:1/-1;width:100%;height:{h}px;object-fit:cover">"#,i.id,escaped(&i.text).replace('"',"&quot;"),i.src));
            }
            top += h + gap;
        }
        if card {
            html.push_str(&format!("<article data-id='{}' style='display:flex;flex-direction:column;gap:{gap}px;margin-left:{indent}px;min-width:0'>",i.id))
        }
        let parts: &[(&str, &str)] = if i.role == "image" {
            &[]
        } else if card {
            &[
                ("heading", i.text.as_str()),
                ("body", i.description.as_str()),
                ("button", i.action.as_str()),
            ]
        } else {
            &[(i.role.as_str(), i.text.as_str())]
        };
        for &(role, text) in parts {
            let (tag, size, inset) = match role {
                "heading" if card => (
                    if b.direction.is_some() { "h3" } else { "h2" },
                    sys.card_heading.unwrap_or(sys.heading),
                    0,
                ),
                "heading" if b.direction.is_some() && i.id != "title" => {
                    ("h2", sys.section_heading(), 0)
                }
                "heading" => ("h1", sys.heading, 0),
                "eyebrow" => ("p", 14, 0),
                "body" => ("p", sys.body, 0),
                "button" => ("button", sys.body, 16),
                _ => return Err("unknown role"),
            };
            if w <= 2 * inset {
                return Err("insufficient width");
            }
            let key = if card {
                format!("{}.{}", i.id, role)
            } else {
                i.id.clone()
            };
            let sample = samples
                .map(|m| m.get(&key).ok_or("missing measurement"))
                .transpose()?;
            let decorated;
            let text = if role == "button" && !i.icon.is_empty() {
                decorated = format!("{text}  {}", i.icon);
                decorated.as_str()
            } else {
                text
            };
            let size = out.size(&key, text, size, w - 2 * inset, sample)?;
            let button = role == "button";
            let lines = text.split('\n').count() as i32;
            let h = if button {
                sys.button_height
            } else if lines > 1 {
                (size * 14 + 5) / 10
            } else {
                size
            };
            let mut color = t.ink.as_str();
            let mut background = "transparent";
            if button {
                background = &t.accent;
                color = &button_text;
                out.layers
                    .push(json!({"kind":"rect","x":x,"y":top,"w":w,"h":h,"color":background}));
            }
            let bold = role != "body";
            let font = sys.family();
            let align = if button && sys.center_buttons {
                "center"
            } else {
                "left"
            };
            out.layers.push(json!({"kind":"text","x":x+inset,"y":top+(h-size)/2,"w":w-2*inset,"h":size,"bold":bold,"text":text,"color":color}));
            if sys.font.is_some() || align == "center" {
                let family = if sys.font.is_some() { font } else { "" };
                out.layers.last_mut().unwrap()["style"] = json!({"font":family,"alignText":align});
            }
            if lines > 1 {
                let layer = out.layers.last_mut().unwrap();
                layer["y"] = json!(top);
                layer["h"] = json!(h * lines);
                layer["style"]["fontSize"] = json!(size);
                layer["style"]["leading"] = json!(140);
            }
            if emit {
                let weight = if bold { 700 } else { 400 };
                let position = if !responsive {
                    format!(
                        "position:absolute;left:{x}px;top:{top}px;width:{w}px;height:{h}px;white-space:pre"
                    )
                } else if lines > 1 {
                    "grid-column:1/-1;white-space:pre".into()
                } else if card && role == "body" {
                    "margin-top:auto".into()
                } else if card {
                    String::new()
                } else {
                    format!("grid-column:1/-1;margin-left:{indent}px")
                };
                html.push_str(&format!("<{tag} data-id='{key}' style='margin:0;{position};border:none;text-align:{align};box-sizing:border-box;min-width:0;overflow-wrap:anywhere;padding:0 {inset}px;background:{background};color:{color};font:{weight} {size}px/{h}px {font}'>{}</{tag}>",escaped(text)));
            }
            top += h * lines + gap;
        }
        if let Some(layout) = &pair {
            if index == layout.start {
                html.push_str(&format!(
                    "</div><div style='display:flex;flex-direction:column;gap:{gap}px'>"
                ));
                top = layout.text_y;
            } else if index == layout.start + 2 {
                html.push_str("</div></div>");
                let layout = pair.take().unwrap();
                top = top.max(layout.bottom);
                features.insert(&b.items[layout.start].id, layout.report);
            }
        }
        if !sys.fit_height && top - gap + pad > i32::from(b.height) {
            out.warnings.push(format!("{}.bounds", i.id))
        }
        ids.insert(&i.id, (start..out.layers.len()).collect::<Vec<_>>());
        if card || i.role == "button" {
            for layer in &mut out.layers[start..] {
                layer["group"] = json!(index + 1)
            }
        }
        if card {
            html.push_str("</article>");
            row = row.max(top - y - gap);
            col += 1;
            let end = b
                .items
                .get(index + 1)
                .is_none_or(|next| next.role != "card");
            if b.direction.is_some() && end {
                html.push_str("</div>");
            }
            if col == grid_cols || end {
                // Match flex auto margins when repaired card headings have different sizes.
                let first = out.layers.len() - col as usize * 4;
                for group in out.layers[first..].as_chunks_mut::<4>().0 {
                    let shift =
                        y + row - sys.button_height - group[2]["y"].as_i64().unwrap() as i32;
                    for layer in &mut group[1..] {
                        layer["y"] = json!(layer["y"].as_i64().unwrap() + i64::from(shift));
                    }
                }
                y += row + gap;
                row = 0;
                col = 0
            }
        } else {
            y = top
        }
    }
    if responsive {
        html.push_str("</div>")
    }
    html.push_str("</section>");
    let height = if sys.fit_height {
        (y - gap + pad).max(64)
    } else {
        i32::from(b.height)
    };
    if height > 4096 {
        return Err("fitted height exceeds 4096");
    }
    let mut report = json!({"layers":ids,"issues":out.warnings});
    if !features.is_empty() {
        report["features"] = json!(features);
    }
    Ok((
        json!({"version":1,"width":b.width,"height":height,"background":t.background,"layers":out.layers}),
        report,
    ))
}
fn valid_id(id: &str) -> bool {
    (1..=48).contains(&id.len())
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}
fn valid_text(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control)
}
pub fn compile(input: Value) -> Result<Value> {
    build(input, Mode::Design).map(|built| built.0)
}
#[derive(PartialEq)]
pub(super) enum Mode {
    Design,
    Review,
    Pages,
    Sections(usize),
}
pub(super) fn build(input: Value, mode: Mode) -> Result<(Value, Project, Option<Value>)> {
    let mut b = react::parse(starter::expand(input)?)?;
    if let Mode::Sections(style) = mode {
        b.direction = Some(style);
    }
    let review = mode == Mode::Review;
    if review {
        b.optimize = true;
        b.repair = true;
        b.react = false;
    }
    if !(1..=64).contains(&b.items.len())
        || !(64..=4096).contains(&b.width)
        || !(64..=4096).contains(&b.height)
        || b.variants.len() > 8
    {
        return Err("expected 1-64 items, 64-4096 px, up to 8 variants");
    }
    if b.items
        .iter()
        .any(|i| matches!(i.role.as_str(), "card" | "image"))
    {
        b.system.get_or_insert_with(System::default);
    }
    if b.system.is_some_and(|s| !s.valid()) {
        return Err("invalid design system");
    }
    let mut assets = BTreeMap::new();
    let mut pixels = 0;
    for (n, i) in b.items.iter().enumerate() {
        if !i.icon.is_empty()
            && (!matches!(i.role.as_str(), "card" | "button")
                || !matches!(i.icon.as_str(), "→" | "↗" | "✓" | "＋"))
        {
            return Err("invalid action icon");
        }
        if i.role == "image" {
            if i.indent != 0 || !matches!(i.height, Some(1..=4096)) {
                return Err("invalid image layout");
            }
            pixels += starter::pixels(&i.src)?;
            if pixels > 16_000_000 {
                return Err("image pixel budget exceeded");
            }
            assets.insert(n + 1, &i.src);
        } else if !i.src.is_empty() || i.height.is_some() {
            return Err("unexpected image fields");
        }
        if !valid_id(&i.id) || b.items[..n].iter().any(|j| j.id == i.id) {
            return Err("invalid or duplicate id");
        }
        if !valid_text(&i.text)
            || if i.role == "card" {
                !valid_text(&i.description) || !valid_text(&i.action)
            } else {
                !i.description.is_empty() || !i.action.is_empty()
            }
        {
            return Err("invalid single-line text");
        }
    }
    if let Some(book) = b.reference.take() {
        if !b.variants.is_empty() {
            return Err("use reference or variants");
        }
        b.variants
            .push(extract(book, b.reference_frame.take().unwrap_or(0))?);
    } else if b.reference_frame.is_some() {
        return Err("referenceFrame requires reference");
    }
    if b.variants.is_empty() {
        b.variants.push(Tokens::default())
    }
    let mut html = String::from(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>Inkplane</title><style>body{margin:0;display:flex;gap:16px;flex-wrap:wrap}section{position:relative;flex:none}</style>",
    );
    if b.system.is_some() {
        // Avoid reserving a viewport scrollbar before the first container query resolves.
        html.push_str("<style>html{overflow:hidden}body{height:100dvh;overflow:auto;align-content:flex-start}</style>");
    }
    let mut frames = vec![];
    let mut reports = vec![];
    let mut tokens = vec![];
    if let Some(samples) = &b.measurements {
        let count: usize = b
            .items
            .iter()
            .map(|i| match i.role.as_str() {
                "card" => 3,
                "image" => 0,
                _ => 1,
            })
            .sum();
        if samples.len() != b.variants.len() || samples.iter().any(|m| m.len() != count) {
            return Err("measurement count mismatch");
        }
    }
    for original in &b.variants {
        let mut t = original.clone();
        if t.padding > 128 || t.gap > 128 {
            return Err("spacing exceeds 128");
        }
        let bg = lum(&t.background)?;
        let ink = lum(&t.ink)?;
        let accent = lum(&t.accent)?;
        if b.repair {
            if contrast(bg, ink) < 4.5 {
                t.ink = readable(bg)
            }
            if contrast(bg, accent) < 3. {
                t.accent = readable(bg)
            }
            t.gap = t.gap.max(8);
        }
        tokens.push(t);
    }
    let assets = (!assets.is_empty()).then(|| json!(assets));
    if mode == Mode::Pages {
        let width = i32::from(b.width) - 2 * i32::from(tokens[0].padding);
        for item in b.items.iter_mut().filter(|i| i.role == "body") {
            item.text = pages::wrap(&item.text, width, b.system.unwrap().body);
        }
    }
    let mut trials = vec![];
    if b.optimize && b.items.iter().any(|i| i.role == "card") {
        let sys = b.system.unwrap();
        let mut best_count = usize::MAX;
        let mut chosen = sys.columns;
        'trial: for columns in (1..=sys.columns).rev() {
            b.system = Some(System { columns, ..sys });
            let mut count = 0;
            for (n, t) in tokens.iter().enumerate() {
                let (_, report) = match render(&b, t, None, b.repair, n) {
                    Err("fitted height exceeds 4096") if columns < sys.columns => continue 'trial,
                    other => other?,
                };
                count += report["issues"].as_array().unwrap().len();
            }
            trials.push(json!({"columns":columns,"warnings":count}));
            if count < best_count {
                chosen = columns;
                best_count = count
            }
            if count == 0 {
                break;
            }
        }
        b.system = Some(System {
            columns: chosen,
            ..sys
        });
    }
    for (variant, t) in tokens.iter().enumerate() {
        let initial = if b.repair {
            let (_, mut report) = render(&b, &b.variants[variant], None, false, variant)?;
            Some(report["issues"].take())
        } else {
            None
        };
        let (frame, mut report) = render(&b, t, (!review).then_some(&mut html), b.repair, variant)?;
        report["before"] = initial.unwrap_or_else(|| report["issues"].clone());
        frames.push(frame);
        reports.push(report);
    }
    let best = (0..reports.len())
        .min_by_key(|&i| reports[i]["issues"].as_array().unwrap().len())
        .unwrap();
    let react = if b.react {
        Some(react::export(&b, &tokens, &frames)?)
    } else {
        None
    };
    let mut project = Project::default();
    let mut load = json!({"load":{"version":2,"active":best}});
    load["load"]["frames"] = Value::Array(frames);
    project.apply(&load.to_string())?;
    drop(load);
    let mut result = json!({"best":best});
    result["reports"] = Value::Array(reports);
    if !trials.is_empty() {
        result["trials"] = Value::Array(trials);
    }
    if review {
        return Ok((result, project, assets));
    }
    result["html"] = Value::String(html);
    result["tokens"] = json!(tokens);
    result["system"] = json!(b.system);
    result["project"] = json!(project.snapshot());
    if let Some(images) = assets {
        result["project"]["assets"] = images;
    }
    if let Some(files) = react {
        result["react"] = files;
    }
    if !b.components.is_null() {
        result["library"] = json!({"components":b.components,"system":b.system,"variants":tokens});
    }
    Ok((result, project, None))
}
