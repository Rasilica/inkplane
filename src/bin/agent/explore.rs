//! Compare the same copy across art directions without replacing the MCP draft.
use super::*;
#[path = "sections.rs"]
mod sections;

const DIRECTIONS: [&str; 3] = ["studio", "editorial", "compact"];

// Each index corresponds to a direction in DIRECTIONS.
const TONES: [&str; 3] = ["bold", "warm", "precise"];
const GOALS: [&str; 3] = ["convert", "story", "compare"];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Brand {
    name: String,
    accent: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tone: Option<String>,
}

struct Signals {
    style: Option<usize>,
    goal: Option<usize>,
    tone: Option<usize>,
}

impl Signals {
    fn parse(words: &str, brand: Option<&Brand>, goal: Option<&str>) -> Result<Self> {
        let pick = |explicit: Option<&str>, names: [&str; 3], aliases: [&[&str]; 3]| {
            if let Some(s) = explicit {
                return names
                    .iter()
                    .position(|name| *name == s)
                    .map(Some)
                    .ok_or("unknown design intent");
            }
            let mut found = (0..3).filter(|&i| {
                mentions(words, names[i]) || aliases[i].iter().any(|t| mentions(words, t))
            });
            let first = found.next();
            if found.next().is_some() {
                return Err("conflicting design intent");
            }
            Ok(first)
        };
        Ok(Self {
            style: pick(
                None,
                DIRECTIONS,
                [
                    &["스튜디오"],
                    &["magazine", "잡지", "에디토리얼"],
                    &["dense", "촘촘", "간결", "컴팩트", "콤팩트"],
                ],
            )?,
            goal: pick(
                goal,
                GOALS,
                [
                    &["conversion", "예약 유도", "구매 유도", "가입 유도"],
                    &["storytelling", "이야기", "스토리텔링"],
                    &["comparison", "비교"],
                ],
            )?,
            tone: pick(
                brand.and_then(|b| b.tone.as_deref()),
                TONES,
                [&["강렬", "대담"], &["따뜻", "포근"], &["정밀", "정확한"]],
            )?,
        })
    }
    fn preferred(&self) -> usize {
        self.style.or(self.goal).or(self.tone).unwrap_or(0)
    }
    fn matches(&self, i: usize) -> Vec<&'static str> {
        [
            ("style", self.style),
            ("goal", self.goal),
            ("tone", self.tone),
        ]
        .into_iter()
        .filter_map(|(name, n)| (n == Some(i)).then_some(name))
        .collect()
    }
    fn rank(&self, i: usize) -> [bool; 3] {
        [self.style, self.goal, self.tone].map(|n| n != Some(i))
    }
}

// Preserve the requested RGB if possible, otherwise try 5% steps towards the text color.
fn accent_on(accent: &str, paper: &str, ink: &str) -> Result<String> {
    let bg = lum(paper)?;
    if contrast(lum(accent)?, bg) >= 3. {
        return Ok(accent.to_string());
    }
    let rgb = |s: &str| [1, 3, 5].map(|i| u32::from_str_radix(&s[i..i + 2], 16).unwrap());
    let [r, g, b] = rgb(accent);
    let [x, y, z] = rgb(ink);
    for n in 1..=20 {
        let mix = |a: u32, b: u32| (a * (20 - n) + b * n + 10) / 20;
        let color = format!("#{:02X}{:02X}{:02X}", mix(r, x), mix(g, y), mix(b, z));
        if contrast(lum(&color)?, bg) >= 3. {
            return Ok(color);
        }
    }
    Err("insufficient accent contrast")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    prompt: String,
    brand: Option<Brand>,
    goal: Option<String>,
    content: Option<Value>,
    widths: Option<Vec<u16>>,
    feedback: Option<Vec<Capture>>,
}

struct Intent {
    brief: Value,
    sections: Vec<sections::Section>,
    widths: Vec<u16>,
    signals: Signals,
    brand: Option<Brand>,
    dark: bool,
}

fn mentions(words: &str, term: &str) -> bool {
    if term.is_ascii() {
        words
            .split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| word == term)
    } else {
        words.contains(term)
    }
}

