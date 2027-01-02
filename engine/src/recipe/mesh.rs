//! A grid of colored points whose cells are curved patches.

use super::{color, to_bytes};
use crate::{api::value::show_color, node::Rgba};
use kurbo::{CubicBez, ParamCurve as _, Point, Vec2};
use serde_json::{Value, json};

/// Points along each side of the grid.
const MOST: usize = 16;
/// Triangles along each side of a cell. Fewer would show in the blend of the colors.
const STEPS: usize = 24;

/// Which way a handle leaves its point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

const SIDES: [(Side, &str); 4] = [(Side::Left, "left"), (Side::Right, "right"), (Side::Up, "up"), (Side::Down, "down")];

#[derive(Debug, Clone, PartialEq)]
pub struct Knot {
    /// In the unit square of the layer.
    pub at: Point,
    pub color: Rgba,
    /// Offsets of the handles, in the order of [`SIDES`]. One that is not set makes a smooth curve.
    pub handles: [Option<Vec2>; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub columns: usize,
    pub rows: usize,
    /// Row by row from the top left.
    pub knots: Vec<Knot>,
}

fn pair(value: &Value, what: &str) -> Result<Vec2, String> {
    let part = |i: usize| value.get(i).and_then(Value::as_f64).filter(|v| v.abs() <= 100.0);
    part(0).zip(part(1)).map(|(x, y)| Vec2::new(x, y)).ok_or_else(|| format!("{what} is a list of two numbers from -100 to 100"))
}

impl Mesh {
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let count = |key: &str| {
            let given = value.get(key).and_then(Value::as_u64).map(|v| v as usize);
            given.filter(|v| (2..=MOST).contains(v)).ok_or_else(|| format!("{key} of a mesh is a number from 2 to {MOST}"))
        };
        let (columns, rows) = (count("columns")?, count("rows")?);
        let points = value.get("points").and_then(Value::as_array).ok_or("a mesh needs a list of points")?;
        if points.len() != columns * rows {
            return Err(format!("a mesh of {columns} by {rows} needs {} points, not {}", columns * rows, points.len()));
        }
        let knot = |(i, point): (usize, &Value)| {
            let place = Point::new((i % columns) as f64 / (columns - 1) as f64, (i / columns) as f64 / (rows - 1) as f64);
            let at = point.get("at").map_or(Ok(place), |v| pair(v, "the place of a point").map(Vec2::to_point))?;
            let mut handles = [None; 4];
            for (slot, (_, name)) in handles.iter_mut().zip(SIDES) {
                *slot = point.get(name).filter(|v| !v.is_null()).map(|v| pair(v, "a handle")).transpose()?;
            }
            Ok(Knot { at, color: color(point.get("color").unwrap_or(&Value::Null))?, handles })
        };
        Ok(Self { columns, rows, knots: points.iter().enumerate().map(knot).collect::<Result<_, String>>()? })
    }

    pub fn to_json(&self) -> Value {
        let short = |v: f64| (v * 1e4).round() / 1e4;
        let point = |knot: &Knot| {
            let mut out = json!({"at": [short(knot.at.x), short(knot.at.y)], "color": show_color(knot.color)});
            for ((_, name), handle) in SIDES.iter().zip(knot.handles) {
                if let Some(v) = handle {
                    out[*name] = json!([short(v.x), short(v.y)]);
                }
            }
            out
        };
        json!({"columns": self.columns, "rows": self.rows, "points": self.knots.iter().map(point).collect::<Vec<_>>()})
    }

    /// Offset of a handle, worked out from the neighbours when it is not set.
    pub fn handle(&self, index: usize, side: Side) -> Vec2 {
        let set = |at: usize, side: Side| self.knots[at].handles[SIDES.iter().position(|s| s.0 == side).unwrap_or(0)];
        if let Some(own) = set(index, side) {
            return own;
        }
        let (column, row) = (index % self.columns, index / self.columns);
        let is_level = matches!(side, Side::Left | Side::Right);
        let (place, count, step) = if is_level { (column, self.columns, 1) } else { (row, self.rows, self.columns) };
        let before = if place > 0 { index - step } else { index };
        let after = if place + 1 < count { index + step } else { index };
        // A third of the way for a straight line, and even speed through a point in the middle.
        let along = (self.knots[after].at - self.knots[before].at) / ((after - before) / step * 3) as f64;
        if matches!(side, Side::Left | Side::Up) { -along } else { along }
    }

