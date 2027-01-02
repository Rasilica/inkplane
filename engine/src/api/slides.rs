//! Commands about the frames of a page as slides.

use super::{Named, args::Args, ids, import::move_to, value::round};
use crate::{
    doc::Result,
    edit::{Editor, Tx},
    id::Id,
    node::{Kind, Node, Transition},
    slides,
};
use kurbo::Rect;
use serde_json::{Value, json};

/// Size of a slide when there is none to follow, as Figma and PowerPoint have it.
const SIZE: [f32; 2] = [1920.0, 1080.0];
/// Between two slides that have none beside them.
const GAP: f64 = 240.0;

/// The slides of a page in the order they are shown.
pub fn all(ed: &mut Editor, page: Id) -> Value {
    let mut number = 0;
    let mut out = Vec::new();
    for id in slides::of_page(&ed.doc, &mut ed.scene, page) {
        let about = slides::about(&ed.doc, id);
        let Some(node) = ed.scene.node(&ed.doc, id) else { continue };
        number += usize::from(!about.skipped);
        out.push(json!({
            "id": id.to_string(),
            "name": &*node.name,
            "number": (!about.skipped).then_some(number),
            "skipped": about.skipped,
            "notes": about.notes,
            "width": round(node.size[0]),
            "height": round(node.size[1]),
        }));
    }
    json!({"slides": out})
}

fn boxes(tx: &Tx, ids: &[Id]) -> Vec<Rect> {
    ids.iter().filter_map(|id| tx.doc.get(*id)).map(|n| n.transform.affine().transform_rect_bbox(n.rect())).collect()
}

/// Add an empty slide that looks like the one before it.
pub fn create(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let page = args.maybe_layer(tx, "page")?.unwrap_or(page);
    let mut list = slides::of_page(tx.doc, tx.scene, page);
    let after = args.maybe_layer(tx, "after")?.or(list.last().copied());
    let model = after.and_then(|id| tx.doc.get(id).cloned());
    let places = boxes(tx, &list);
    let last = places.last().copied();
    let gap = match places[..] {
        [.., a, b] if b.x0 > a.x1 => b.x0 - a.x1,
        _ => GAP,
    };
    let mut node = Node::new(Kind::Frame, "");
    node.name = args.maybe_text("name")?.map_or_else(|| format!("Slide {}", list.len() + 1), str::to_owned).into();
    node.clips = true;
    node.size = model.as_ref().map_or(SIZE, |m| m.size);
    node.fills = model.as_ref().map_or_else(|| [crate::node::Paint::solid(crate::node::Rgba([1.0; 4]))].into(), |m| m.fills.clone());
    let look = model.as_ref().and_then(|m| m.own("slide")).unwrap_or_else(|| json!({"transition": Transition::Dissolve.public(), "duration": 0.3}));
    let keys = ["transition", "duration", "easing", "delay"];
    let look: serde_json::Map<_, _> = keys.iter().filter_map(|k| Some((k.to_string(), look.get(k)?.clone()))).collect();
    node.set_own("slide", &look.into())?;
    node.parent = page;
    let id = tx.insert(node)?;
    let at = last.map_or([0.0, 0.0], |r| [r.x1 + gap, r.y0]);
    move_to(tx, &[id], at)?;
    if let Some(at) = after.and_then(|after| list.iter().position(|s| *s == after)).filter(|at| at + 1 < list.len()) {
        list.insert(at + 1, id);
        order(tx, &list, page)?;
    }
    Ok(json!({"id": ids::show(tx.scene, id)}))
}

/// Show the slides in another order: they take each other's places on the page.
pub fn arrange(tx: &mut Tx, args: Args, page: Id) -> Result<Value> {
    let wanted = args.layers(tx)?;
    let page = wanted.first().and_then(|id| tx.doc.get(*id)).map_or(page, |n| n.parent);
    order(tx, &wanted, page)?;
    Ok(json!({}))
}

fn order(tx: &mut Tx, wanted: &[Id], page: Id) -> Result<()> {
    let now = slides::of_page(tx.doc, tx.scene, page);
    if wanted.len() != now.len() || now.iter().any(|id| !wanted.contains(id)) {
        return Err("name every slide of the page once".into());
    }
    for (id, place) in wanted.iter().zip(boxes(tx, &now)) {
        move_to(tx, &[*id], [place.x0, place.y0])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::api::{Session, session_for_tests};
    use serde_json::{Value, json};

    fn names(s: &mut Session) -> Vec<String> {
        let all = s.call("get_slides", &json!({})).unwrap();
        all["slides"].as_array().unwrap().iter().map(|v| v["name"].as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn slides_are_added_after_another_and_change_places() {
        let mut s = session_for_tests();
        let add = |s: &mut Session, args: Value| s.call("create_slide", &args).unwrap()["id"].clone();
        let a = add(&mut s, json!({"name": "A"}));
        s.call("update_node", &json!({"id": a, "set": {"width": 960, "height": 540, "fills": "#112233", "slide": {"notes": "mine", "transition": "PUSH_FROM_LEFT"}}})).unwrap();
        let b = add(&mut s, json!({"name": "B"}));
        let c = add(&mut s, json!({"name": "C", "after": a}));
        assert_eq!(names(&mut s), ["A", "C", "B"]);
        let new = s.call("get_node", &json!({"id": c})).unwrap();
        // It looks like the one before and has nothing of what is said there.
        assert_eq!((&new["width"], &new["fills"][0]["color"], &new["slide"]), (&json!(960), &json!("#112233"), &json!({"transition": "PUSH_FROM_LEFT"})));
        s.call("arrange_slides", &json!({"ids": [b, a, c]})).unwrap();
        assert_eq!(names(&mut s), ["B", "A", "C"]);
        assert!(s.call("arrange_slides", &json!({"ids": [b, a]})).unwrap_err().contains("every slide"));
        s.call("undo", &json!({})).unwrap();
        assert_eq!(names(&mut s), ["A", "C", "B"]);
        s.call("update_node", &json!({"id": a, "set": {"slide": {"skipped": true}}})).unwrap();
        let all = s.call("get_slides", &json!({})).unwrap();
        assert_eq!((&all["slides"][0]["number"], &all["slides"][1]["number"]), (&Value::Null, &json!(1)));
    }
}
