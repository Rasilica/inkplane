//! How one vertex or edge looks.

use super::super::{diagram::*, drawing::Drawing, labels};
use super::cells::{Cell, Page};
use serde_json::{Value, json};

fn color(cell: &Cell, key: &str, or: &str) -> String {
    let given = cell.get(key);
    let hex = given.len() == 7 && given.starts_with('#') && given[1..].bytes().all(|b| b.is_ascii_hexdigit());
    match given {
        "none" => "none".into(),
        _ if hex => given.into(),
        _ => or.into(),
    }
}

fn kind(cell: &Cell) -> &str {
    let shape = cell.get("shape");
    if shape.is_empty() { cell.get("kind") } else { shape }
}

/// Paint settings every outline of the cell shares.
fn dress(layer: &mut Value, cell: &Cell) {
    let has_stroke = layer["strokes"] != json!([]);
    if has_stroke {
        layer["strokeWeight"] = json!(cell.number("strokeWidth", 1.0).max(0.0));
    }
    if cell.get("dashed") == "1" {
        let given: Vec<f64> = cell.get("dashPattern").split_whitespace().filter_map(|v| v.parse().ok()).filter(|v: &f64| *v >= 0.0).collect();
        layer["dashPattern"] = json!(if given.is_empty() { vec![3.0, 3.0] } else { given });
    }
    let fill = color(cell, "fillColor", "#FFFFFF");
    let gradient = color(cell, "gradientColor", "none");
    if gradient != "none" && fill != "none" && layer["fills"] != json!([]) {
        let angle = match cell.get("gradientDirection") {
            "north" => 270,
            "east" => 0,
            "west" => 180,
            _ => 90,
        };
        layer["fills"] = json!([{"type": "GRADIENT_LINEAR", "angle": angle, "stops": [{"position": 0, "color": fill}, {"position": 1, "color": gradient}]}]);
    }
    if cell.get("shadow") == "1" {
        layer["effects"] = json!([{"type": "DROP_SHADOW", "color": "#00000040", "offset": {"x": 2, "y": 3}, "radius": 2}]);
    }
}

fn outline(cell: &Cell, w: f64, h: f64) -> Option<Vec<Point>> {
    let part = |or: f64| (cell.number("size", or) * if cell.number("size", or) <= 1.0 { w } else { 1.0 }).clamp(0.0, w / 2.0);
    Some(match kind(cell) {
        "rhombus" => vec![(w / 2.0, 0.0), (w, h / 2.0), (w / 2.0, h), (0.0, h / 2.0)],
        "triangle" => match cell.get("direction") {
            "north" => vec![(w / 2.0, 0.0), (w, h), (0.0, h)],
            "south" => vec![(0.0, 0.0), (w, 0.0), (w / 2.0, h)],
            "west" => vec![(w, 0.0), (w, h), (0.0, h / 2.0)],
            _ => vec![(0.0, 0.0), (w, h / 2.0), (0.0, h)],
        },
        "hexagon" => {
            let s = part(0.25);
            vec![(s, 0.0), (w - s, 0.0), (w, h / 2.0), (w - s, h), (s, h), (0.0, h / 2.0)]
        }
        "parallelogram" => {
            let s = part(0.2);
            vec![(s, 0.0), (w, 0.0), (w - s, h), (0.0, h)]
        }
        "step" => {
            let s = part(0.2);
            vec![(0.0, 0.0), (w - s, 0.0), (w, h / 2.0), (w - s, h), (0.0, h), (s, h / 2.0)]
        }
        "note" => {
            let s = cell.number("size", 30.0).clamp(0.0, w.min(h));
            vec![(0.0, 0.0), (w - s, 0.0), (w, s), (w, h), (0.0, h)]
        }
        _ => return None,
    })
}

fn curved_outline(kind: &str, w: f64, h: f64) -> Option<String> {
    let (a, b, c, d) = (w * 0.25, h * 0.25, w * 0.75, h * 0.75);
    Some(match kind {
        "cylinder" | "cylinder3" => {
            let r = (h * 0.15).min(20.0);
            format!("M0 {r}C0 {t} {w} {t} {w} {r}L{w} {l}C{w} {h2} 0 {h2} 0 {l}ZM0 {r}C0 {u} {w} {u} {w} {r}", t = -r / 3.0, l = h - r, h2 = h + r / 3.0, u = r * 2.3)
        }
        "document" => format!("M0 0L{w} 0L{w} {d}C{c} {b2} {a} {h} 0 {d}Z", b2 = h * 0.55),
        "cloud" => format!(
            "M{a} {b}C{x1} {b} 0 {d} {a} {d}C{a} {h} {c} {h} {c} {d}C{w} {d} {w} {b} {c} {b}C{c} 0 {a} 0 {a} {b}Z",
            x1 = w * 0.02
        ),
        "actor" | "umlActor" => {
            let (m, r) = (w / 2.0, (w / 4.0).min(h / 8.0));
            format!(
                "M{l} {r}C{l} {t} {e} {t} {e} {r}C{e} {u} {l} {u} {l} {r}ZM{m} {n}L{m} {d2}M0 {arm}L{w} {arm}M0 {h}L{m} {d2}L{w} {h}",
                l = m - r, e = m + r, t = -r / 3.0, u = r * 2.33, n = r * 2.0, d2 = h * 0.65, arm = h * 0.4
            )
        }
        _ => return None,
    })
}

