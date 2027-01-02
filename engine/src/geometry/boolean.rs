//! Boolean operations on curved shapes. Curves stay curves.

use super::{Area, closed};
use crate::node::BooleanOp;
use kurbo::{BezPath, Shape as _};
use linesweeper::{BinaryOp, FillRule, binary_op};

/// Combine shapes in drawing order. Subtraction removes every later shape from the first.
pub fn combine(op: BooleanOp, shapes: &[Vec<Area>]) -> Result<BezPath, String> {
    let shapes: Vec<BezPath> = shapes.iter().map(|areas| merge(areas)).collect::<Result<_, _>>()?;
    let Some((first, rest)) = shapes.split_first() else { return Ok(BezPath::new()) };
    match op {
        BooleanOp::Union => union(&shapes),
        BooleanOp::Subtract => pair(first, &union(rest)?, BinaryOp::Difference),
        BooleanOp::Intersect => fold(first, rest, BinaryOp::Intersection),
        BooleanOp::Exclude => fold(first, rest, BinaryOp::Xor),
    }
}

/// One non-zero path for the areas of a single layer.
pub fn merge(areas: &[Area]) -> Result<BezPath, String> {
    let paths: Vec<BezPath> = areas
        .iter()
        .map(|area| {
            let path = closed(&area.path);
            // Even-odd paths are rewritten so that both rules agree on them.
            if area.even_odd { operate(&path, &BezPath::new(), FillRule::EvenOdd, BinaryOp::Union) } else { Ok(path) }
        })
        .collect::<Result<_, _>>()?;
    union(&paths)
}

/// Halving keeps the paths small for longer than adding them one by one.
fn union(paths: &[BezPath]) -> Result<BezPath, String> {
    match paths {
        [] => Ok(BezPath::new()),
        [only] => Ok(only.clone()),
        _ => {
            let (a, b) = paths.split_at(paths.len() / 2);
            let (a, b) = (union(a)?, union(b)?);
            pair(&a, &b, BinaryOp::Union)
        }
    }
}

fn fold(first: &BezPath, rest: &[BezPath], op: BinaryOp) -> Result<BezPath, String> {
    rest.iter().try_fold(first.clone(), |shape, next| pair(&shape, next, op))
}

fn pair(a: &BezPath, b: &BezPath, op: BinaryOp) -> Result<BezPath, String> {
    let apart = a.elements().is_empty() || b.elements().is_empty() || {
        let common = a.bounding_box().intersect(b.bounding_box());
        common.width() <= 0.0 || common.height() <= 0.0
    };
    if apart {
        // Nothing overlaps, so no crossing has to be found.
        return Ok(match op {
            BinaryOp::Union | BinaryOp::Xor => a.iter().chain(b.iter()).collect(),
            BinaryOp::Difference => a.clone(),
            BinaryOp::Intersection => BezPath::new(),
        });
    }
    operate(a, b, FillRule::NonZero, op)
}

fn operate(a: &BezPath, b: &BezPath, rule: FillRule, op: BinaryOp) -> Result<BezPath, String> {
    if a.elements().is_empty() && b.elements().is_empty() {
        return Ok(BezPath::new());
    }
    let contours = binary_op(a, b, rule, op).map_err(|error| error.to_string())?;
    Ok(contours.contours().flat_map(|contour| contour.path.iter().collect::<Vec<_>>()).collect())
}

pub fn subtract(a: &BezPath, b: &BezPath) -> Result<BezPath, String> {
    pair(&closed(a), &closed(b), BinaryOp::Difference)
}

pub fn intersect(a: &BezPath, b: &BezPath) -> Result<BezPath, String> {
    pair(&closed(a), &closed(b), BinaryOp::Intersection)
}