fn widths(words: &str, explicit: Option<Vec<u16>>) -> Result<Vec<u16>> {
    let list = explicit.unwrap_or_else(|| {
        let mut found = Vec::new();
        for (width, terms) in [
            (390, ["mobile", "phone", "모바일", "휴대폰"]),
            (768, ["tablet", "태블릿", "타블렛", "아이패드"]),
            (1440, ["desktop", "데스크톱", "데스크탑", "pc"]),
        ] {
            if terms.iter().any(|w| mentions(words, w)) {
                found.push(width);
            }
        }
        if found.is_empty() {
            vec![390, 768, 1440]
        } else {
            found
        }
    });
    if !(1..=3).contains(&list.len())
        || list
            .iter()
            .enumerate()
            .any(|(i, w)| !(320..=1920).contains(w) || list[..i].contains(w))
    {
        return Err("expected 1-3 unique widths between 320 and 1920");
    }
    Ok(list)
}

fn columns(words: &str) -> Result<i32> {
    let mut result = None;
    for ending in ["열", "column"] {
        for (pos, _) in words.match_indices(ending) {
            let prefix = words[..pos].trim_end_matches([' ', '-']);
            let start = prefix.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            if start == prefix.len() {
                continue;
            }
            let n = prefix[start..]
                .parse::<i32>()
                .map_err(|_| "invalid column count")?;
            if !(1..=4).contains(&n) || result.is_some_and(|prev| prev != n) {
                return Err("choose a single column count from 1 to 4");
            }
            result = Some(n)
        }
    }
    Ok(result.unwrap_or(3))
}

fn parse(
    prompt: &str,
    explicit: Option<Vec<u16>>,
    content: Option<Value>,
    brand: Option<Brand>,
    goal: Option<&str>,
) -> Result<Intent> {
    if !valid_text(prompt) {
        return Err("expected a short single-line prompt");
    }
    let clean = prompt.replace(['“', '”'], "\"");
    let parts: Vec<_> = clean.split('"').collect();
    let copy: Vec<_> = parts.iter().skip(1).step_by(2).copied().collect();
    if parts.len() % 2 == 0 || copy.len() > 3 || copy.iter().any(|s| !valid_text(s)) {
        return Err("quote title, introduction and action in order");
    }
    let words = parts
        .iter()
        .step_by(2)
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|w| mentions(&words, w));
    let signals = Signals::parse(&words, brand.as_ref(), goal)?;
    let dark = has(&["dark", "다크", "어두", "어둡"]);
    if dark && has(&["light", "밝은", "밝게", "라이트"]) {
        return Err("conflicting style requests");
    }
    let count = columns(&words)?;
    let mut sections = Vec::new();
    let mut brief = if let Some(content) = content {
        if !copy.is_empty() {
            return Err("use content or quoted copy");
        }
        if content.get("sections").is_some() {
            let (screen, blocks) = sections::parse(content, dark, count)?;
            sections = blocks;
            screen
        } else {
            starter::custom(content, dark, count)?
        }
    } else {
        let normalized = words.replace(|c: char| c.is_ascii_punctuation(), " ");
        starter::expand(json!({"prompt":normalized.trim()}))?
    };
    brief["react"] = json!(false);
    brief["optimize"] = json!(true);
    brief["system"]["columns"] = json!(count);
    if let Some(title) = copy.first() {
        brief["items"][1]["text"] = json!(title)
    }
    if let Some(intro) = copy.get(1) {
        brief["items"][2]["text"] = json!(intro)
    }
    if let Some(action) = copy.get(2) {
        for card in &mut brief["items"].as_array_mut().unwrap()[3..] {
            card["action"] = json!(action)
        }
    }
    if let Some(b) = &brand {
        let label = brief["items"][0]["text"].as_str().unwrap();
        if b.name.len() > 64 || !valid_text(&b.name) || !valid_text(label) {
            return Err("invalid brand name or label");
        }
        brief["items"][0]["text"] = json!(format!("{} · {label}", b.name));
    }
    Ok(Intent {
        brief,
        sections,
        widths: widths(&words, explicit)?,
        signals,
        brand,
        dark,
    })
}

