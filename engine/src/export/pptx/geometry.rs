//! Where a shape is and what outline it has.

use super::xml::{angle, emu};
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape as _, Size};

/// A box as DrawingML places it: unrotated, then turned about its middle.
pub struct Frame {
    pub area: Rect,
    pub turn: f64,
    pub flip: bool,
    /// Leads from layer units to the unrotated box.
    pub local: Affine,
}

impl Frame {
    /// `world` leads from the layer to the slide in EMU. A skewed layer keeps the box around it.
    pub fn new(world: Affine, size: Size) -> Self {
        let [a, b, c, d, ..] = world.as_coeffs();
        let (sx, sy) = (a.hypot(b), c.hypot(d));
        let skew = (a * c + b * d).abs() > 1e-4 * sx * sy;
        if skew || sx * sy <= 0.0 {
            let area = world.transform_rect_bbox(size.to_rect());
            let local = Affine::translate(-area.origin().to_vec2()) * world;
            return Self { area, turn: 0.0, flip: false, local };
        }
        let middle = world * Point::new(size.width / 2.0, size.height / 2.0);
        let area = Rect::from_center_size(middle, (size.width * sx, size.height * sy));
        let turn = b.atan2(a).to_degrees();
        Self { area, turn, flip: world.determinant() < 0.0, local: Affine::scale_non_uniform(sx, sy) }
    }

    pub fn upright(area: Rect) -> Self {
        Self { area, turn: 0.0, flip: false, local: Affine::IDENTITY }
    }

    pub fn is_skewed(&self) -> bool {
        let [_, b, c, ..] = self.local.as_coeffs();
        b.abs() > 1e-9 || c.abs() > 1e-9
    }

    pub fn xfrm(&self, tag: &str) -> String {
        let mut out = format!("<{tag}");
        if angle(self.turn) != 0 {
            out += &format!(r#" rot="{}""#, angle(self.turn));
        }
        if self.flip {
            out += r#" flipV="1""#;
        }
        let a = self.area;
        out + &format!(
            r#"><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></{tag}>"#,
            emu(a.x0),
            emu(a.y0),
            emu(a.width()),
            emu(a.height())
        )
    }
}

pub fn preset(name: &str, adj: Option<i64>) -> String {
    let guide = adj.map_or(String::new(), |v| format!(r#"<a:gd name="adj" fmla="val {v}"/>"#));
    format!(r#"<a:prstGeom prst="{name}"><a:avLst>{guide}</a:avLst></a:prstGeom>"#)
}

/// A path already in the units of the shape's box.
pub fn custom(path: &BezPath, size: Size) -> String {
    let point = |p: &Point| format!(r#"<a:pt x="{}" y="{}"/>"#, emu(p.x), emu(p.y));
    let mut steps = String::new();
    for el in path.elements() {
        match el {
            PathEl::MoveTo(p) => steps += &format!("<a:moveTo>{}</a:moveTo>", point(p)),
            PathEl::LineTo(p) => steps += &format!("<a:lnTo>{}</a:lnTo>", point(p)),
            PathEl::QuadTo(a, p) => steps += &format!("<a:quadBezTo>{}{}</a:quadBezTo>", point(a), point(p)),
            PathEl::CurveTo(a, b, p) => {
                steps += &format!("<a:cubicBezTo>{}{}{}</a:cubicBezTo>", point(a), point(b), point(p));
            }
            PathEl::ClosePath => steps += "<a:close/>",
        }
    }
    format!(
        r#"<a:custGeom><a:avLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="{}" h="{}">{steps}</a:path></a:pathLst></a:custGeom>"#,
        emu(size.width).max(0),
        emu(size.height).max(0)
    )
}

/// PowerPoint fills the subpaths of a path alternately. Whether that differs from the nonzero rule.
pub fn needs_winding(path: &BezPath) -> bool {
    let moves = path.elements().iter().filter(|e| matches!(e, PathEl::MoveTo(_))).count();
    let around = path.bounding_box();
    if moves < 2 || around.area() <= 0.0 {
        return false;
    }
    let path = crate::geometry::flat(path);
    // shortcut: a grid of samples; an exact test is needed only if slivers ever show
    const STEPS: u32 = 48;
    (0..STEPS * STEPS).any(|i| {
        let x = around.x0 + around.width() * (f64::from(i % STEPS) + 0.5) / f64::from(STEPS);
        let y = around.y0 + around.height() * (f64::from(i / STEPS) + 0.471) / f64::from(STEPS);
        let winding = path.winding(Point::new(x, y));
        winding != 0 && winding % 2 == 0
    })
}
