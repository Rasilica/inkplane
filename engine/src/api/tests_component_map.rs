use super::{Session, tests::session};
use crate::doc::Result;
use serde_json::{Value, json};

fn make(s: &mut Session, args: Value) -> Result<Value> {
    Ok(s.call("create_node", &args)?["id"].take())
}

#[test]
fn component_map_counts_instances_per_screen_and_describes_variants() -> Result<()> {
    let mut s = session();
    let mut variants = Vec::new();
    for name in ["단추/기본", "단추/선택"] {
        variants.push(make(&mut s, json!({"type":"COMPONENT", "name":name,
            "children":[{"type":"TEXT","name":"제목","characters":"확인"},{"type":"FRAME","name":"내용"}]}))?);
    }
    let set = s.call("combine_variants", &json!({"ids":variants}))?["id"].take();
    let badge = make(&mut s, json!({"type":"COMPONENT","name":"Badge"}))?;
    let home = make(&mut s, json!({"type":"FRAME","name":"홈","width":320,"height":400}))?;
    let list = make(&mut s, json!({"type":"FRAME","name":"List","width":200,"height":200}))?;
    let small = make(&mut s, json!({"type":"FRAME","width":199,"height":400}))?;
    let section = make(&mut s, json!({"type":"SECTION","name":"기획","width":450,"height":300}))?;
    let nested = make(&mut s, json!({"type":"FRAME","parent":home}))?;
    for parent in [&home, &nested, &list, &small, &section] {
        s.call("create_instance", &json!({"component":variants[0],"parent":parent}))?;
    }
    let before = s.call("get_document", &json!({}))?;
    let map = s.call("export_component_map", &json!({}))?;
    assert_eq!((&map["componentCount"], &map["screenCount"]), (&json!(4), &json!(2)));
    assert_eq!(map["sections"], json!([{"id":section,"name":"기획","childCount":1}]));
    let parts = map["components"].as_array().unwrap();
    assert_eq!(parts[0]["id"], variants[0]);
    assert_eq!(parts[0]["instanceCount"], 5);
    assert_eq!(parts[0]["usedOnScreens"], json!(["홈","List"]));
    assert_eq!(parts[0]["propCandidates"], json!(["text:제목","slot:내용"]));
    let group = parts.iter().find(|v| v["id"] == set).unwrap();
    assert_eq!(group["type"], "COMPONENT_SET");
    assert_eq!(group["variants"].as_array().unwrap().len(), 2);
    assert_eq!(parts.iter().find(|v| v["id"] == badge).unwrap()["instanceCount"], 0);
    assert_eq!(map["screens"][0]["componentRefs"], json!([{"id":variants[0],"name":parts[0]["name"],"count":2}]));
    assert_eq!(map["screens"][1]["componentRefs"][0]["count"], 1);
    assert_eq!(s.call("get_document", &json!({}))?, before);
    Ok(())
}

#[test]
fn component_map_resolves_a_page_without_switching_or_exposing_a_draft() -> Result<()> {
    let mut s = session();
    let first = s.page;
    let page = s.call("create_page", &json!({"name":"구성"}))?["id"].take();
    make(&mut s, json!({"type":"COMPONENT","name":"다른 페이지","parent":page}))?;
    let draft = s.call("begin_transaction", &json!({}))?["transaction"].take();
    make(&mut s, json!({"type":"COMPONENT","name":"임시","parent":page,"transaction":draft}))?;
    let version = (s.ed.doc.version(), s.ed.doc.undo_depth());
    let by_name = s.call("export_component_map", &json!({"page":"구성"}))?;
    assert_eq!(by_name["componentCount"], 1);
    assert_eq!(by_name, s.call("export_component_map", &json!({"page":page}))?);
    assert_eq!(s.call("export_component_map", &json!({"page":page,"transaction":draft}))?["componentCount"], 2);
    assert_eq!(s.call("export_component_map", &json!({}))?["componentCount"], 0);
    assert!(s.call("export_component_map", &json!({"page":"없음"})).is_err());
    assert_eq!((s.page, s.ed.doc.version(), s.ed.doc.undo_depth()), (first, version.0, version.1));
    s.call("create_page", &json!({"name":"구성"}))?;
    assert!(s.call("export_component_map", &json!({"page":"구성"})).is_err());
    assert_eq!(s.call("export_component_map", &json!({"page":page}))?, by_name);
    Ok(())
}

#[test]
fn component_map_pages_long_lists_without_changing_totals() -> Result<()> {
    let mut s = session();
    let first = make(&mut s, json!({"type":"COMPONENT","name":"첫째"}))?;
    let last = make(&mut s, json!({"type":"COMPONENT","name":"둘째"}))?;
    let home = make(&mut s, json!({"type":"FRAME","width":200,"height":240}))?;
    s.call("create_instance", &json!({"component":first,"parent":home}))?;
    let one = s.call("export_component_map", &json!({"limit":1}))?;
    assert_eq!(one["componentCount"], 2);
    assert_eq!(one["components"].as_array().unwrap().len(), 1);
    assert_eq!(one["components"][0]["id"], first);
    assert_eq!(one["nextOffset"], 1);
    let two = s.call("export_component_map", &json!({"limit":1,"offset":one["nextOffset"]}))?;
    assert_eq!(two["components"][0]["id"], last);
    assert_eq!(two["screenCount"], 1);
    assert_eq!(two["screens"], json!([]));
    assert!(two.get("nextOffset").is_none());
    assert!(s.call("export_component_map", &json!({"limit":0})).is_err());
    Ok(())
}

#[test]
fn component_map_suggests_only_visible_bound_solid_colors() -> Result<()> {
    let mut s = session();
    let theme = s.call("create_collection", &json!({"name":"Theme","modes":["Light"]}))?["id"].take();
    let tint = s.call("create_variable", &json!({"collection":theme,"name":"Tint","type":"COLOR","value":"#334455"}))?["id"].take();
    make(&mut s, json!({"type":"COMPONENT","children":[
        {"type":"RECTANGLE","name":"사용","fills":[{"type":"SOLID","variable":tint}]},
        {"type":"RECTANGLE","name":"고정","fills":"#334455"},
        {"type":"RECTANGLE","name":"숨김","fills":[{"type":"SOLID","variable":tint,"visible":false}]},
        {"type":"TEXT","name":"빈칸","characters":""}
    ]}))?;
    let map = s.call("export_component_map", &json!({}))?;
    assert_eq!(map["components"][0]["propCandidates"], json!(["color:사용"]));
    Ok(())
}