fn style_at_width(intent: &Intent, style: usize, width: u16) -> Result<Value> {
    let mut brief = intent.brief.clone();
    let (bg, ink, accent) = match (style, intent.dark) {
        (0, false) => ("#F5F5F0", "#18182A", "#4432CD"),
        (0, true) => ("#151529", "#F7F5FF", "#B9B0FF"),
        (1, false) => ("#FCF4E5", "#321B17", "#A5311E"),
        (1, true) => ("#231619", "#FFF4E4", "#FFAC81"),
        (_, false) => ("#F1F7F4", "#102C27", "#005A4C"),
        (_, true) => ("#0C2320", "#F3FAF3", "#95E9C8"),
    };
    let (bg, ink) = match (intent.signals.tone, intent.dark) {
        (Some(0), false) => ("#FFFFFF", "#101014"),
        (Some(0), true) => ("#101014", "#FFFFFF"),
        (Some(1), false) => ("#FFF7EB", "#39221B"),
        (Some(1), true) => ("#291D1B", "#FFF3DF"),
        (Some(2), false) => ("#F3F6FA", "#142538"),
        (Some(2), true) => ("#0F1B28", "#EFF6FF"),
        _ => (bg, ink),
    };
    let color = intent.brand.as_ref().map_or(accent, |b| b.accent.as_str());
    let accent = accent_on(color, bg, ink)?;
    let small = width < 600;
    let pad = (width / [18, 15, 28][style]).clamp(16, 96);
    let base_gap = if small { [16, 20, 12] } else { [28, 36, 16] }[style];
    let tone_gap = match intent.signals.tone {
        Some(1) => 2,
        Some(2) => -2,
        _ => 0,
    };
    let goal_gap = match intent.signals.goal {
        Some(1) => 6,
        Some(2) => -4,
        _ => 0,
    };
    let gap = (base_gap + tone_gap + goal_gap).max(8);
    brief["width"] = json!(width);
    brief["variants"][0] =
        json!({"background":bg,"ink":ink,"accent":accent,"padding":pad,"gap":gap});
    set_type(&mut brief["system"], intent, style, width);
    Ok(brief)
}

fn set_type(sys: &mut Value, intent: &Intent, style: usize, width: u16) {
    let convert = intent.signals.goal == Some(0);
    let heading = (width / [17, 15, 23][style]).clamp(32, [68, 80, 48][style]);
    let lift = if intent.signals.goal == Some(1) {
        8
    } else if intent.signals.tone == Some(0) {
        4
    } else {
        0
    };
    let cap = if intent.sections.is_empty() {
        3
    } else {
        [2, 1, 4][style]
    };
    sys["columns"] = json!(sys["columns"].as_u64().unwrap().min(cap));
    sys["font"] = json!(["system-ui", "serif", "sans-serif"][style]);
    sys["buttonHeight"] = json!([52, 56, 44][style] + if convert { 8 } else { 0 });
    sys["heading"] = json!((heading + lift).min(80));
    sys["cardHeading"] = json!([24, 28, 20][style]);
    sys["body"] = json!(if width < 600 { 16 } else { [18, 19, 16][style] });
    sys["minColumn"] = json!(if intent.brand.is_some() && width >= 720 {
        192
    } else if intent.signals.goal == Some(2) {
        [208, 224, 192][style]
    } else {
        [240, 270, 208][style]
    });
    sys["centerButtons"] = json!(style == 0 || convert);
}

