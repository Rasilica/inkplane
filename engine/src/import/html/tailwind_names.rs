//! The utility behind a class name, without its variants.

use super::tailwind::{BREAKPOINTS, CHILDREN, Decls, palette};

fn all(keys: &[&str], value: &str) -> Decls {
    keys.iter().map(|k| ((*k).to_owned(), value.to_owned())).collect()
}

fn one(key: &str, value: impl Into<String>) -> Option<Decls> {
    Some(vec![(key.to_owned(), value.into())])
}

/// `[a_b]` or `(--x)` as CSS.
fn arbitrary(v: &str) -> Option<String> {
    if let Some(var) = v.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
        return var.starts_with("--").then(|| format!("var({var})"));
    }
    let inner = v.strip_prefix('[')?.strip_suffix(']')?;
    if inner.starts_with("url(") && inner.find(')') == Some(inner.len() - 1) {
        return Some(inner.to_owned());
    }
    let plain = inner.replace("\\_", "\u{1}").replace('_', " ").replace('\u{1}', "_");
    Some(if plain.contains("calc(") { sums(&plain) } else { plain })
}

/// Puts the spaces around operators that CSS wants and class names leave out.
fn sums(s: &str) -> String {
    let (mut out, mut name) = (String::new(), false);
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let next = chars.get(i + 1).copied().unwrap_or(' ');
        let last = out.chars().last().unwrap_or(' ');
        name = name && !matches!(c, ')' | ',') || c == '-' && next == '-';
        let minus = c == '-' && (last.is_alphanumeric() || matches!(last, '%' | ')')) && (next.is_ascii_digit() || matches!(next, '(' | '.' | 'v'));
        if !name && (matches!(c, '+' | '*' | '/') || minus) {
            out = format!("{} {c} ", out.trim_end());
        } else if c != ' ' || last != ' ' {
            out.push(c);
        }
    }
    out
}

fn number(v: &str) -> Option<f32> {
    v.parse::<f32>().ok().filter(|n| n.is_finite() && (0.0..100_000.0).contains(n))
}

/// A step of the spacing scale, a fraction or a keyword.
fn length(v: &str, axis: char) -> Option<String> {
    if let Some(a) = arbitrary(v) {
        return Some(a);
    }
    if let Some(n) = number(v) {
        return Some(format!("{}px", n * 4.0));
    }
    if let Some((a, b)) = v.split_once('/') {
        return Some(format!("{}%", number(a)? / number(b).filter(|b| *b > 0.0)? * 100.0));
    }
    Some(match v {
        "px" => "1px".into(),
        "full" => "100%".into(),
        "auto" | "none" => v.into(),
        "screen" => format!("100v{axis}"),
        "min" | "max" | "fit" => format!("{v}-content"),
        _ => return None,
    })
}

