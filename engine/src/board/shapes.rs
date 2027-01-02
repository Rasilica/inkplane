//! Outlines of the shapes that hold a text, and the room each leaves for it.

/// Names as FigJam files have them.
pub const NAMES: &[&str] = &[
    "SQUARE", "ROUNDED_RECTANGLE", "ELLIPSE", "DIAMOND", "TRIANGLE_UP", "TRIANGLE_DOWN", "PARALLELOGRAM_RIGHT", "PARALLELOGRAM_LEFT", "TRAPEZOID", "PENTAGON",
    "HEXAGON", "OCTAGON", "STAR", "PLUS", "ARROW_LEFT", "ARROW_RIGHT", "CHEVRON", "SPEECH_BUBBLE", "SHIELD", "ENG_DATABASE", "ENG_QUEUE", "ENG_FILE", "ENG_FOLDER",
    "PREDEFINED_PROCESS", "INTERNAL_STORAGE", "MANUAL_INPUT", "DOCUMENT_SINGLE", "DOCUMENT_MULTIPLE", "SUMMING_JUNCTION", "OR",
];

/// Shapes a frame can have by itself.
pub fn is_box(name: &str) -> bool {
    matches!(name, "SQUARE" | "ROUNDED_RECTANGLE")
}

fn polygon(points: &[(f64, f64)], [w, h]: [f64; 2]) -> String {
    let steps: Vec<String> = points.iter().enumerate().map(|(i, (x, y))| format!("{}{} {}", if i == 0 { 'M' } else { 'L' }, x * w, y * h)).collect();
    steps.join(" ") + "Z"
}

/// Points around a center, the first on top.
fn round(count: usize, inner: Option<f64>) -> Vec<(f64, f64)> {
    let all = if inner.is_some() { count * 2 } else { count };
    let points: Vec<(f64, f64)> = (0..all)
        .map(|i| {
            let (turn, r) = (i as f64 / all as f64 * std::f64::consts::TAU, inner.filter(|_| i % 2 == 1).unwrap_or(1.0));
            (turn.sin() * r, -turn.cos() * r)
        })
        .collect();
    // They fill the whole box.
    let span = |of: fn(&(f64, f64)) -> f64| (points.iter().map(of).fold(f64::MAX, f64::min), points.iter().map(of).fold(f64::MIN, f64::max));
    let (x, y) = (span(|p| p.0), span(|p| p.1));
    points.iter().map(|p| ((p.0 - x.0) / (x.1 - x.0), (p.1 - y.0) / (y.1 - y.0))).collect()
}

