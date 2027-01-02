//! Points of a Sketch shape as a rectangle, an ellipse or path data.

use super::layers::number;
use serde_json::{Value, json};
use std::fmt::Write;

type Point = (f64, f64);

/// `"{0.5, 1}"` scaled to the box.
pub fn point(value: &Value, w: f64, h: f64) -> Point {
    let text = value.as_str().unwrap_or("").trim_matches(['{', '}']);
    let mut parts = text.split(',').map(|p| p.trim().parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(0.0).clamp(-1e4, 1e4));
    (parts.next().unwrap_or(0.0) * w, parts.next().unwrap_or(0.0) * h)
}

fn straight(p: &Value) -> bool {
    p["hasCurveFrom"] != true && p["hasCurveTo"] != true
}

pub fn shape(layer: &Value) -> Value {
    let (w, h) = (number(&layer["frame"]["width"]), number(&layer["frame"]["height"]));
    let points = layer["points"].as_array().map_or(&[][..], Vec::as_slice);
    let closed = layer["isClosed"] != false;
    let class = layer["_class"].as_str().unwrap_or("");
    let plain_rect = closed && points.len() == 4 && points.iter().all(straight) && {
        let at: Vec<_> = points.iter().map(|p| point(&p["point"], 1.0, 1.0)).collect();
        at == [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
    };
    if plain_rect {
        let radii: Vec<_> = points.iter().map(|p| number(&p["cornerRadius"]).max(0.0)).collect();
        let mut made = json!({"type": "RECTANGLE", "cornerRadius": radii});
        if layer["style"]["corners"]["style"] == 1 {
            made["cornerSmoothing"] = json!(0.6);
        }
        return made;
    }
    let oval = class == "oval" && points.len() == 4 && {
        let mut at: Vec<_> = points.iter().map(|p| point(&p["point"], 2.0, 2.0)).collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        at == [(0.0, 1.0), (1.0, 0.0), (1.0, 2.0), (2.0, 1.0)]
    };
    if oval || points.len() < 2 {
        return json!({"type": if class == "oval" { "ELLIPSE" } else { "RECTANGLE" }});
    }
    json!({"type": "VECTOR", "svgPath": data(points, closed, w, h)})
}

/// Where a rounded corner starts, the corner, and where it ends.
fn corner(points: &[Value], i: usize, closed: bool, w: f64, h: f64) -> (Point, Point, Point) {
    let n = points.len();
    let at = |i: usize| point(&points[i]["point"], w, h);
    let here = at(i);
    let radius = number(&points[i]["cornerRadius"]);
    let inner = closed || (i > 0 && i + 1 < n);
    if radius <= 0.0 || !inner || !straight(&points[i]) {
        return (here, here, here);
    }
    let toward = |other: Point| {
        let length = (other.0 - here.0).hypot(other.1 - here.1);
        let part = if length > 0.0 { (radius / length).min(0.5) } else { 0.0 };
        (here.0 + (other.0 - here.0) * part, here.1 + (other.1 - here.1) * part)
    };
    (toward(at((i + n - 1) % n)), here, toward(at((i + 1) % n)))
}

fn curve(out: &mut String, a: Point, b: Point, end: Point) {
    let _ = write!(out, "C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3}", a.0, a.1, b.0, b.1, end.0, end.1);
}

fn data(points: &[Value], closed: bool, w: f64, h: f64) -> String {
    let corners: Vec<_> = (0..points.len()).map(|i| corner(points, i, closed, w, h)).collect();
    let mut out = format!("M{:.3} {:.3}", corners[0].2.0, corners[0].2.1);
    let last = if closed { points.len() } else { points.len() - 1 };
    for i in 0..last {
        let j = (i + 1) % points.len();
        let (from, to) = (&points[i], &points[j]);
        let (start, end) = (corners[i].2, corners[j].0);
        if from["hasCurveFrom"] == true || to["hasCurveTo"] == true {
            let a = if from["hasCurveFrom"] == true { point(&from["curveFrom"], w, h) } else { start };
            let b = if to["hasCurveTo"] == true { point(&to["curveTo"], w, h) } else { end };
            curve(&mut out, a, b, end);
        } else {
            let _ = write!(out, "L{:.3} {:.3}", end.0, end.1);
        }
        let (into, at, leave) = corners[j];
        if into != leave {
            let toward = |p: Point| (p.0 + (at.0 - p.0) * 0.55, p.1 + (at.1 - p.1) * 0.55);
            curve(&mut out, toward(into), toward(leave), leave);
        }
    }
    if closed {
        out.push('Z');
    }
    out
}