fn body(cell: &Cell, [x, y, w, h]: [f64; 4], out: &mut Drawing) -> Vec<Value> {
    let fill = color(cell, "fillColor", "#FFFFFF");
    let stroke = color(cell, "strokeColor", "#000000");
    let shape = kind(cell);
    let rect = |x, y, w, h| boxed("RECTANGLE", x, y, w, h, &fill, &stroke);
    let rounded = || {
        let mut layer = rect(x, y, w, h);
        if cell.get("rounded") == "1" || shape == "rounded" {
            layer["cornerRadius"] = json!(w.min(h) * cell.number("arcSize", 15.0).clamp(0.0, 50.0) / 100.0);
        }
        layer
    };
    let layers = match shape {
        "text" | "group" | "edgeLabel" => vec![],
        "ellipse" => vec![boxed("ELLIPSE", x, y, w, h, &fill, &stroke)],
        "line" => vec![line(&[(x, y + h / 2.0), (x + w, y + h / 2.0)], PLAIN, false, "Line")],
        "image" => picture(cell, [x, y, w, h], out).unwrap_or_else(|| vec![rounded()]),
        "swimlane" => {
            let title = cell.number("startSize", 23.0).clamp(0.0, h);
            let side = cell.get("horizontal") == "0";
            let (tw, th) = if side { (title.min(w), h) } else { (w, title) };
            vec![boxed("RECTANGLE", x, y, w, h, "none", &stroke), rect(x, y, tw, th)]
        }
        "process" => {
            let s = w * cell.number("size", 0.1).clamp(0.0, 0.5);
            let bar = |at: f64| line(&[(at, y), (at, y + h)], PLAIN, false, "Bar");
            vec![rounded(), bar(x + s), bar(x + w - s)]
        }
        _ => {
            if let Some(points) = outline(cell, w, h) {
                vec![polygon(&points, x, y, &fill, &stroke)]
            } else if let Some(data) = curved_outline(shape, w, h) {
                let mut layer = path(data, x, y, &fill, &stroke);
                // Curves end a little inside the box they are drawn for.
                (layer["width"], layer["height"]) = (json!(w.max(1.0)), json!(h.max(1.0)));
                vec![layer]
            } else {
                if !matches!(shape, "" | "rectangle" | "rect" | "rounded") {
                    out.skip(&format!("shape “{shape}”"));
                }
                vec![rounded()]
            }
        }
    };
    layers.into_iter().map(|mut l| {
        dress(&mut l, cell);
        l
    }).collect()
}

fn picture(cell: &Cell, [x, y, w, h]: [f64; 4], out: &mut Drawing) -> Option<Vec<Value>> {
    use base64::{Engine as _, prelude::BASE64_STANDARD};
    let url = cell.get("image");
    // Styles are split at “;”, so draw.io leaves “;base64” out.
    let data = url.strip_prefix("data:image/").and_then(|u| u.split_once(','));
    let bytes = data.and_then(|(_, d)| BASE64_STANDARD.decode(d).ok());
    let Some(bytes) = bytes else {
        out.skip("image that is not inside the file");
        return None;
    };
    let name = format!("image {}", out.pictures.len() + 1);
    out.pictures.push((name.clone(), bytes));
    let mut layer = boxed("RECTANGLE", x, y, w, h, "none", "none");
    layer["fills"] = json!([{"type": "IMAGE", "image": name, "scaleMode": "FIT"}]);
    Some(vec![layer])
}