/// SVG path data of a shape. Lines inside it come as further paths without an area.
pub fn path(name: &str, size: [f64; 2]) -> Option<String> {
    let [w, h] = size;
    let slant = (h * 0.35).min(w * 0.25);
    let fold = (w.min(h) * 0.25).min(28.0);
    let cap = (h * 0.12).clamp(4.0, 20.0);
    let side = (w * 0.12).clamp(4.0, 20.0);
    let oval = |x: f64, y: f64, rx: f64, ry: f64| format!("M{} {y}A{rx} {ry} 0 1 1 {} {y}A{rx} {ry} 0 1 1 {} {y}Z", x - rx, x + rx, x - rx);
    Some(match name {
        "ELLIPSE" => oval(w / 2.0, h / 2.0, w / 2.0, h / 2.0),
        "SUMMING_JUNCTION" => {
            let (dx, dy) = (w / 2.0 * std::f64::consts::FRAC_1_SQRT_2, h / 2.0 * std::f64::consts::FRAC_1_SQRT_2);
            let [x0, x1, y0, y1] = [w / 2.0 - dx, w / 2.0 + dx, h / 2.0 - dy, h / 2.0 + dy];
            format!("{}M{x0} {y0}L{x1} {y1}M{x1} {y0}L{x0} {y1}", oval(w / 2.0, h / 2.0, w / 2.0, h / 2.0))
        }
        "OR" => format!("{}M{} 0V{h}M0 {}H{w}", oval(w / 2.0, h / 2.0, w / 2.0, h / 2.0), w / 2.0, h / 2.0),
        "DIAMOND" => polygon(&[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)], size),
        "TRIANGLE_UP" => polygon(&[(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)], size),
        "TRIANGLE_DOWN" => polygon(&[(0.0, 0.0), (1.0, 0.0), (0.5, 1.0)], size),
        "PARALLELOGRAM_RIGHT" => format!("M{slant} 0H{w}L{} {h}H0Z", w - slant),
        "PARALLELOGRAM_LEFT" => format!("M0 0H{}L{w} {h}H{slant}Z", w - slant),
        "TRAPEZOID" => format!("M{slant} 0H{}L{w} {h}H0Z", w - slant),
        "PENTAGON" => polygon(&round(5, None), size),
        "OCTAGON" => {
            let cut = w.min(h) * 0.29;
            format!("M{cut} 0H{}L{w} {cut}V{}L{} {h}H{cut}L0 {}V{cut}Z", w - cut, h - cut, w - cut, h - cut)
        }
        "STAR" => polygon(&round(5, Some(0.45)), size),
        "HEXAGON" => format!("M{slant} 0H{}L{w} {}L{} {h}H{slant}L0 {}Z", w - slant, h / 2.0, w - slant, h / 2.0),
        "PLUS" => {
            let (x, y) = (w / 3.0, h / 3.0);
            format!("M{x} 0H{}V{y}H{w}V{}H{}V{h}H{x}V{}H0V{y}H{x}Z", w - x, h - y, w - x, h - y)
        }
        "ARROW_RIGHT" => format!("M0 {}H{}V0L{w} {}L{} {h}V{}H0Z", h / 4.0, w - slant * 1.3, h / 2.0, w - slant * 1.3, h * 0.75),
        "ARROW_LEFT" => format!("M{w} {}H{}V0L0 {}L{} {h}V{}H{w}Z", h / 4.0, slant * 1.3, h / 2.0, slant * 1.3, h * 0.75),
        "CHEVRON" => format!("M0 0H{}L{w} {}L{} {h}H0L{slant} {}Z", w - slant, h / 2.0, w - slant, h / 2.0),
        "SPEECH_BUBBLE" => {
            let low = h - cap * 1.4;
            let r = (low / 4.0).min(w / 4.0).min(16.0);
            let tail = (w * 0.2).max(r);
            format!("M{r} 0H{}Q{w} 0 {w} {r}V{}Q{w} {low} {} {low}H{}L{tail} {h}V{low}H{r}Q0 {low} 0 {}V{r}Q0 0 {r} 0Z", w - r, low - r, w - r, tail + cap * 1.4, low - r)
        }
        "SHIELD" => format!("M{} 0L{w} {}V{}C{w} {} {} {} {} {h}C{} {} 0 {} 0 {}V{}Z", w / 2.0, h * 0.14, h * 0.5, h * 0.78, w * 0.72, h * 0.92, w / 2.0, w * 0.28, h * 0.92, h * 0.78, h * 0.5, h * 0.14),
        "ENG_DATABASE" => format!("M0 {cap}A{} {cap} 0 0 1 {w} {cap}V{}A{} {cap} 0 0 1 0 {}ZM0 {cap}A{} {cap} 0 0 0 {w} {cap}", w / 2.0, h - cap, w / 2.0, h - cap, w / 2.0),
        "ENG_QUEUE" => format!("M{} 0A{side} {} 0 0 1 {} {h}H{side}A{side} {} 0 0 1 {side} 0ZM{} 0A{side} {} 0 0 0 {} {h}", w - side, h / 2.0, w - side, h / 2.0, w - side, h / 2.0, w - side),
        "ENG_FILE" => format!("M0 0H{}L{w} {fold}V{h}H0ZM{} 0V{fold}H{w}", w - fold, w - fold),
        "ENG_FOLDER" => format!("M0 0H{}L{} {cap}H{w}V{h}H0Z", w * 0.36, w * 0.36 + cap),
        "PREDEFINED_PROCESS" => format!("M0 0H{w}V{h}H0ZM{side} 0V{h}M{} 0V{h}", w - side),
        "INTERNAL_STORAGE" => format!("M0 0H{w}V{h}H0ZM{side} 0V{h}M0 {side}H{w}"),
        "MANUAL_INPUT" => format!("M0 {}L{w} 0V{h}H0Z", h * 0.25),
        "DOCUMENT_SINGLE" => wave(0.0, 0.0, w, h, cap),
        "DOCUMENT_MULTIPLE" => {
            let by = 8.0f64.min(w / 8.0).min(h / 8.0);
            let (wide, tall) = (w - by * 2.0, h - by * 2.0);
            // Of the sheets behind only what the one before them leaves is there.
            let behind = [2.0, 1.0].map(|n| {
                let (x, y) = (by * n, by * (2.0 - n));
                format!("M{x} {}V{y}H{}V{}H{}V{}Z", y + by, x + wide, y + tall - cap / 2.0, x + wide - by, y + by)
            });
            behind.join("") + &wave(0.0, by * 2.0, wide, tall, cap)
        }
        _ => return None,
    })
}

