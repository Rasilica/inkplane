//! Frames of a page as the slides of a presentation.

use crate::{doc::Document, id::Id, node::{Kind, Node}, scene::Scene};

/// How much of the lower frame two have to share to stand in one row.
const SAME_ROW: f64 = 0.5;

/// The frames directly on a page as they are read: row by row, each from left to right.
pub fn of_page(doc: &Document, scene: &mut Scene, page: Id) -> Vec<Id> {
    in_rows(doc, scene, page, |n| matches!(n.kind, Kind::Frame | Kind::Component | Kind::Instance) && !crate::board::is_whole(n))
}

/// What is visible in a layer, in the order it is read where nothing arranges it.
pub fn in_rows(doc: &Document, scene: &mut Scene, parent: Id, is_one: impl Fn(&Node) -> bool) -> Vec<Id> {
    let mut boxes = Vec::new();
    for id in scene.children(doc, parent) {
        if let Some(node) = scene.node(doc, id).filter(|n| n.visible && is_one(n)) {
            boxes.push((id, node.transform.affine().transform_rect_bbox(node.rect())));
        }
    }
    boxes.sort_by(|(_, a), (_, b)| a.y0.total_cmp(&b.y0));
    let mut rows: Vec<Vec<(Id, kurbo::Rect)>> = Vec::new();
    for one in boxes {
        let first = rows.last().map(|row| row[0].1);
        let shares = first.is_some_and(|f| f.y1 - one.1.y0 > one.1.height().min(f.height()) * SAME_ROW);
        if shares && let Some(row) = rows.last_mut() {
            row.push(one);
        } else {
            rows.push(vec![one]);
        }
    }
    let in_row = |mut row: Vec<(Id, kurbo::Rect)>| {
        row.sort_by(|(_, a), (_, b)| a.x0.total_cmp(&b.x0));
        row.into_iter().map(|(id, _)| id)
    };
    rows.into_iter().flat_map(in_row).collect()
}

/// What a frame says about itself as a slide.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct About {
    pub skipped: bool,
    pub notes: String,
    /// How it gives way to the next slide, and for how many seconds.
    pub leaves: Option<(String, f64)>,
    /// After how many seconds it does so by itself.
    pub delay: Option<f64>,
}

pub fn about(doc: &Document, id: Id) -> About {
    let own = doc.get(id).and_then(|n| n.own("slide")).unwrap_or_default();
    About {
        skipped: own["skipped"] == true,
        notes: own["notes"].as_str().unwrap_or_default().to_string(),
        leaves: own["transition"].as_str().filter(|t| *t != "INSTANT_TRANSITION").map(|t| (t.to_string(), own["duration"].as_f64().unwrap_or(0.3))),
        delay: own["delay"].as_f64(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::session_for_tests;
    use serde_json::json;

    #[test]
    fn slides_are_read_row_by_row() {
        let mut s = session_for_tests();
        // Placed by hand, so the rows are not quite straight.
        for (name, x, y) in [("4", 500, 330), ("2", 510, -20), ("1", 0, 0), ("3", 10, 300)] {
            s.call("create_node", &json!({"type": "FRAME", "name": name, "x": x, "y": y, "width": 480, "height": 270})).unwrap();
        }
        s.call("create_node", &json!({"type": "TEXT", "characters": "Not a slide"})).unwrap();
        let page = s.page;
        let names: Vec<_> = of_page(&s.ed.doc, &mut s.ed.scene, page).iter().map(|id| s.ed.doc.get(*id).unwrap().name.to_string()).collect();
        assert_eq!(names, ["1", "2", "3", "4"]);
    }
}
