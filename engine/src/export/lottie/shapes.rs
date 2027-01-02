//! Shapes of a layer with their paints.

use super::*;
use crate::export::film::parts::{Ink, Pen};
use kurbo::{Cap, Join, Point};

/// Units on a side of the square a gradient is made in before it is stretched.
const SQUARE: f64 = 100.0;

impl Writer<'_> {
    /// All of these parts are shapes. The first one is in front here.
    pub(super) fn shapes(&self, parts: &[Part]) -> Value {
        parts.iter().rev().filter_map(|p| if let Part::Shape(s) = p { Some(self.shape(s)) } else { None }).collect()
    }

    fn shape(&self, shape: &Shape) -> Value {
        match &shape.ink {
            Ink::Gradient { radial: true, stops, place } if shape.pen.is_none() && !place.values.iter().all(|v| is_even(v)) => self.stretched(shape, stops, place),
            _ => self.painted(shape, &Place::still(Affine::IDENTITY)),
        }
    }

    fn painted(&self, shape: &Shape, place: &Place) -> Value {
        let line = |c: &Contour| json!({"ty": "sh", "ks": self.contour(&shape.outline, c)});
        let mut items: Vec<Value> = shape.outline.contours.iter().map(line).collect();
        if let Some(pen) = shape.pen.as_ref().filter(|p| !p.trim.is(&[0.0, 1.0])) {
            items.push(self.trim(pen));
        }
        items.push(self.paint(shape));
        let mut own = self.place(place, None);
        own["ty"] = json!("tr");
        items.push(own);
        json!({"ty": "gr", "nm": "Shape", "it": items})
    }

    /// A gradient that is no circle is made as one, and then stretched with its path.
    fn stretched(&self, shape: &Shape, stops: &Series, place: &Series) -> Value {
        let to_page = |v: &[f64]| Affine::new([v[0], v[1], v[2], v[3], v[4], v[5]]) * Affine::scale(1.0 / SQUARE);
        let count = place.times.len();
        if place.values.iter().any(|v| to_page(v).determinant().abs() < 1e-12) {
            return self.painted(&Shape { ink: Ink::Solid(stops.map(last)), ..shape.clone() }, &Place::still(Affine::IDENTITY));
        }
        let back = |(i, points): (usize, &Vec<f64>)| {
            let back = to_page(&place.values[i.min(count - 1)]).inverse();
            points.as_chunks::<2>().0.iter().flat_map(|p| { let p = back * Point::new(p[0], p[1]); [p.x, p.y] }).collect()
        };
        let points = &shape.outline.points;
        let points = Series { values: points.values.iter().enumerate().map(back).collect(), ..points.clone() };
        let ink = Ink::Gradient { radial: true, stops: stops.clone(), place: place.map(|_| Affine::scale(SQUARE).as_coeffs().to_vec()) };
        let places: Vec<_> = place.values.iter().map(|v| (to_page(v), Point::ZERO)).collect();
        let round = Shape { outline: Outline { contours: shape.outline.contours.clone(), points }, ink, pen: None, ..shape.clone() };
        self.painted(&round, &Place::new(&place.times, &places))
    }

    fn paint(&self, shape: &Shape) -> Value {
        let mut out = match &shape.ink {
            Ink::Solid(color) => json!({
                "ty": if shape.pen.is_some() { "st" } else { "fl" },
                "c": self.prop(color, slack::SHARE, |c| list(&[c[0], c[1], c[2], 1.0])),
                "o": self.one(&color.map(|c| vec![c[3] * 100.0]), slack::PERCENT),
            }),
            Ink::Gradient { radial, stops, place } => {
                let line = |end: bool| self.prop(&place.map(|v| ends(v, *radial)[usize::from(end)].to_vec()), slack::LENGTH, list);
                let count = stops.first().len() / 5;
                let has_alpha = stops.values.iter().any(|v| v.as_chunks::<5>().0.iter().any(|s| s[4] < 1.0));
                let flat = |v: &[f64]| {
                    let colors = v.as_chunks::<5>().0.iter().flat_map(|s| s[..4].to_vec());
                    let alphas = v.as_chunks::<5>().0.iter().filter(|_| has_alpha).flat_map(|s| [s[0], s[4]]);
                    colors.chain(alphas).collect::<Vec<f64>>()
                };
                json!({
                    "ty": if shape.pen.is_some() { "gs" } else { "gf" }, "o": {"a": 0, "k": 100}, "t": if *radial { 2 } else { 1 },
                    "s": line(false), "e": line(true),
                    "g": {"p": count, "k": self.many(&stops.map(flat), slack::SHARE)},
                })
            }
        };
        let Some(pen) = &shape.pen else {
            out["r"] = json!(if shape.even_odd { 2 } else { 1 });
            return out;
        };
        out["w"] = self.one(&pen.width, slack::LENGTH);
        out["lc"] = json!(match pen.line.start_cap { Cap::Butt => 1, Cap::Round => 2, Cap::Square => 3 });
        out["lj"] = json!(match pen.line.join { Join::Miter => 1, Join::Round => 2, Join::Bevel => 3 });
        out["ml"] = num(pen.line.miter_limit);
        out
    }

    fn trim(&self, pen: &Pen) -> Value {
        // Within the line both ends are told. Around its end, where it begins is an angle.
        let is_within = pen.trim.values.iter().all(|v| v[0] >= 0.0 && v[0] + v[1] <= 1.0 + 1e-6);
        let of = |f: &dyn Fn(&[f64]) -> f64| self.one(&pen.trim.map(|v| vec![f(v)]), slack::PERCENT);
        let (start, end, offset) = if is_within {
            (of(&|v| v[0] * 100.0), of(&|v| (v[0] + v[1]) * 100.0), of(&|_| 0.0))
        } else {
            (of(&|_| 0.0), of(&|v| v[1].min(1.0) * 100.0), of(&|v| v[0] * 360.0))
        };
        json!({"ty": "tm", "s": start, "e": end, "o": offset, "m": 1})
    }
}

/// The color a gradient ends with.
fn last(stops: &[f64]) -> Vec<f64> {
    stops.as_chunks::<5>().0.iter().next_back().map_or_else(|| vec![0.0; 4], |s| s[1..].to_vec())
}

/// Whether a matrix keeps circles circles.
fn is_even(v: &[f64]) -> bool {
    let (x, y) = (Vec2::new(v[0], v[1]), Vec2::new(v[2], v[3]));
    (x.hypot() - y.hypot()).abs() <= 1e-4 * x.hypot().max(1e-9) && x.dot(y).abs() <= 1e-4 * x.hypot() * y.hypot()
}

/// Where a gradient in the unit square begins and ends once it is placed. Its stripes stay
/// across the line between the two, whatever the matrix does to them.
fn ends(v: &[f64], radial: bool) -> [[f64; 2]; 2] {
    let place = Affine::new([v[0], v[1], v[2], v[3], v[4], v[5]]);
    let from = place * Point::new(if radial { 0.5 } else { 0.0 }, 0.5);
    let to = place * Point::new(1.0, 0.5);
    let stripe = Vec2::new(v[2], v[3]);
    if radial || stripe.hypot() < 1e-9 {
        return [[from.x, from.y], [to.x, to.y]];
    }
    let along = to - from;
    let stripe = stripe / stripe.hypot();
    let across = along - stripe * along.dot(stripe);
    [[from.x, from.y], [from.x + across.x, from.y + across.y]]
}