// Keep header art out of text measurements and out of the way of long copy.
fn header_art(frame: &mut Value, view: &mut Value, style: usize, samples: &Value) {
    let width = frame["width"].as_i64().unwrap();
    if width < 720 {
        return;
    }
    let pad = view["tokens"]["padding"].as_i64().unwrap();
    let space = width - 2 * pad;
    let max_text = space * 3 / 4;
    let layers = frame["layers"].as_array_mut().unwrap();
    for (l, key) in layers.iter().zip(["label", "title", "intro"]) {
        let em = samples[key]["em"]
            .as_f64()
            .unwrap_or_else(|| estimated_em(l["text"].as_str().unwrap()));
        if em * l["h"].as_f64().unwrap() > max_text as f64 {
            return;
        }
    }
    for l in &mut layers[..3] {
        l["w"] = json!(max_text)
    }
    let height = layers[2]["y"].as_i64().unwrap() + layers[2]["h"].as_i64().unwrap() - pad;
    let d = height.min(space / 4 - 24);
    let x = width - pad - d;
    let y = pad + (height - d) / 2;
    let start = layers.len();
    let mut art = format!(
        "<style>@media(min-width:{width}px){{section [data-id=label],section [data-id=title],section [data-id=intro]{{max-width:{max_text}px}}}}@media(max-width:{}px){{.art{{display:none}}}}</style><div aria-hidden='true' class='art'>",
        width - 1
    );
    let accent = view["tokens"]["accent"].as_str().unwrap();
    let ink = view["tokens"]["ink"].as_str().unwrap();
    let paper = view["tokens"]["background"].as_str().unwrap();
    let group = view["layers"].as_object().unwrap().len() + 1;
    let mut shape = |kind: &str, x: i64, y: i64, w: i64, h: i64, color: &str| {
        let radius = if kind == "ellipse" { "50%" } else { "0" };
        art.push_str(&format!("<i style='position:absolute;left:{x}px;top:{y}px;width:{w}px;height:{h}px;border-radius:{radius};background:{color}'></i>"));
        layers.push(json!({"kind":kind,"x":x,"y":y,"w":w,"h":h,"color":color,"group":group,"text":"","stroke":0,"bold":false,"hidden":false}));
    };
    match style {
        0 => {
            for i in 0..6 {
                let r = d - i * d / 8;
                shape(
                    "ellipse",
                    x + d - r,
                    y + (d - r) / 2,
                    r,
                    r,
                    if i % 2 == 0 { accent } else { paper },
                );
            }
        }
        1 => {
            let petal = d / 3;
            for i in 0..12 {
                let (sin, cos) = (std::f64::consts::TAU * i as f64 / 12.).sin_cos();
                let offset = |v: f64| ((1. + v) * (d - petal) as f64 / 2.).round() as i64;
                shape(
                    "ellipse",
                    x + offset(cos),
                    y + offset(sin),
                    petal,
                    petal,
                    accent,
                );
            }
            shape(
                "ellipse",
                x + d / 5,
                y + d / 5,
                d - 2 * (d / 5),
                d - 2 * (d / 5),
                accent,
            );
            shape("ellipse", x + d / 3, y + d / 3, petal, petal, ink);
        }
        _ => {
            for i in 0..5 {
                let h = (i + 1) * d / 5;
                shape(
                    "rect",
                    x + i * d / 5,
                    y + d - h,
                    d / 6,
                    h,
                    if i == 4 { ink } else { accent },
                );
            }
        }
    }
    art.push_str("</div></section>");
    let html = view["html"]
        .as_str()
        .unwrap()
        .strip_suffix("</section>")
        .unwrap();
    view["html"] = json!(format!("{html}{art}"));
    view["layers"]["art"] = json!((start..layers.len()).collect::<Vec<_>>());
}