    /// The curve from a point to its neighbour on the right or below.
    pub fn edge(&self, index: usize, is_level: bool) -> CubicBez {
        let (next, out, back) = if is_level { (index + 1, Side::Right, Side::Left) } else { (index + self.columns, Side::Down, Side::Up) };
        let (a, b) = (self.knots[index].at, self.knots[next].at);
        CubicBez::new(a, a + self.handle(index, out), b + self.handle(next, back), b)
    }

    /// Straight colors, `width` by `height` pixels.
    pub fn draw(&self, width: usize, height: usize) -> Vec<u8> {
        let mut out = vec![0; width * height * 4];
        let scale = Vec2::new(width as f64, height as f64);
        for row in 0..self.rows - 1 {
            for column in 0..self.columns - 1 {
                let grid = self.cell(row * self.columns + column, scale);
                for (y, x) in (0..STEPS).flat_map(|y| (0..STEPS).map(move |x| (y, x))) {
                    let at = |dx: usize, dy: usize| &grid[(y + dy) * (STEPS + 1) + x + dx];
                    triangle(&mut out, [width, height], [at(0, 0), at(1, 0), at(0, 1)]);
                    triangle(&mut out, [width, height], [at(1, 0), at(1, 1), at(0, 1)]);
                }
            }
        }
        out
    }

    /// Places in pixels and colors over the patch between four points.
    fn cell(&self, first: usize, scale: Vec2) -> Vec<Spot> {
        let (top, bottom) = (self.edge(first, true), self.edge(first + self.columns, true));
        let (left, right) = (self.edge(first, false), self.edge(first + 1, false));
        let corners = [first, first + 1, first + self.columns, first + self.columns + 1].map(|i| &self.knots[i]);
        let smooth = |t: f64| t * t * (3.0 - 2.0 * t);
        let side = |i: usize| i as f64 / STEPS as f64;
        let spot = |(y, x): (usize, usize)| {
            let (u, v) = (side(x), side(y));
            let part = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
            // The patch that has these four curves as its sides.
            let sides = top.eval(u).to_vec2() * (1.0 - v) + bottom.eval(u).to_vec2() * v + left.eval(v).to_vec2() * (1.0 - u) + right.eval(v).to_vec2() * u;
            let at = corners.iter().zip(part).fold(sides, |sum, (knot, p)| sum - knot.at.to_vec2() * p);
            let (u, v) = (smooth(u), smooth(v));
            let part = [(1.0 - u) * (1.0 - v), u * (1.0 - v), (1.0 - u) * v, u * v];
            let color = std::array::from_fn(|c| corners.iter().zip(part).map(|(knot, p)| knot.color.0[c] * p as f32).sum());
            Spot { at: Vec2::new(at.x * scale.x, at.y * scale.y), color }
        };
        (0..=STEPS).flat_map(|y| (0..=STEPS).map(move |x| (y, x))).map(spot).collect()
    }
}

struct Spot {
    at: Vec2,
    color: [f32; 4],
}

/// Fill the pixels whose middle is inside, its sides included, so that neighbours leave no gap.
fn triangle(out: &mut [u8], [width, height]: [usize; 2], [a, b, c]: [&Spot; 3]) {
    let area = (b.at - a.at).cross(c.at - a.at);
    if area.abs() < 1e-9 {
        return;
    }
    let range = |values: [f64; 3], most: usize| {
        let low = values.into_iter().fold(f64::INFINITY, f64::min) - 0.5;
        let high = values.into_iter().fold(f64::NEG_INFINITY, f64::max) - 0.5;
        (low.ceil().max(0.0) as usize)..((high.floor() + 1.0).clamp(0.0, most as f64) as usize)
    };
    for y in range([a.at.y, b.at.y, c.at.y], height) {
        for x in range([a.at.x, b.at.x, c.at.x], width) {
            let p = Vec2::new(x as f64 + 0.5, y as f64 + 0.5);
            let (v, w) = ((p - a.at).cross(c.at - a.at) / area, (b.at - a.at).cross(p - a.at) / area);
            let u = 1.0 - v - w;
            if u < -1e-7 || v < -1e-7 || w < -1e-7 {
                continue;
            }
            let mixed = std::array::from_fn(|i| a.color[i] * u as f32 + b.color[i] * v as f32 + c.color[i] * w as f32);
            out[(y * width + x) * 4..][..4].copy_from_slice(&to_bytes(mixed));
        }
    }
}
