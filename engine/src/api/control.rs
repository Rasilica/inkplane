//! What a layer does as a control, and what is still missing for it.

use super::{find, show};
use crate::{
    control::{self, Look},
    doc::Result,
    edit::{Editor, set_of},
    id::Id,
};
use serde_json::{Map, Value, json};

/// Parts a kind cannot work without; one of each list is enough.
fn needs(kind: &str) -> &'static [&'static str] {
    match kind {
        "SLIDER" => &["thumb", "fill"],
        "PROGRESS" => &["fill"],
        "TABS" | "POPOVER" | "TOOLTIP" | "HOVER_CARD" | "MENU" | "SELECT" | "DIALOG" => &["content"],
        _ => &[],
    }
}

/// The layer whose own behaviour an instance or a variant takes over.
fn holder(ed: &mut Editor, id: Id) -> Option<Id> {
    let node = ed.scene.node(&ed.doc, id)?;
    if node.has_own("behaviour") {
        return Some(id);
    }
    let main = node.instance().map_or(id, |i| i.main);
    [Some(main), set_of(&ed.doc, main)].into_iter().flatten().find(|id| ed.doc.get(*id).is_some_and(|n| n.has_own("behaviour")))
}

pub fn report(ed: &mut Editor, id: Id) -> Value {
    let Some(from) = holder(ed, id) else { return json!({"behaviour": null}) };
    let spec = control::of(&ed.doc, &mut ed.scene, from).unwrap_or_default();
    let kind = spec["kind"].as_str().unwrap_or_default();
    let mut parts = Map::new();
    for name in control::parts() {
        if let Some(found) = control::part(&ed.doc, &mut ed.scene, id, &spec, name) {
            let layer = ed.scene.node(&ed.doc, found).map(|n| n.name.to_string());
            parts.insert(name.into(), json!({"id": show(&ed.scene, found), "name": layer}));
        }
    }
    // A set is read by its variants.
    let shown = ed.doc.get(id).filter(|n| n.component().is_some_and(|c| c.is_set)).and_then(|_| ed.doc.children(id).first().copied()).unwrap_or(id);
    let looks = control::looks(&ed.doc, &mut ed.scene, shown, &spec);
    let has_state = looks.iter().any(|(_, _, look)| *look == Look::On) || parts.contains_key("mark") || kind == "SWITCH" && parts.contains_key("thumb");
    let named = |name: &str| spec["parts"][name].is_string();
    let mut missing: Vec<&str> = Vec::new();
    let needed = needs(kind);
    // A frame of the page may be the content, which is looked up when it opens.
    if !needed.is_empty() && !needed.iter().any(|name| parts.contains_key(*name) || named(name)) {
        missing.extend(needed);
    }
    if matches!(kind, "TOGGLE" | "SWITCH" | "CHECKBOX" | "RADIO") && !has_state {
        missing.push("state");
    }
    let mut properties: Vec<(String, Vec<String>)> = Vec::new();
    for (property, value) in control::choices(&ed.doc, &mut ed.scene, shown) {
        match properties.iter_mut().find(|(name, _)| *name == property) {
            Some((_, values)) => values.push(value),
            None => properties.push((property, vec![value])),
        }
    }
    let properties: Vec<Value> = properties.into_iter().map(|(name, values)| json!({"name": name, "values": values})).collect();
    let looks: Vec<Value> = looks.into_iter().map(|(property, value, look)| json!({"property": property, "value": value, "shows": format!("{look:?}").to_uppercase()})).collect();
    json!({"behaviour": spec, "from": (from != id).then(|| from.to_string()), "parts": parts, "looks": looks, "properties": properties, "missing": missing})
}

pub fn get(ed: &mut Editor, args: super::Args) -> Result<Value> {
    let id = find(&ed.doc, &mut ed.scene, args.text("id")?)?;
    Ok(report(ed, id))
}

#[cfg(test)]
mod tests {
    use crate::api::session_for_tests;
    use serde_json::{Value, json};

    #[test]
    fn a_control_says_what_it_found_and_what_it_lacks() {
        let mut s = session_for_tests();
        let mut ids = Vec::new();
        for name in ["On=Yes, State=Default", "On=No, State=Default", "On=No, State=Hover"] {
            ids.push(s.call("create_node", &json!({"type": "COMPONENT", "name": name, "width": 20, "height": 20})).unwrap()["id"].clone());
        }
        let set = s.call("combine_variants", &json!({"ids": ids})).unwrap()["id"].clone();
        assert_eq!(s.call("get_control", &json!({"id": ids[0]})).unwrap(), json!({"behaviour": null}));
        s.call("update_node", &json!({"ids": [set], "set": {"behaviour": {"kind": "SWITCH"}}})).unwrap();
        let instance = s.call("create_instance", &json!({"component": ids[0]})).unwrap()["id"].clone();
        for id in [&instance, &set] {
            let found = s.call("get_control", &json!({"id": id})).unwrap();
            assert_eq!((&found["missing"], found["looks"].as_array().unwrap().len()), (&json!([]), 4), "{found}");
            assert_eq!(found["properties"], json!([{"name": "On", "values": ["Yes", "No"]}, {"name": "State", "values": ["Default", "Hover"]}]));
            assert_eq!(found["from"], if id == &set { Value::Null } else { set.clone() });
        }
        let bare = s.call("create_node", &json!({"type": "FRAME", "width": 20, "height": 20, "behaviour": {"kind": "SLIDER"}})).unwrap()["id"].clone();
        assert_eq!(s.call("get_control", &json!({"id": bare})).unwrap()["missing"], json!(["thumb", "fill"]));
        let bad = s.call("update_node", &json!({"ids": [bare], "set": {"behaviour": {"kind": "SLIDER", "parts": {"knob": "x"}}}})).unwrap_err();
        assert!(bad.contains("behaviour.parts has no `knob`"), "{bad}");
    }
}
