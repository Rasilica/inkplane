//! Looking for mistakes a designer would see: cut text, overlaps, low contrast and so on.

mod color;
mod place;
mod tidy;
mod usage;

use crate::{api, edit::Editor, id::Id, node::*, render::Renderer, scene::text_limits};
use kurbo::Rect;
use serde_json::{Value, json};
use std::sync::Arc;

pub use usage::usage;

/// Layers looked at in one go.
const MOST: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Something cannot be read or seen.
    Error,
    Warning,
    /// Could be tidier.
    Info,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub check: &'static str,
    pub severity: Severity,
    /// The layer, as commands take it.
    pub id: String,
    pub name: String,
    /// Another layer involved.
    pub other: Option<String>,
    pub message: String,
    /// A command that solves it.
    pub fix: Option<Value>,
}

impl Problem {
    pub fn identity(&self) -> (&'static str, String, Option<String>) {
        (self.check, self.id.clone(), self.other.clone())
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    pub fn show(&self) -> Value {
        let severity = match self.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "WARNING",
            Severity::Info => "INFO",
        };
        let mut out = json!({"check": self.check, "severity": severity, "id": self.id, "layer": self.name, "message": self.message});
        if let Some(other) = &self.other {
            out["other"] = other.clone().into();
        }
        if let Some(fix) = &self.fix {
            out["fix"] = fix.clone();
        }
        out
    }
}

/// Names of the checks, for choosing some of them.
pub const CHECKS: &[&str] = &[
    "text-cut", "covered-text", "outside", "overflow", "misaligned", "uneven-gap", "contrast", "off-style", "component-copy",
    "missing-image", "missing-font", "unneeded", "touch-target", "responsive",
];

/// A visible layer with where it stands on the page.
struct Seen {
    id: Id,
    node: Arc<Node>,
    area: Rect,
    /// Index of the parent in the list.
    parent: Option<usize>,
    children: Vec<usize>,
    /// Asked about, not only here because it surrounds a layer that was.
    wanted: bool,
}

struct Inspector<'a> {
    ed: &'a mut Editor,
    renderer: &'a mut Renderer,
    seen: Vec<Seen>,
    out: Vec<Problem>,
}

/// Look at layers or pages and what is inside them. No `checks` means all but `responsive`,
/// which tries other widths and takes longer.
pub fn check(ed: &mut Editor, renderer: &mut Renderer, ids: &[Id], checks: &[String]) -> Vec<Problem> {
    let mut inspector = Inspector { ed, renderer, seen: Vec::new(), out: Vec::new() };
    // What a layer looks like depends on what is around it, so whole screens are read.
    let mut tops: Vec<Id> = Vec::new();
    for id in ids {
        let mut top = *id;
        while let Some(parent) = inspector.ed.scene.parent(&inspector.ed.doc, top)
            && inspector.ed.doc.get(parent).is_none_or(|n| !matches!(n.kind, Kind::Page | Kind::Document))
        {
            top = parent;
        }
        if !tops.contains(&top) {
            tops.push(top);
        }
    }
    for top in tops {
        inspector.collect(top, None, ids);
    }
    for index in 0..inspector.seen.len() {
        if !inspector.seen[index].wanted {
            continue;
        }
        inspector.letters(index);
        inspector.surroundings(index);
        inspector.resources(index);
        inspector.leftovers(index);
    }
    inspector.contrast();
    inspector.palette();
    inspector.copies();
    let mut out = inspector.out;
    if checks.iter().any(|c| c == "responsive") {
        out.extend(place::responsive(ed, renderer, ids));
    }
    if !checks.is_empty() {
        out.retain(|p| checks.iter().any(|c| c == p.check));
    }
    out.sort_by_key(|p| p.severity);
    out
}