fn candidate(
    intent: &Intent,
    style: usize,
    feedback: &mut impl Iterator<Item = Capture>,
    measured: bool,
) -> Result<Value> {
    let mut assets = Value::Null;
    let mut frames = Vec::new();
    let mut views = Vec::new();
    let mut warnings = 0;
    let name = DIRECTIONS[style];
    let order = sections::plan(&intent.sections, style);
    for &width in &intent.widths {
        let mut brief = style_at_width(intent, style, width)?;
        let mut key = format!(
            "{name}-{width}-{}-{}",
            intent.dark, brief["system"]["columns"]
        );
        if intent.brand.is_some() || intent.signals.goal.is_some() || intent.signals.tone.is_some()
        {
            key += &json!([
                intent.signals.goal,
                intent.signals.tone,
                intent.brand.as_ref().map(|b| &b.accent)
            ])
            .to_string();
        }
        sections::append(&order, &mut brief, &mut key);
        if measured {
            let capture = feedback.next().ok_or("missing view measurements")?;
            capture.apply(&key, &mut brief)?;
        }
        let samples = brief["measurements"][0].clone();
        let mut out = if order.is_empty() {
            compile(brief)?
        } else {
            build(brief, Mode::Sections(style))?.0
        };
        if frames.is_empty() {
            assets = out["project"]["assets"].take();
        }
        let mut frame = out["project"]["frames"][0].take();
        let mut view = out["reports"][0].take();
        view["key"] = json!(key);
        view["width"] = json!(width);
        view["height"] = frame["height"].clone();
        view["html"] = out["html"].take();
        view["tokens"] = out["tokens"][0].take();
        view["accentAdjusted"] = json!(
            intent
                .brand
                .as_ref()
                .is_some_and(|b| view["tokens"]["accent"] != b.accent)
        );
        view["system"] = out["system"].take();
        if order.is_empty() {
            let columns = (1..=3)
                .filter(|i| {
                    let index = view["layers"][format!("option{i}")][0].as_u64().unwrap() as usize;
                    frame["layers"][index]["y"] == frame["layers"][3]["y"]
                })
                .count();
            view["columns"] = json!(columns);
        } else {
            sections::describe(&order, &mut view, &frame);
        }
        warnings += view["issues"].as_array().unwrap().len();
        header_art(&mut frame, &mut view, style, &samples);
        frames.push(frame);
        views.push(view);
    }
    let mut project = json!({"version":2,"active":0});
    project["frames"] = Value::Array(frames);
    if !assets.is_null() {
        project["assets"] = assets;
    }
    let mut candidate =
        json!({"name":name,"matches":intent.signals.matches(style),"warnings":warnings});
    candidate["views"] = Value::Array(views);
    candidate["project"] = project;
    Ok(candidate)
}

pub(crate) fn explore(input: Value) -> Result<Value> {
    if !input.is_object()
        || input
            .get("brand")
            .is_some_and(|b| !b.is_object() || b.get("tone").is_some_and(Value::is_null))
        || ["content", "feedback", "widths", "goal"]
            .iter()
            .any(|key| input.get(key).is_some_and(Value::is_null))
        || input["feedback"]
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| !row.is_object()))
    {
        return Err("expected exploration object");
    }
    let req: Request = serde_json::from_value(input).map_err(|_| "invalid exploration request")?;
    let intent = parse(
        &req.prompt,
        req.widths,
        req.content,
        req.brand,
        req.goal.as_deref(),
    )?;
    let measured = req.feedback.is_some();
    let mut feedback = req.feedback.unwrap_or_default().into_iter();
    if measured && feedback.len() != DIRECTIONS.len() * intent.widths.len() {
        return Err("expected a capture per direction and width");
    }
    let candidates = (0..DIRECTIONS.len())
        .map(|i| candidate(&intent, i, &mut feedback, measured))
        .collect::<Result<Vec<_>>>()?;
    let best = (0..candidates.len())
        .min_by_key(|&i| {
            (
                candidates[i]["warnings"].as_u64().unwrap(),
                intent.signals.rank(i),
            )
        })
        .unwrap();
    let signals = &intent.signals;
    let preferred = signals.preferred();
    let tied = candidates
        .iter()
        .filter(|c| c["warnings"] == candidates[best]["warnings"])
        .count();
    let reason = if best != preferred || tied == 1 {
        "warnings"
    } else {
        signals.matches(best).first().copied().unwrap_or("default")
    };
    let mut result = json!({"intent":{"widths":intent.widths,"preferred":DIRECTIONS[preferred],"dark":intent.dark,
        "brand":intent.brand,"goal":signals.goal.map(|i|GOALS[i]),"tone":signals.tone.map(|i|TONES[i]),
        "columns":intent.brief["system"]["columns"]},
        "best":best,"reason":reason,"measured":measured});
    result["candidates"] = Value::Array(candidates);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_keeps_case_or_uses_first_passing_step() {
        assert_eq!(
            accent_on("#ab0022", "#FFFFFF", "#000000"),
            Ok("#ab0022".into())
        );
        assert_eq!(
            accent_on("#FFFFFF", "#FFFFFF", "#000000"),
            Ok("#8C8C8C".into())
        );
        assert!(accent_on("#abcdé", "#FFFFFF", "#000000").is_err());
    }
}