/// Named widths of `max-w-*` in px.
fn named(v: &str) -> Option<f32> {
    let names = ["3xs", "2xs", "xs", "sm", "md", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl"];
    let sizes = [256.0, 288.0, 320.0, 384.0, 448.0, 512.0, 576.0, 672.0, 768.0, 896.0, 1024.0, 1152.0, 1280.0];
    if let Some(screen) = v.strip_prefix("screen-") {
        return BREAKPOINTS.iter().find(|b| b.0 == screen).map(|b| b.1);
    }
    if v == "prose" {
        return Some(650.0);
    }
    names.iter().position(|n| *n == v).map(|i| sizes[i])
}

/// A color with an optional `/opacity`.
pub fn color(v: &str) -> Option<String> {
    let (name, alpha) = match v.rsplit_once('/') {
        Some((n, a)) if !a.ends_with([']', ')']) || a.starts_with('[') => (n, Some(a)),
        _ => (v, None),
    };
    let base = match name {
        "white" => "#ffffff".to_owned(),
        "black" => "#000000".to_owned(),
        "transparent" => "#00000000".to_owned(),
        "current" => "currentcolor".to_owned(),
        "inherit" => "inherit".to_owned(),
        _ => match arbitrary(name) {
            Some(a) => Some(a).filter(|a| a.starts_with('#') || a.starts_with("var(") || ["rgb", "hsl", "okl"].iter().any(|f| a.starts_with(f)))?,
            None => palette(name)?,
        },
    };
    let Some(alpha) = alpha else { return Some(base) };
    let alpha = match arbitrary(alpha) {
        Some(a) => a.parse::<f32>().ok()?,
        None => number(alpha)? / 100.0,
    };
    let hex = base.strip_prefix('#').filter(|h| h.len() == 6)?;
    let part = |i: usize| hex.get(i..i + 2).and_then(|p| u8::from_str_radix(p, 16).ok());
    Some(format!("rgba({}, {}, {}, {alpha})", part(0)?, part(2)?, part(4)?))
}

fn keyword(name: &str) -> Option<Decls> {
    let (k, v) = match name {
        "block" | "inline-block" | "inline" | "flex" | "inline-flex" | "grid" | "inline-grid" | "table" | "contents" | "flow-root" | "list-item" => ("display", name),
        "hidden" => ("display", "none"),
        "static" | "fixed" | "absolute" | "relative" | "sticky" => ("position", name),
        "visible" => ("visibility", "visible"),
        "invisible" => ("visibility", "hidden"),
        "flex-row" => ("flex-direction", "row"),
        "flex-row-reverse" => ("flex-direction", "row-reverse"),
        "flex-col" => ("flex-direction", "column"),
        "flex-col-reverse" => ("flex-direction", "column-reverse"),
        "flex-wrap" => ("flex-wrap", "wrap"),
        "flex-nowrap" => ("flex-wrap", "nowrap"),
        "flex-wrap-reverse" => ("flex-wrap", "wrap-reverse"),
        "flex-1" => ("flex", "1 1 0%"),
        "flex-auto" => ("flex", "1 1 auto"),
        "flex-initial" => ("flex", "0 1 auto"),
        "flex-none" => ("flex", "none"),
        "grow" | "flex-grow" => ("flex-grow", "1"),
        "grow-0" | "flex-grow-0" => ("flex-grow", "0"),
        "shrink" | "flex-shrink" => ("flex-shrink", "1"),
        "shrink-0" | "flex-shrink-0" => ("flex-shrink", "0"),
        "italic" => ("font-style", "italic"),
        "not-italic" => ("font-style", "normal"),
        "uppercase" | "lowercase" | "capitalize" => ("text-transform", name),
        "normal-case" => ("text-transform", "none"),
        "underline" | "line-through" | "overline" => ("text-decoration", name),
        "no-underline" => ("text-decoration", "none"),
        "font-sans" => ("font-family", "Inter, sans-serif"),
        "font-serif" => ("font-family", "Georgia, serif"),
        "font-mono" => ("font-family", "monospace"),
        "box-border" => ("box-sizing", "border-box"),
        "box-content" => ("box-sizing", "content-box"),
        "isolate" => ("isolation", "isolate"),
        _ => return None,
    };
    one(k, v)
}

fn fixed(name: &str) -> Option<Decls> {
    let pairs: &[(&str, &str)] = match name {
        "truncate" => &[("overflow", "hidden"), ("text-overflow", "ellipsis"), ("white-space", "nowrap")],
        "sr-only" => &[("position", "absolute"), ("width", "1px"), ("height", "1px"), ("overflow", "hidden"), ("visibility", "hidden")],
        "antialiased" => &[("-webkit-font-smoothing", "antialiased")],
        _ => return None,
    };
    Some(pairs.iter().map(|p| (p.0.to_owned(), p.1.to_owned())).collect())
}

fn spacing(prefix: &str, v: &str, negative: bool) -> Option<Decls> {
    let sign = |s: String| if !negative { s } else if s.starts_with(|c: char| c.is_ascii_digit()) { format!("-{s}") } else { format!("calc({s} * -1)") };
    let (family, side) = prefix.split_at_checked(1)?;
    let family = match family {
        "p" => "padding",
        "m" => "margin",
        _ => return None,
    };
    let sides: &[&str] = match side {
        "" => &[""],
        "x" => &["-left", "-right"],
        "y" => &["-top", "-bottom"],
        "t" => &["-top"],
        "r" | "e" => &["-right"],
        "b" => &["-bottom"],
        "l" | "s" => &["-left"],
        _ => return None,
    };
    let value = sign(length(v, 'w')?);
    Some(sides.iter().map(|s| (format!("{family}{s}"), value.clone())).collect())
}

fn sizes(prefix: &str, v: &str) -> Option<Decls> {
    let keys: &[&str] = match prefix {
        "w" => &["width"],
        "h" => &["height"],
        "size" => &["width", "height"],
        "min-w" => &["min-width"],
        "min-h" => &["min-height"],
        "max-w" => &["max-width"],
        "max-h" => &["max-height"],
        "basis" => &["flex-basis"],
        _ => return None,
    };
    let axis = if prefix.ends_with('h') { 'h' } else { 'w' };
    let value = match named(v).filter(|_| matches!(prefix, "max-w" | "min-w" | "w" | "basis")) {
        Some(n) => format!("{n}px"),
        None => length(v, axis)?,
    };
    Some(all(keys, &value))
}

fn places(prefix: &str, v: &str, negative: bool) -> Option<Decls> {
    let keys: &[&str] = match prefix {
        "inset" => &["inset"],
        "inset-x" => &["left", "right"],
        "inset-y" => &["top", "bottom"],
        "top" => &["top"],
        "right" | "end" => &["right"],
        "bottom" => &["bottom"],
        "left" | "start" => &["left"],
        _ => return None,
    };
    let value = length(v, 'w')?;
    Some(all(keys, &if negative { format!("calc({value} * -1)") } else { value }))
}

fn alignment(name: &str) -> Option<Decls> {
    let value = |v: &str| match v {
        "start" | "end" if name.starts_with("justify-") || name.starts_with("content-") => Some(format!("flex-{v}")),
        "between" | "around" | "evenly" => Some(format!("space-{v}")),
        "start" | "end" | "center" | "stretch" | "baseline" | "auto" | "normal" => Some(v.to_owned()),
        _ => None,
    };
    for (prefix, key) in [("justify-items-", "justify-items"), ("justify-self-", "justify-self"), ("justify-", "justify-content"), ("items-", "align-items"), ("content-", "align-content"), ("self-", "align-self"), ("place-items-", "place-items"), ("place-content-", "place-content"), ("place-self-", "place-self")] {
        if let Some(v) = name.strip_prefix(prefix) {
            return one(key, value(v)?);
        }
    }
    None
}

fn grid(prefix: &str, v: &str) -> Option<Decls> {
    let tracks = |v: &str| number(v).map(|n| format!("repeat({n}, minmax(0, 1fr))")).or_else(|| arbitrary(v)).or_else(|| (v == "none").then(|| v.into()));
    match prefix {
        "grid-cols" => one("grid-template-columns", tracks(v)?),
        "grid-rows" => one("grid-template-rows", tracks(v)?),
        "col-span" if v == "full" => one("grid-column", "1 / -1"),
        "col-span" => one("grid-column", format!("span {}", number(v)?)),
        "row-span" => one("grid-row", format!("span {}", number(v)?)),
        "col-start" => one("grid-column-start", number(v)?.to_string()),
        "col-end" => one("grid-column-end", number(v)?.to_string()),
        "row-start" => one("grid-row-start", number(v)?.to_string()),
        "grid-flow" => one("grid-auto-flow", v.replace('-', " ")),
        "order" => one("order", match v { "first" => "-9999".into(), "last" => "9999".into(), "none" => "0".into(), _ => number(v)?.to_string() }),
        "gap" => one("gap", length(v, 'w')?),
        "gap-x" => one("column-gap", length(v, 'w')?),
        "gap-y" => one("row-gap", length(v, 'w')?),
        "space-x" => one(&format!("{CHILDREN}margin-right"), length(v, 'w')?),
        "space-y" => one(&format!("{CHILDREN}margin-bottom"), length(v, 'w')?),
        _ => None,
    }
}

fn text(v: &str) -> Option<Decls> {
    let names = ["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "8xl", "9xl"];
    let sizes = [(12, "16px"), (14, "20px"), (16, "24px"), (18, "28px"), (20, "28px"), (24, "32px"), (30, "36px"), (36, "40px"), (48, "1"), (60, "1"), (72, "1"), (96, "1"), (128, "1")];
    let (size, line) = v.split_once('/').map_or((v, None), |(s, l)| (s, Some(l)));
    if let Some(at) = names.iter().position(|n| *n == size) {
        let line = match line {
            Some(l) => leading(l)?,
            None => sizes[at].1.to_owned(),
        };
        return Some(vec![("font-size".into(), format!("{}px", sizes[at].0)), ("line-height".into(), line)]);
    }
    if matches!(v, "left" | "center" | "right" | "justify" | "start" | "end") {
        return one("text-align", v);
    }
    match v {
        "ellipsis" | "clip" => return one("text-overflow", v),
        "wrap" => return one("white-space", "normal"),
        "nowrap" => return one("white-space", "nowrap"),
        _ => {}
    }
    match color(v) {
        Some(c) => one("color", c),
        None => one("font-size", arbitrary(v)?),
    }
}

fn leading(v: &str) -> Option<String> {
    let named = [("none", "1"), ("tight", "1.25"), ("snug", "1.375"), ("normal", "1.5"), ("relaxed", "1.625"), ("loose", "2")];
    named.iter().find(|n| n.0 == v).map(|n| n.1.to_owned()).or_else(|| arbitrary(v)).or_else(|| number(v).map(|n| format!("{}px", n * 4.0)))
}

fn type_setting(prefix: &str, v: &str) -> Option<Decls> {
    match prefix {
        "text" => text(v),
        "font" => {
            let weights = ["thin", "extralight", "light", "normal", "medium", "semibold", "bold", "extrabold", "black"];
            match weights.iter().position(|w| *w == v) {
                Some(at) => one("font-weight", ((at + 1) * 100).to_string()),
                None => one("font-family", arbitrary(v)?),
            }
        }
        "leading" => one("line-height", leading(v)?),
        "tracking" => {
            let named = [("tighter", "-0.05em"), ("tight", "-0.025em"), ("normal", "0em"), ("wide", "0.025em"), ("wider", "0.05em"), ("widest", "0.1em")];
            one("letter-spacing", named.iter().find(|n| n.0 == v).map(|n| n.1.to_owned()).or_else(|| arbitrary(v))?)
        }
        "line-clamp" => Some(vec![("overflow".into(), "hidden".into()), ("-webkit-line-clamp".into(), number(v)?.to_string())]),
        "whitespace" => one("white-space", v),
        "list" => one("list-style-type", arbitrary(v).or_else(|| matches!(v, "none" | "disc" | "decimal").then(|| v.to_owned()))?),
        "align" => one("vertical-align", v),
        _ => None,
    }
}

const RADII: [(&str, &str); 9] = [("none", "0px"), ("sm", "2px"), ("", "4px"), ("md", "6px"), ("lg", "8px"), ("xl", "12px"), ("2xl", "16px"), ("3xl", "24px"), ("full", "9999px")];

fn rounded(rest: &str) -> Option<Decls> {
    let (side, size) = match rest.split_once('-') {
        Some((s, v)) if ["t", "r", "b", "l", "tl", "tr", "br", "bl"].contains(&s) => (s, v),
        _ if ["t", "r", "b", "l", "tl", "tr", "br", "bl"].contains(&rest) => (rest, ""),
        _ => ("", rest),
    };
    let value = RADII.iter().find(|r| r.0 == size).map(|r| r.1.to_owned()).or_else(|| arbitrary(size))?;
    let corners: &[&str] = match side {
        "" => return one("border-radius", value),
        "t" => &["top-left", "top-right"],
        "r" => &["top-right", "bottom-right"],
        "b" => &["bottom-right", "bottom-left"],
        "l" => &["top-left", "bottom-left"],
        "tl" => &["top-left"],
        "tr" => &["top-right"],
        "br" => &["bottom-right"],
        _ => &["bottom-left"],
    };
    Some(corners.iter().map(|c| (format!("border-{c}-radius"), value.clone())).collect())
}

/// `border`, `divide`: a width, a style or a color, on some sides.
fn border(rest: &str) -> Option<Decls> {
    let (side, v) = rest.split_once('-').filter(|(s, _)| ["x", "y", "t", "r", "b", "l"].contains(s)).unwrap_or(if ["x", "y", "t", "r", "b", "l"].contains(&rest) { (rest, "") } else { ("", rest) });
    let sides: &[&str] = match side {
        "x" => &["-left", "-right"],
        "y" => &["-top", "-bottom"],
        "t" => &["-top"],
        "r" => &["-right"],
        "b" => &["-bottom"],
        "l" => &["-left"],
        _ => &[""],
    };
    let (what, value) = if v.is_empty() {
        ("width", "1px".to_owned())
    } else if let Some(n) = number(v) {
        ("width", format!("{n}px"))
    } else if matches!(v, "solid" | "dashed" | "dotted" | "double" | "none") {
        ("style", v.to_owned())
    } else if let Some(c) = color(v) {
        ("color", c)
    } else {
        ("width", arbitrary(v)?)
    };
    Some(sides.iter().map(|s| (format!("border{s}-{what}"), value.clone())).collect())
}

fn shadow(v: &str) -> Option<Decls> {
    let value = match v {
        "sm" | "xs" => "0 1px 2px 0 rgba(0,0,0,.05)",
        "" => "0 1px 3px 0 rgba(0,0,0,.1), 0 1px 2px -1px rgba(0,0,0,.1)",
        "md" => "0 4px 6px -1px rgba(0,0,0,.1), 0 2px 4px -2px rgba(0,0,0,.1)",
        "lg" => "0 10px 15px -3px rgba(0,0,0,.1), 0 4px 6px -4px rgba(0,0,0,.1)",
        "xl" => "0 20px 25px -5px rgba(0,0,0,.1), 0 8px 10px -6px rgba(0,0,0,.1)",
        "2xl" => "0 25px 50px -12px rgba(0,0,0,.25)",
        "inner" => "inset 0 2px 4px 0 rgba(0,0,0,.05)",
        "none" => "0 0 #0000",
        _ => "",
    };
    let value = if value.is_empty() { arbitrary(v)? } else { value.to_owned() };
    Some(vec![("--tw-shadow".into(), value), ("box-shadow".into(), "var(--tw-ring) var(--tw-shadow)".into())])
}

fn ring(v: &str) -> Option<Decls> {
    if let Some(c) = color(v) {
        return one("--tw-ring-color", c);
    }
    let width = if v.is_empty() { 3.0 } else { number(v)? };
    Some(vec![("--tw-ring".into(), format!("0 0 0 {width}px var(--tw-ring-color),")), ("box-shadow".into(), "var(--tw-ring) var(--tw-shadow)".into())])
}

fn background(prefix: &str, v: &str) -> Option<Decls> {
    let direction = |d: &str| {
        let words = [("t", "to top"), ("tr", "to top right"), ("r", "to right"), ("br", "to bottom right"), ("b", "to bottom"), ("bl", "to bottom left"), ("l", "to left"), ("tl", "to top left")];
        words.iter().find(|w| w.0 == d).map(|w| format!("linear-gradient({}, var(--tw-from) var(--tw-via), var(--tw-to))", w.1))
    };
    match prefix {
        "bg-gradient-to" | "bg-linear-to" => one("background-image", direction(v)?),
        "from" => one("--tw-from", color(v)?),
        "via" => one("--tw-via", format!(", {}", color(v)?)),
        "to" => one("--tw-to", color(v)?),
        "bg" => match v {
            "none" => one("background-image", "none"),
            "cover" | "contain" => one("background-size", v),
            "center" | "top" | "bottom" => one("background-position", v),
            "no-repeat" => one("background-repeat", v),
            "clip-text" => one("background-clip", "text"),
            _ => match color(v) {
                Some(c) => one("background-color", c),
                None => one("background-image", arbitrary(v)?),
            },
        },
        _ => None,
    }
}

fn blur(v: &str) -> Option<String> {
    let named = [("none", 0), ("sm", 4), ("", 8), ("md", 12), ("lg", 16), ("xl", 24), ("2xl", 40), ("3xl", 64)];
    let px = named.iter().find(|n| n.0 == v).map(|n| format!("{}px", n.1)).or_else(|| arbitrary(v))?;
    Some(format!("blur({px})"))
}

fn transform(prefix: &str, v: &str, negative: bool) -> Option<Decls> {
    let sign = if negative { "-" } else { "" };
    let value = match prefix {
        "rotate" => format!("rotate({sign}{})", arbitrary(v).or_else(|| number(v).map(|n| format!("{n}deg")))?),
        "scale" => format!("scale({})", arbitrary(v).or_else(|| number(v).map(|n| (n / 100.0).to_string()))?),
        "translate-x" => format!("translateX({sign}{})", length(v, 'w')?),
        "translate-y" => format!("translateY({sign}{})", length(v, 'h')?),
        _ => return None,
    };
    Some(vec![(format!("--tw-{prefix}"), value), ("transform".into(), "var(--tw-translate-x) var(--tw-translate-y) var(--tw-rotate) var(--tw-scale)".into())])
}

fn effect(prefix: &str, v: &str) -> Option<Decls> {
    match prefix {
        "opacity" => one("opacity", arbitrary(v).or_else(|| number(v).map(|n| (n / 100.0).to_string()))?),
        "blur" => one("filter", blur(v)?),
        "backdrop-blur" => one("backdrop-filter", blur(v)?),
        "mix-blend" => one("mix-blend-mode", v),
        "z" => one("z-index", arbitrary(v).or_else(|| number(v).map(|n| n.to_string()))?),
        "overflow" | "overflow-x" | "overflow-y" => one(prefix, v),
        "object" => match v {
            "cover" | "contain" | "fill" | "none" | "scale-down" => one("object-fit", v),
            _ => one("object-position", v.replace('-', " ")),
        },
        "aspect" => one("aspect-ratio", match v { "square" => "1 / 1".into(), "video" => "16 / 9".into(), "auto" => v.into(), _ => arbitrary(v).or_else(|| v.split_once('/').map(|_| v.into()))? }),
        "outline" => match v {
            "none" | "hidden" => one("outline-style", "none"),
            "" => one("outline-style", "solid"),
            "dashed" | "dotted" | "double" => one("outline-style", v),
            _ => match number(v) {
                Some(n) => Some(vec![("outline-width".into(), format!("{n}px")), ("outline-style".into(), "solid".into())]),
                None => one("outline-color", color(v)?),
            },
        },
        _ => None,
    }
}

fn container(width: f32) -> Decls {
    let mut out = all(&["width"], "100%");
    if let Some(b) = BREAKPOINTS.iter().rev().find(|b| width >= b.1) {
        out.push(("max-width".into(), format!("{}px", b.1)));
    }
    out
}

pub fn utility(name: &str, width: f32) -> Option<Decls> {
    if let Some(property) = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')) {
        let (k, _) = property.split_once(':')?;
        let value = arbitrary(name)?.get(k.len() + 1..)?.to_owned();
        return one(k, value);
    }
    let (negative, name) = name.strip_prefix('-').map_or((false, name), |n| (true, n));
    if name == "container" {
        return Some(container(width));
    }
    if let Some(found) = keyword(name).or_else(|| fixed(name)).or_else(|| alignment(name)) {
        return Some(found);
    }
    if let Some(rest) = name.strip_prefix("rounded") {
        return rounded(if rest.is_empty() { "" } else { rest.strip_prefix('-')? });
    }
    if let Some(rest) = name.strip_prefix("border") {
        return border(if rest.is_empty() { "" } else { rest.strip_prefix('-')? });
    }
    if let Some(rest) = name.strip_prefix("divide-") {
        let decls = border(rest)?;
        // `divide-x` and `divide-y` draw one side of each child, not two.
        return Some(decls.into_iter().filter(|d| !d.0.starts_with("border-left") && !d.0.starts_with("border-top")).map(|(k, v)| (format!("{CHILDREN}{k}"), v)).collect());
    }
    // The longest prefix that ends before a `-` and is known wins.
    let head = name.find(['[', '(']).unwrap_or(name.len());
    let cuts = name[..head].match_indices('-').map(|m| m.0);
    let bare = (head == name.len()).then_some(name.len());
    for at in bare.into_iter().chain(cuts.collect::<Vec<_>>().into_iter().rev()) {
        let (prefix, v) = (&name[..at], name.get(at + 1..).unwrap_or(""));
        let found = match prefix {
            "shadow" => shadow(v),
            "ring" => ring(v),
            _ => (!prefix.is_empty()).then(|| {
                spacing(prefix, v, negative)
                    .or_else(|| sizes(prefix, v))
                    .or_else(|| places(prefix, v, negative))
                    .or_else(|| grid(prefix, v))
                    .or_else(|| type_setting(prefix, v))
                    .or_else(|| background(prefix, v))
                    .or_else(|| transform(prefix, v, negative))
                    .or_else(|| effect(prefix, v))
            }).flatten(),
        };
        if found.is_some() {
            return found;
        }
    }
    None
}
