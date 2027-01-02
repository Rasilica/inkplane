//! A path over time whose parts can turn into each other.

use super::series::Series;
use kurbo::{BezPath, PathEl, Point, Vec2};

/// Closed and open lines through points with handles.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub contours: Vec<Contour>,
    /// Of every point of every line its own place and those of the handles before and after it,
    /// as `x` and `y`.
    pub points: Series,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contour {
    pub from: usize,
    pub count: usize,
    pub closed: bool,
}

/// Numbers of one point.
pub const EACH: usize = 6;
const SAME: f64 = 1e-6;

type Vertex = [Point; 3];

fn contours(path: &BezPath) -> Vec<(Vec<Vertex>, bool)> {
    let mut out: Vec<(Vec<Vertex>, bool)> = Vec::new();
    let mut last = Point::ZERO;
    for el in path.elements() {
        let mut curve = |a: Point, b: Point, end: Point| {
            if out.last().is_none_or(|(_, closed)| *closed) {
                out.push((vec![[last; 3]], false));
            }
            let list = &mut out.last_mut().expect("one was just begun").0;
            if let Some(from) = list.last_mut() {
                from[2] = a;
            }
            list.push([end, b, end]);
        };
        match *el {
            PathEl::MoveTo(p) => out.push((vec![[p; 3]], false)),
            PathEl::LineTo(p) => curve(last, p, p),
            PathEl::QuadTo(q, p) => curve(last.lerp(q, 2.0 / 3.0), p.lerp(q, 2.0 / 3.0), p),
            PathEl::CurveTo(a, b, p) => curve(a, b, p),
            PathEl::ClosePath => {
                if let Some((list, closed)) = out.last_mut() {
                    *closed = true;
                    // It is back where it began.
                    if let [first, .., end] = list.as_mut_slice()
                        && first[0].distance(end[0]) < SAME
                    {
                        first[1] = end[1];
                        list.pop();
                    }
                    last = list[0][0];
                }
                continue;
            }
        }
        last = el.end_point().unwrap_or(last);
    }
    out.retain(|(list, _)| list.len() > 1 || list.iter().any(|v| v[1] != v[0] || v[2] != v[0]));
    out
}

impl Outline {
    /// Paths at some moments. Those with other parts than the one before do not turn into it.
    pub fn new(times: &[f64], paths: &[&BezPath]) -> Self {
        let mut all: Vec<_> = paths.iter().map(|p| contours(p)).collect();
        let most = all.iter().map(Vec::len).max().unwrap_or(0);
        let closed: Vec<bool> = (0..most).map(|i| all.iter().filter_map(|c| c.get(i)).all(|c| c.1)).collect();
        // One that is open at another moment goes back to its beginning by itself.
        for (list, is_closed) in all.iter_mut().flat_map(|c| c.iter_mut().zip(&closed)).filter(|((_, own), closed)| *own && !**closed).map(|((list, own), _)| (list, own)) {
            let first = list[0];
            list.push([first[0], first[1], first[0]]);
            *is_closed = false;
        }
        let mut from = 0;
        let list: Vec<Contour> = closed
            .into_iter()
            .enumerate()
            .map(|(i, closed)| {
                let count = all.iter().filter_map(|c| c.get(i)).map(|c| c.0.len()).max().unwrap_or(1);
                from += count;
                Contour { from: from - count, count, closed }
            })
            .collect();
        let shape = |c: &Vec<(Vec<Vertex>, bool)>| c.iter().map(|(v, closed)| (v.len(), *closed)).collect::<Vec<_>>();
        let cuts = (1..all.len()).filter(|i| shape(&all[*i]) != shape(&all[i - 1])).collect();
        // What a path has less than others is added where it ends.
        let numbers = |path: &Vec<(Vec<Vertex>, bool)>| {
            let end = path.last().and_then(|c| c.0.last()).map_or(Point::ZERO, |v| v[0]);
            let one = |(i, contour): (usize, &Contour)| {
                let own = path.get(i).map_or(&[][..], |c| c.0.as_slice());
                let rest = own.last().map_or(end, |v| v[0]);
                let mut list = own.to_vec();
                list.resize(contour.count, [rest; 3]);
                // The handle of the end belongs to the way back.
                if own.len() < contour.count
                    && let Some(last) = own.last()
                {
                    list[own.len() - 1][2] = rest;
                    list[contour.count - 1][2] = last[2];
                }
                list
            };
            list.iter().enumerate().flat_map(one).flatten().flat_map(|p| [p.x, p.y]).collect::<Vec<f64>>()
        };
        let values = all.iter().map(numbers).collect();
        Self { contours: list, points: Series { times: times.to_vec(), values, cuts } }
    }

    pub fn moved(&self, by: Vec2) -> Self {
        let points = self.points.map(|v| v.as_chunks::<2>().0.iter().flat_map(|p| [p[0] + by.x, p[1] + by.y]).collect());
        Self { contours: self.contours.clone(), points }
    }

    /// One of its lines by itself.
    pub fn part(&self, contour: &Contour) -> Series {
        let range = contour.from * EACH..(contour.from + contour.count) * EACH;
        self.points.map(|v| v[range.clone()].to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kurbo::Shape as _;

    #[test]
    fn paths_become_points_with_handles_and_the_shorter_one_is_filled_up() {
        let square = BezPath::from_svg("M0 0L10 0L10 10L0 10L0 0Z").unwrap();
        let round = kurbo::Circle::new((5.0, 5.0), 5.0).to_path(1e-3);
        let two = BezPath::from_svg("M0 0Q3 6 6 0M8 8L9 9Z").unwrap();
        let made = Outline::new(&[0.0, 1.0, 2.0], &[&square, &round, &two]);
        let shape: Vec<_> = made.contours.iter().map(|c| (c.from, c.count, c.closed)).collect();
        assert_eq!(shape, [(0, 5, false), (5, 2, true)]);
        assert_eq!(made.points.cuts, [2]);
        assert!(made.points.values.iter().all(|v| v.len() == 7 * EACH));
        assert_eq!(made.points.values[0][..12], [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 10.0, 0.0, 10.0, 0.0]);
        // A quadratic curve has its handles two thirds of the way.
        assert_eq!(made.points.values[2][..12], [0.0, 0.0, 0.0, 0.0, 2.0, 4.0, 6.0, 0.0, 4.0, 4.0, 6.0, 0.0]);
        assert_eq!(made.part(&made.contours[1]).values[0], [0.0, 0.0].repeat(6));
        assert!(contours(&BezPath::from_svg("M3 3Z").unwrap()).is_empty());
    }
}
