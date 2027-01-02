//! Component properties in sets and variants, as other programs expect them in files.

use crate::{
    api::{Session, session_for_tests as session, tests_round::reopened},
    fields::{items, name_at},
    id::Id,
    kiwi::Fields,
    node::*,
};
use serde_json::{Value, json};

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn get(s: &mut Session, id: &Value, key: &str) -> Value {
    call(s, "get_node", json!({"id": id}))[key].clone()
}

fn id(v: &Value) -> Id {
    v.as_str().unwrap().parse().unwrap()
}

/// A button component whose label is a property.
fn button(s: &mut Session, name: &str) -> (Value, Value) {
    let node = call(s, "create_node", json!({"type": "COMPONENT", "name": name, "children": [{"type": "TEXT", "name": "Label", "characters": name}]}))["id"].clone();
    let label = call(s, "get_node", json!({"id": node, "depth": 1}))["children"][0]["id"].clone();
    call(s, "expose_property", json!({"id": label, "property": "characters", "name": "Label"}));
    (node, label)
}

fn keys(v: &crate::kiwi::Value) -> Vec<&'static str> {
    let crate::kiwi::Value::Object(fields) = v else { panic!("{v:?}") };
    fields.keys().collect()
}

fn record(s: &Session, node: &Value) -> Fields {
    let mut blobs = crate::blobs::Blobs::default();
    s.ed.origin.record(s.ed.doc.get(id(node)).unwrap(), &mut blobs)
}

/// The property a layer is tied to, by the only entry that counts in files.
fn tied(record: &Fields) -> Id {
    let entries = items(record.get("parameterConsumptionMap").unwrap().get("entries").unwrap());
    let entry = entries.iter().find(|e| name_at(e, "variableField") == Some("TEXT_DATA")).unwrap();
    let data = entry.get("variableData").unwrap();
    assert_eq!((name_at(data, "dataType"), name_at(data, "resolvedDataType")), (Some("PROP_REF"), Some("TEXT_DATA")));
    let def = data.get("value").unwrap().get("propRefValue").unwrap().get("defId").unwrap();
    Id::new(def.get("sessionID").unwrap().as_u32().unwrap(), def.get("localID").unwrap().as_u32().unwrap())
}

#[test]
fn variants_share_the_properties_of_their_set() {
    let mut s = session();
    let (small, small_label) = button(&mut s, "Button/Small");
    let (large, large_label) = button(&mut s, "Button/Large");
    let set = call(&mut s, "combine_variants", json!({"ids": [small, large]}))["id"].clone();
    let listed = get(&mut s, &set, "componentPropertyDefinitions");
    let names: Vec<_> = listed.as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Property 1", "Label"], "{listed}");
    let label = listed[1]["id"].clone();
    assert_eq!(get(&mut s, &small, "componentPropertyDefinitions"), Value::Null);

    // Each variant repeats the property, and its layer follows the copy.
    let mut copies = Vec::new();
    for (variant, layer) in [(&small, &small_label), (&large, &large_label)] {
        assert_eq!(get(&mut s, layer, "componentPropertyReferences"), json!({"characters": label}));
        let defs = record(&s, variant).get("componentPropDefs").unwrap().clone();
        assert_eq!(items(&defs).iter().map(keys).collect::<Vec<_>>(), [["id", "parentPropDefId"]]);
        let own = s.ed.doc.get(id(variant)).unwrap().component().unwrap().props[0].clone();
        assert_eq!((own.id, own.parent), (tied(&record(&s, layer)), Some(id(&label))));
        copies.push(own.id);
    }
    assert_ne!(copies[0], copies[1]);

    // What an instance says about the property stays when it shows the other variant.
    let copy = call(&mut s, "create_instance", json!({"component": small, "x": 0, "y": 500}))["id"].clone();
    call(&mut s, "update_node", json!({"id": copy, "set": {"componentProperties": {"Label": "저장"}}}));
    for (variant, own) in [("Small", copies[0]), ("Large", copies[1])] {
        call(&mut s, "update_node", json!({"id": copy, "set": {"componentProperties": {"Property 1": variant}}}));
        assert_eq!(s.ed.doc.get(id(&copy)).unwrap().instance().unwrap().assignments[0].def, own);
        let shown = call(&mut s, "get_node", json!({"id": copy, "depth": 1}));
        assert_eq!((&shown["children"][0]["characters"], &shown["componentProperties"]["Label"]), (&json!("저장"), &json!("저장")));
    }
    let given = record(&s, &copy).get("componentPropAssignments").unwrap().clone();
    let mut held = keys(&items(&given)[0]);
    held.sort();
    assert_eq!(held, ["defID", "value", "varValue"]);

    // A property that the set no longer has leaves its variants too, and one it gets reaches them.
    let kept = json!([listed[0], {"name": "Icon", "type": "BOOLEAN", "defaultValue": true}]);
    call(&mut s, "update_node", json!({"id": set, "set": {"componentPropertyDefinitions": kept}}));
    assert_eq!(get(&mut s, &small_label, "componentPropertyReferences"), Value::Null);
    let icon = get(&mut s, &set, "componentPropertyDefinitions")[1]["id"].clone();
    let own = |s: &Session, v: &Value| s.ed.doc.get(id(v)).unwrap().component().unwrap().props.iter().map(|p| p.parent).collect::<Vec<_>>();
    assert_eq!((own(&s, &small), own(&s, &large)), (vec![Some(id(&icon))], vec![Some(id(&icon))]));
    s.ed.doc.verify().unwrap();
}