fn words(cell: &Cell, [x, y, w, h]: [f64; 4]) -> Option<Value> {
    let label = labels::read(&cell.value);
    if label.text.is_empty() {
        return None;
    }
    let size = cell.number("fontSize", 12.0).clamp(1.0, 500.0);
    let pad = cell.number("spacing", 2.0).clamp(0.0, 200.0);
    let (w, h) = if kind(cell) == "swimlane" { (w, cell.number("startSize", 23.0)) } else { (w, h) };
    let high = height_of(&label.text, size);
    let middle = match cell.get("verticalAlign") {
        "top" => y + pad + high / 2.0,
        "bottom" => y + h - pad - high / 2.0,
        _ => y + h / 2.0,
    };
    let wide = (w - 2.0 * pad).max(width_of(&label.text, size) + 4.0);
    let mut layer = text(&label.text, (x + w / 2.0, middle), wide, size);
    if let "left" | "right" = cell.get("align") {
        layer["textAlignHorizontal"] = json!(cell.get("align").to_uppercase());
    }
    layer["fills"] = json!(color(cell, "fontColor", "#000000"));
    let flags = cell.number("fontStyle", if kind(cell) == "swimlane" { 1.0 } else { 0.0 }) as i64;
    if flags & 1 != 0 {
        layer["fontWeight"] = json!(700);
    }
    if flags & 2 != 0 {
        layer["italic"] = json!(true);
    }
    if flags & 4 != 0 {
        layer["textDecoration"] = json!("UNDERLINE");
    }
    if !label.ranges.is_empty() {
        layer["styledRanges"] = json!(label.ranges);
    }
    Some(layer)
}

pub fn vertex(cell: &Cell, area: [f64; 4], out: &mut Drawing) -> Vec<Value> {
    let mut layers = body(cell, area, out);
    layers.extend(words(cell, area));
    let angle = cell.number("rotation", 0.0);
    let flips = [cell.get("flipH") == "1", cell.get("flipV") == "1"];
    let middle = (area[0] + area[2] / 2.0, area[1] + area[3] / 2.0);
    for layer in &mut layers {
        let is_outline = layer["type"] == "VECTOR";
        if is_outline && (flips[0] || flips[1]) {
            out.skip("flipped shape");
        }
        if angle != 0.0 && layer["x"].is_number() {
            turn(layer, middle, angle);
        }
    }
    layers
}

/// Turn a layer about the middle of its cell; `x` and `y` name its turned corner.
fn turn(layer: &mut Value, middle: Point, angle: f64) {
    let at = |key: &str| layer[key].as_f64().unwrap_or(0.0);
    let (x, y) = (at("x") - middle.0, at("y") - middle.1);
    let (sin, cos) = angle.to_radians().sin_cos();
    layer["x"] = json!(middle.0 + x * cos - y * sin);
    layer["y"] = json!(middle.1 + x * sin + y * cos);
    layer["rotation"] = json!(angle);
}

/// Where the line toward `toward` leaves the outline of a box.
fn leave([x, y, w, h]: [f64; 4], shape: &str, toward: Point) -> Point {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (dx, dy) = (toward.0 - cx, toward.1 - cy);
    let (u, v) = (dx.abs() / (w / 2.0).max(0.5), dy.abs() / (h / 2.0).max(0.5));
    let reach = match shape {
        "ellipse" | "cloud" => u.hypot(v),
        "rhombus" => u + v,
        _ => u.max(v),
    };
    if reach <= 0.0 { (cx, cy) } else { (cx + dx / reach, cy + dy / reach) }
}

/// The fixed point an edge names on a box, as parts of its size.
fn fixed(edge: &Cell, end: &str, [x, y, w, h]: [f64; 4]) -> Option<Point> {
    let (px, py) = (format!("{end}X"), format!("{end}Y"));
    if edge.get(&px).is_empty() || edge.get(&py).is_empty() {
        return None;
    }
    Some((x + w * edge.number(&px, 0.5), y + h * edge.number(&py, 0.5)))
}

/// Add the corners that make every part level or upright.
fn square(points: &[Point], upright_first: bool) -> Vec<Point> {
    let mut out = vec![points[0]];
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if (a.0 - b.0).abs() > 0.5 && (a.1 - b.1).abs() > 0.5 {
            if upright_first {
                out.extend([(a.0, (a.1 + b.1) / 2.0), (b.0, (a.1 + b.1) / 2.0)]);
            } else {
                out.extend([((a.0 + b.0) / 2.0, a.1), ((a.0 + b.0) / 2.0, b.1)]);
            }
        }
        out.push(b);
    }
    out
}