impl Inspector<'_> {
    fn collect(&mut self, id: Id, parent: Option<usize>, asked: &[Id]) {
        if self.seen.len() >= MOST {
            return;
        }
        let Some(node) = self.ed.scene.node(&self.ed.doc, id) else { return };
        let wanted = asked.contains(&id) || parent.is_some_and(|p| self.seen[p].wanted);
        if !node.visible {
            if wanted && !id.is_virtual() && node.extra.prop_refs.is_empty() && node.kind != Kind::Page {
                self.report("unneeded", Severity::Info, id, &node, None, "the layer is hidden".into(), None);
            }
            return;
        }
        let area = self.ed.scene.world(&self.ed.doc, id).transform_rect_bbox(node.rect());
        let index = self.seen.len();
        self.seen.push(Seen { id, node, area, parent, children: Vec::new(), wanted });
        if let Some(parent) = parent {
            self.seen[parent].children.push(index);
        }
        for child in self.ed.scene.children(&self.ed.doc, id) {
            self.collect(child, Some(index), asked);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn report(&mut self, check: &'static str, severity: Severity, id: Id, node: &Node, other: Option<Id>, message: String, fix: Option<Value>) {
        let show = |id: Id| api::show(&self.ed.scene, id);
        self.out.push(Problem { check, severity, id: show(id), name: node.name.to_string(), other: other.map(show), message, fix });
    }

    /// Text that does not fit its box, or has a font that is not here.
    fn letters(&mut self, index: usize) {
        let (id, node) = (self.seen[index].id, self.seen[index].node.clone());
        let Some(block) = node.text() else { return };
        let shown = api::show(&self.ed.scene, id);
        let layout = self.ed.scene.texts.layout(block, text_limits(&node, block));
        let [width, height] = node.size;
        let limits = crate::text::Limits { width: Some(width), height: None };
        let taller = block.resize == TextResize::None && {
            let whole = TextBlock { truncate: false, max_lines: None, ..TextBlock::clone(block) };
            self.ed.scene.texts.layout(&Arc::new(whole), limits).size[1] > height + 1.0
        };
        let wider = block.resize != TextResize::WidthAndHeight && layout.lines.iter().any(|l| l.width > width + 1.0);
        let shortened = block.truncate && layout.truncated;
        if shortened {
            let message = "the end of the text is replaced by an ellipsis".into();
            self.report("text-cut", Severity::Info, id, &node, None, message, None);
        } else if taller || wider {
            let what = if taller { "taller" } else { "wider" };
            let fix = json!({"name": "update_node", "args": {"id": shown, "set": {"textAutoResize": if taller { "HEIGHT" } else { "WIDTH_AND_HEIGHT" }}}});
            self.report("text-cut", Severity::Error, id, &node, None, format!("the text is {what} than its box"), Some(fix));
        }
        let mut missing: Vec<Text> = Vec::new();
        for style in block.runs.iter().map(|r| &r.style).chain([&block.style]) {
            let family = &style.font.family;
            if !missing.contains(family) && !self.ed.scene.texts.fonts.has(family) {
                missing.push(family.clone());
            }
        }
        for family in missing {
            let message = format!("the font {family} is not installed; another one is shown");
            self.report("missing-font", Severity::Warning, id, &node, None, message, None);
        }
    }

    fn resources(&mut self, index: usize) {
        let (id, node) = (self.seen[index].id, self.seen[index].node.clone());
        let paints = node.fills.iter().chain(node.strokes.iter()).filter(|p| p.visible);
        let lost: Vec<Text> = paints
            .filter(|p| p.kind == PaintKind::Image)
            .filter_map(|p| p.image.clone())
            .filter(|hash| self.renderer.image_size(&*self.ed.origin, hash).is_none())
            .collect();
        if let Some(hash) = lost.first() {
            let message = format!("the image {} is missing or damaged", &hash[..hash.len().min(8)]);
            self.report("missing-image", Severity::Error, id, &node, None, message, None);
        }
        let area = self.seen[index].area;
        if !node.extra.reactions.is_empty() && (area.width() < 44.0 || area.height() < 44.0) && node.kind != Kind::Page {
            let message = format!("the target is {:.0} × {:.0}; fingers need 44 × 44", area.width(), area.height());
            self.report("touch-target", Severity::Info, id, &node, None, message, None);
        }
    }
}

#[cfg(test)]
mod tests;