/// Other programs take a variant's property for its own when the record still names it.
#[test]
fn components_from_a_file_become_variants_that_only_refer_to_their_set() {
    let mut s = session();
    let made = [button(&mut s, "Button/Small").0, button(&mut s, "Button/Large").0];
    let mut s = reopened(&mut s);
    let set = call(&mut s, "combine_variants", json!({"ids": made}))["id"].clone();
    for variant in &made {
        let defs = record(&s, variant).get("componentPropDefs").unwrap().clone();
        assert_eq!(items(&defs).iter().map(keys).collect::<Vec<_>>(), [["id", "parentPropDefId"]]);
    }
    let defs = record(&s, &set).get("componentPropDefs").unwrap().clone();
    let choice = items(&defs).iter().find(|d| name_at(d, "type") == Some("VARIANT")).unwrap();
    let value = choice.get("varValue").unwrap();
    assert_eq!((name_at(value, "dataType"), name_at(value.get("value").unwrap(), "textValue")), (Some("STRING"), Some("")));
}

#[test]
fn a_copied_component_and_a_variant_on_its_own_have_their_own_properties() {
    let mut s = session();
    let (small, _) = button(&mut s, "Button/Small");
    let (large, label) = button(&mut s, "Button/Large");
    let props = |s: &Session, v: &Value| s.ed.doc.get(id(v)).unwrap().component().unwrap().props.to_vec();
    let page = s.ed.doc.pages().next().unwrap().id;
    let copy = s.ed.edit("Copy", |tx| tx.duplicate(id(&small), page, 0)).unwrap();
    let (old, new) = (props(&s, &small), props(&s, &json!(copy.to_string())));
    assert_eq!((old.len(), new.len(), &new[0].name), (1, 1, &old[0].name));
    assert_ne!(old[0].id, new[0].id);
    let inside = s.ed.doc.children(copy)[0];
    assert_eq!(s.ed.doc.get(inside).unwrap().extra.prop_refs[0].def, new[0].id);

    call(&mut s, "combine_variants", json!({"ids": [small, large]}));
    call(&mut s, "move_node", json!({"id": large, "parent": page.to_string()}));
    let own = props(&s, &large);
    assert_eq!((own.len(), &*own[0].name, own[0].kind, own[0].parent), (1, "Label", PropKind::Text, None));
    assert_eq!(get(&mut s, &label, "componentPropertyReferences"), json!({"characters": own[0].id.to_string()}));
}

#[test]
fn a_property_with_a_new_default_says_so_everywhere() {
    let mut s = session();
    let (node, _) = button(&mut s, "Button");
    let mut listed = get(&mut s, &node, "componentPropertyDefinitions");
    listed[0]["defaultValue"] = json!("확인");
    call(&mut s, "update_node", json!({"id": node, "set": {"componentPropertyDefinitions": listed}}));
    let def = items(record(&s, &node).get("componentPropDefs").unwrap())[0].clone();
    let text = |v: &crate::kiwi::Value, key: &str| name_at(v.get(key).unwrap(), "characters").unwrap().to_owned();
    let newer = def.get("varValue").unwrap().get("value").unwrap();
    assert_eq!((text(def.get("initialValue").unwrap(), "textValue"), text(newer, "textDataValue")), ("확인".into(), "확인".into()));
}

/// A layer that can be hidden and replaced offers two properties of one name, as files do.
#[test]
fn properties_of_one_name_are_told_apart() {
    let mut s = session();
    let icons = ["Star", "Moon"].map(|name| call(&mut s, "create_node", json!({"type": "COMPONENT", "name": name}))["id"].clone());
    let card = call(&mut s, "create_node", json!({"type": "COMPONENT", "name": "Card"}))["id"].clone();
    let icon = call(&mut s, "create_instance", json!({"component": icons[0], "parent": card, "set": {"name": "Icon"}}))["id"].clone();
    let swap = call(&mut s, "expose_property", json!({"id": icon, "property": "mainComponent"}))["property"].clone();
    let shown = call(&mut s, "expose_property", json!({"id": icon, "property": "visible"}))["property"].clone();
    assert_ne!(swap, shown);
    let copy = call(&mut s, "create_instance", json!({"component": card}))["id"].clone();

    let second = format!("Icon#{}", shown.as_str().unwrap());
    assert_eq!(get(&mut s, &copy, "componentProperties"), json!({"Icon": icons[0], second.as_str(): true}));
    call(&mut s, "update_node", json!({"id": copy, "set": {"componentProperties": {"Icon": icons[1], second.as_str(): false}}}));
    assert_eq!(get(&mut s, &copy, "componentProperties"), json!({"Icon": icons[1], second.as_str(): false}));
    let inside = call(&mut s, "get_node", json!({"id": copy, "depth": 1}))["children"][0].clone();
    assert_eq!((&inside["visible"], &inside["mainComponent"]), (&json!(false), &icons[1]));
}