fn route(page: &Page, edge: &Cell) -> Vec<Point> {
    let shift = page.origin(&edge.parent);
    let moved = |p: Point| (p.0 + shift.0, p.1 + shift.1);
    let way: Vec<Point> = edge.way.iter().copied().map(moved).collect();
    let ends = [(&edge.source, "exit", edge.from), (&edge.target, "entry", edge.to)].map(|(id, key, loose)| {
        let area = page.area(id);
        let shape = page.cells.get(id).map_or("", kind);
        let pinned = area.and_then(|a| fixed(edge, key, a));
        let guess = pinned.or_else(|| area.map(|a| (a[0] + a[2] / 2.0, a[1] + a[3] / 2.0))).or(loose.map(moved)).unwrap_or(shift);
        (area.filter(|_| pinned.is_none()), shape, guess)
    });
    let next = [way.first().copied().unwrap_or(ends[1].2), way.last().copied().unwrap_or(ends[0].2)];
    let [a, b] = [0, 1].map(|i| ends[i].0.map_or(ends[i].2, |area| leave(area, ends[i].1, next[i])));
    let style = edge.get("edgeStyle");
    let is_square = style.starts_with("orthogonal") || style.starts_with("elbow") || style == "segmentEdgeStyle";
    if let (true, true, Some(from), Some(to)) = (is_square, way.is_empty(), ends[0].0, ends[1].0) {
        let (points, upright) = facing(from, to);
        return square(&points, upright);
    }
    let mut points = vec![a];
    points.extend(way);
    points.push(b);
    if is_square {
        let upright = edge.get("elbow") == "vertical" || (b.1 - a.1).abs() > (b.0 - a.0).abs();
        return square(&points, upright);
    }
    points
}

fn sign(kind: &str, out: &mut Drawing) -> &'static str {
    match kind {
        "none" => "NONE",
        "classic" | "classicThin" | "block" | "blockThin" => FILLED,
        "open" | "openThin" | "openAsync" => OPEN,
        "diamond" | "diamondThin" => "DIAMOND_FILLED",
        "oval" | "circle" => "CIRCLE_FILLED",
        _ => {
            out.skip("arrow head drawn as a plain arrow");
            OPEN
        }
    }
}

/// The middles of the two sides that face each other, and whether the way between them starts upright.
fn facing(a: [f64; 4], b: [f64; 4]) -> ([Point; 2], bool) {
    let gap = |i: usize| (b[i] - a[i] - a[i + 2]).max(a[i] - b[i] - b[i + 2]);
    let upright = gap(1) > gap(0);
    let axis = usize::from(upright);
    let is_after = b[axis] + b[axis + 2] / 2.0 > a[axis] + a[axis + 2] / 2.0;
    let side = |r: [f64; 4], far: bool| {
        let mut at = [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
        at[axis] = if far { r[axis] + r[axis + 2] } else { r[axis] };
        (at[0], at[1])
    };
    ([side(a, is_after), side(b, !is_after)], upright)
}

/// The point a share of the way along a polyline.
fn along(points: &[Point], share: f64) -> Point {
    let length = |w: &[Point]| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
    let mut left = points.windows(2).map(length).sum::<f64>() * share.clamp(0.0, 1.0);
    for pair in points.windows(2) {
        let part = length(pair);
        if left <= part && part > 0.0 {
            let t = left / part;
            return (pair[0].0 + (pair[1].0 - pair[0].0) * t, pair[0].1 + (pair[1].1 - pair[0].1) * t);
        }
        left -= part;
    }
    points.last().copied().unwrap_or_default()
}

pub fn edge(page: &Page, id: &str, cell: &Cell, out: &mut Drawing) -> Vec<Value> {
    let points = route(page, cell);
    let heads = [("startArrow", "none"), ("endArrow", "classic")].map(|(key, or)| {
        let given = cell.get(key);
        sign(if given.is_empty() { or } else { given }, out)
    });
    let smooth = cell.get("curved") == "1";
    let mut layer = line(&points, heads, smooth, "Edge");
    layer["strokes"] = json!(color(cell, "strokeColor", "#000000"));
    dress(&mut layer, cell);
    if cell.get("rounded") == "1" && !smooth {
        layer["cornerRadius"] = json!(8);
    }
    let mut layers = vec![layer];
    let labels = page.children.get(id).into_iter().flatten().filter_map(|c| page.cells.get(c)).filter(|c| c.vertex);
    for label in std::iter::once(cell).chain(labels.take(16)) {
        // x runs from -1 at the source to 1 at the target; y is the distance to the side.
        let x = if label.relative || label.edge { label.area[0] } else { 0.0 };
        let at = along(&points, (x + 1.0) / 2.0);
        let off = label.offset.unwrap_or_default();
        let size = label.number("fontSize", 11.0).clamp(1.0, 500.0);
        let wide = width_of(&labels::read(&label.value).text, size) + 8.0;
        let area = [at.0 + off.0 - wide / 2.0, at.1 + off.1 + label.area[1] - size, wide, size * 2.0];
        let Some(words) = words(label, area) else { continue };
        let paper = color(label, "labelBackgroundColor", "#FFFFFF");
        if paper != "none" {
            let high = height_of(&labels::read(&label.value).text, size);
            layers.push(boxed("RECTANGLE", area[0], area[1] + size - high / 2.0, wide, high, &paper, "none"));
        }
        layers.push(words);
    }
    layers
}