/// A sheet whose lower edge is torn.
fn wave(x: f64, y: f64, w: f64, h: f64, cap: f64) -> String {
    // The curve reaches half as far as its handles.
    let low = y + h - cap / 2.0;
    format!("M{x} {y}H{}V{low}Q{} {} {} {low}T{x} {low}Z", x + w, x + w * 0.75, low - cap, x + w / 2.0)
}

/// Shares of the width and height that the text leaves free on every side: top, right, bottom,
/// left.
pub fn insets(name: &str) -> [f64; 4] {
    match name {
        "ELLIPSE" | "SUMMING_JUNCTION" | "OR" | "OCTAGON" => [0.15; 4],
        "DIAMOND" => [0.25; 4],
        "TRIANGLE_UP" => [0.45, 0.25, 0.05, 0.25],
        "TRIANGLE_DOWN" => [0.05, 0.25, 0.45, 0.25],
        "PENTAGON" => [0.3, 0.18, 0.05, 0.18],
        "STAR" => [0.36, 0.3, 0.25, 0.3],
        "PLUS" => [0.34, 0.05, 0.34, 0.05],
        "PARALLELOGRAM_LEFT" | "PARALLELOGRAM_RIGHT" | "TRAPEZOID" | "HEXAGON" | "CHEVRON" => [0.05, 0.2, 0.05, 0.2],
        "ARROW_LEFT" => [0.25, 0.04, 0.25, 0.2],
        "ARROW_RIGHT" => [0.25, 0.2, 0.25, 0.04],
        "SPEECH_BUBBLE" | "DOCUMENT_SINGLE" => [0.04, 0.05, 0.18, 0.05],
        "DOCUMENT_MULTIPLE" => [0.18, 0.14, 0.18, 0.05],
        "ENG_DATABASE" => [0.26, 0.05, 0.12, 0.05],
        "ENG_QUEUE" => [0.05, 0.26, 0.05, 0.12],
        "ENG_FOLDER" | "MANUAL_INPUT" | "SHIELD" => [0.2, 0.08, 0.08, 0.08],
        "PREDEFINED_PROCESS" => [0.05, 0.16, 0.05, 0.16],
        "INTERNAL_STORAGE" => [0.2, 0.05, 0.05, 0.16],
        _ => [0.0; 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::{BezPath, Shape as _};

    #[test]
    fn every_shape_fills_its_box() {
        for name in NAMES.iter().filter(|n| !is_box(n)) {
            for size in [[200.0, 120.0], [60.0, 300.0], [12.0, 12.0]] {
                let path = BezPath::from_svg(&path(name, size).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
                let b = path.bounding_box();
                assert!(b.x0.abs() < 0.5 && b.y0.abs() < 0.5 && (b.x1 - size[0]).abs() < 0.5 && (b.y1 - size[1]).abs() < 0.5, "{name} {size:?} covers {b:?}");
                let net = crate::geometry::network::from_path(&path, false);
                let areas = crate::geometry::network::areas(&net, (size[0], size[1]).into(), 0.0);
                assert!(areas.iter().any(|a| a.path.contains((size[0] / 2.0, size[1] / 2.0).into())), "{name} has its middle inside");
            }
        }
    }
}
