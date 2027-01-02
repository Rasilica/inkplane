//! Contrast of text, and colors that stray from the shared ones.

use super::{Inspector, Severity};
use crate::{api, node::*};
use serde_json::json;

fn light(color: [f32; 3]) -> f32 {
    let part = |v: f32| if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * part(color[0]) + 0.7152 * part(color[1]) + 0.0722 * part(color[2])
}

/// Contrast ratio as WCAG defines it.
pub fn ratio(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn over(top: Rgba, alpha: f32, below: [f32; 3]) -> [f32; 3] {
    let [r, g, b, a] = top.0;
    let a = a * alpha;
    [r, g, b].iter().zip(below).map(|(t, b)| t * a + b * (1.0 - a)).collect::<Vec<_>>().try_into().unwrap_or(below)
}

/// What fills put on each possible color behind them. `None` when an image decides.
fn painted(fills: &[Paint], opacity: f32, behind: Vec<[f32; 3]>) -> Option<Vec<[f32; 3]>> {
    let mut now = behind;
    for paint in fills.iter().filter(|p| p.visible && p.opacity > 0.0) {
        let alpha = paint.opacity * opacity;
        now = match paint.kind {
            PaintKind::Solid => now.into_iter().map(|b| over(paint.color, alpha, b)).collect(),
            PaintKind::Image | PaintKind::Other => return None,
            // Text may lie anywhere on a gradient.
            _ => now.iter().flat_map(|b| paint.stops.iter().map(|s| over(s.color, alpha, *b))).take(64).collect(),
        };
    }
    Some(now)
}

impl Inspector<'_> {
    pub(super) fn contrast(&mut self) {
        for index in 0..self.seen.len() {
            let seen = &self.seen[index];
            let Some(block) = seen.node.text() else { continue };
            if !seen.wanted || block.characters.trim().is_empty() {
                continue;
            }
            let (id, node, block) = (seen.id, seen.node.clone(), block.clone());
            let Some(behind) = self.behind(index) else { continue };
            let mut worst: Option<(f32, f32)> = None;
            for style in block.runs.iter().map(|r| &r.style).chain(block.runs.is_empty().then_some(&block.style)) {
                let fills = style.fills.as_ref().unwrap_or(&node.fills);
                let is_large = style.size >= 24.0 || (style.size >= 18.66 && crate::text::attributes(&style.font.style).0.value() >= 700.0);
                let needed = if is_large { 3.0 } else { 4.5 };
                for back in &behind {
                    let Some(front) = painted(fills, node.opacity, vec![*back]) else { continue };
                    let least = front.iter().map(|f| ratio(*f, *back)).fold(f32::MAX, f32::min);
                    if least < needed && worst.is_none_or(|w| least / needed < w.0 / w.1) {
                        worst = Some((least, needed));
                    }
                }
            }
            if let Some((found, needed)) = worst {
                let severity = if found < 1.5 { Severity::Error } else { Severity::Warning };
                let message = format!("the contrast to the background is {found:.2}:1; {needed}:1 is needed");
                self.report("contrast", severity, id, &node, None, message, None);
            }
        }
    }

    /// Colors that may lie behind a layer.
    fn behind(&self, index: usize) -> Option<Vec<[f32; 3]>> {
        let area = self.seen[index].area;
        // From the layer outwards, every surface that lies under it.
        let mut surfaces: Vec<&Node> = Vec::new();
        let mut at = index;
        let page = loop {
            let Some(parent) = self.seen[at].parent else { break at };
            let siblings = &self.seen[parent].children;
            let below = siblings.iter().take_while(|c| **c != at).collect::<Vec<_>>();
            for sibling in below.into_iter().rev() {
                let other = &self.seen[*sibling];
                let holds = other.area.x0 <= area.x0 + 1.0 && other.area.y0 <= area.y0 + 1.0 && other.area.x1 >= area.x1 - 1.0 && other.area.y1 >= area.y1 - 1.0;
                if holds && other.node.kind != Kind::Text && other.node.mask.is_none() {
                    surfaces.push(&other.node);
                }
            }
            surfaces.push(&self.seen[parent].node);
            at = parent;
        };
        let ground = self.ground(page);
        surfaces.iter().rev().try_fold(vec![ground], |now, node| painted(&node.fills, node.opacity, now))
    }

    /// Color of the page the list was made for.
    fn ground(&self, top: usize) -> [f32; 3] {
        let id = self.seen[top].id;
        let page = self.ed.doc.page_of(id).and_then(|p| self.ed.doc.get(p)).and_then(|p| p.extra.page.clone());
        let [r, g, b, _] = page.map_or(Rgba::WHITE, |p| p.background).0;
        [r, g, b]
    }

    /// Plain colors that equal or almost equal a shared one.
    pub(super) fn palette(&mut self) {
        let mut shared: Vec<(String, String, Rgba, bool)> = Vec::new();
        for node in self.ed.doc.nodes() {
            if node.extra.style_kind == StyleKind::Fill
                && let [only] = &node.fills[..]
                && only.kind == PaintKind::Solid
            {
                shared.push((node.id.to_string(), node.name.to_string(), only.color.alpha(only.opacity), true));
            }
            if let Some(variable) = &node.extra.variable
                && let Some((_, VarValue::Color(color))) = variable.values.first()
            {
                shared.push((node.id.to_string(), node.name.to_string(), *color, false));
            }
        }
        if shared.is_empty() || shared.len() > 2000 {
            return;
        }
        shared.sort_by(|a, b| a.0.cmp(&b.0));
        for index in 0..self.seen.len() {
            let seen = &self.seen[index];
            let has_style = seen.node.extra.styles.as_ref().is_some_and(|s| s.fill.is_some());
            if !seen.wanted || seen.id.is_virtual() || has_style {
                continue;
            }
            let [paint] = &seen.node.fills[..] else { continue };
            if paint.kind != PaintKind::Solid || paint.var.is_some() || !paint.visible {
                continue;
            }
            let own = paint.color.alpha(paint.opacity);
            let far = |c: &Rgba| own.0.iter().zip(c.0).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            let Some(nearest) = shared.iter().min_by(|a, b| far(&a.2).total_cmp(&far(&b.2))) else { continue };
            let distance = far(&nearest.2);
            // Pure black and white are common without meaning a style.
            let is_plain = own == Rgba::BLACK || own == Rgba::WHITE;
            if distance > 0.03 || is_plain {
                continue;
            }
            let (id, node) = (seen.id, seen.node.clone());
            let same = distance < 0.003;
            let message = format!("the color {} {} the shared color {}", api::show_color(own), if same { "equals" } else { "almost equals" }, nearest.1);
            let set = if nearest.3 {
                json!({"fillStyle": nearest.0})
            } else {
                json!({"fills": [{"type": "SOLID", "color": api::show_color(nearest.2), "variable": nearest.0}]})
            };
            let fix = json!({"name": "update_node", "args": {"id": id.to_string(), "set": set}});
            self.report("off-style", if same { Severity::Info } else { Severity::Warning }, id, &node, None, message, Some(fix));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_matches_known_pairs() {
        assert!((ratio([0.0; 3], [1.0; 3]) - 21.0).abs() < 0.01);
        // #767676 on white is the lightest gray that passes.
        let gray = 118.0 / 255.0;
        assert!((ratio([gray; 3], [1.0; 3]) - 4.54).abs() < 0.01);
    }
}
