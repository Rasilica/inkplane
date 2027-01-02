use super::Session;
use crate::{doc::Result, text::Fonts};
use serde_json::{Value, json};

pub fn session() -> Session {
    let mut fonts = Fonts::new(false);
    fonts.add(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
    fonts.add(include_bytes!("../../assets/fonts/NotoSansKR.ttf").to_vec());
    Session::blank(fonts)
}

fn ok(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

fn card(s: &mut Session) -> Value {
    ok(
        s,
        "create_node",
        json!({
            "type": "FRAME", "name": "Card", "ref": "card", "layoutMode": "VERTICAL", "itemSpacing": 8, "padding": [16, 20, 16, 20],
            "fills": "#FFFFFF", "cornerRadius": 12,
            "children": [
                {"type": "TEXT", "ref": "title", "characters": "제목 Title", "fontSize": 20, "fontWeight": 700},
                {"type": "TEXT", "ref": "body", "characters": "본문입니다", "fontSize": 14, "fills": "#444444"},
            ],
        }),
    )
}

#[test]
fn a_tree_is_made_and_read_back() {
    let mut s = session();
    let made = card(&mut s);
    let card = ok(&mut s, "get_node", json!({"id": made["refs"]["card"], "depth": 1}));
    assert_eq!(card["layoutSizingHorizontal"], "HUG");
    assert_eq!(card["children"][0]["name"], "제목 Title");
    assert_eq!(card["children"][0]["fontStyle"], "Bold");
    assert_eq!(card["children"][1]["y"].as_f64(), Some(16.0 + card["children"][0]["height"].as_f64().unwrap() + 8.0));
    let title = made["refs"]["title"].clone();
    // Reading every property and writing it again changes nothing.
    for id in [&made["refs"]["card"], &title] {
        let version = s.ed.doc.version();
        let mut now = ok(&mut s, "get_node", json!({"id": id}));
        now.as_object_mut().unwrap().retain(|k, _| k != "childCount");
        ok(&mut s, "update_node", json!({"id": id, "set": now}));
        assert_eq!(s.ed.doc.version(), version, "{now}");
    }
    ok(&mut s, "update_node", json!({"id": title, "set": {"characters": "더 긴 제목으로 바꿉니다"}}));
    let wider = ok(&mut s, "get_node", json!({"id": made["refs"]["card"]}));
    assert!(wider["width"].as_f64() > card["width"].as_f64());
}

#[test]
fn mistakes_are_explained_and_change_nothing() {
    let mut s = session();
    let made = card(&mut s);
    let version = s.ed.doc.version();
    let title = made["refs"]["title"].as_str().unwrap().to_owned();
    for (name, args, part) in [
        ("paint_it", json!({}), "no command"),
        ("update_node", json!({"id": title}), "`set`"),
        ("update_node", json!({"id": title, "sett": {}, "set": {}}), "`sett`"),
        ("update_node", json!({"id": title, "set": {"colour": 1}}), "colour"),
        ("update_node", json!({"id": title, "set": {"opacity": 3}}), "between 0 and 1"),
        ("update_node", json!({"id": title, "set": {"itemSpacing": 3}}), "auto layout"),
        ("update_node", json!({"id": "9:9", "set": {}}), "does not exist"),
        ("update_node", json!({"id": title, "set": {"opacity": 0.5}, "expect": {"fontSize": 99}}), "read the layer again"),
        ("create_node", json!({"type": "BLOB"}), "RECTANGLE"),
        ("create_node", json!({"type": "GROUP"}), "children"),
        ("boolean", json!({"ids": [title], "operation": "MELT"}), "UNION"),
        ("delete_node", json!({"id": s.page.to_string()}), "at least one page"),
    ] {
        let error = s.call(name, &args).expect_err(name);
        assert!(error.contains(part), "{name}: {error}");
        assert_eq!(s.ed.doc.version(), version, "{name}");
    }
    s.ed.doc.verify().unwrap();
}

#[test]
fn a_transaction_applies_as_one_step_or_not_at_all() -> Result<()> {
    let mut s = session();
    let made = card(&mut s);
    let card = made["refs"]["card"].clone();
    let commands = json!([
        {"name": "create_node", "args": {"type": "FRAME", "parent": card, "name": "Button", "ref": "button", "layoutMode": "HORIZONTAL", "padding": 12, "fills": "#1144CC"}},
        {"name": "create_node", "args": {"type": "TEXT", "parent": "$button", "characters": "확인", "fontSize": 16, "fills": "#FFFFFF"}},
        {"name": "create_component", "args": {"id": "$button"}},
        {"name": "create_instance", "args": {"component": "$button", "parent": card, "ref": "copy"}},
        {"name": "update_node", "args": {"id": "$copy", "set": {"name": "Cancel", "opacity": 0.9}}},
    ]);
    let depth = s.ed.doc.undo_depth();
    let tried = s.call("apply_transaction", &json!({"commands": commands, "dryRun": true}))?;
    assert_eq!((tried["applied"].clone(), s.ed.doc.undo_depth()), (json!(false), depth));
    let done = s.call("apply_transaction", &json!({"commands": commands, "label": "Add buttons"}))?;
    assert_eq!((done["applied"].clone(), s.ed.doc.undo_depth()), (json!(true), depth + 1), "{done}");
    assert_eq!(done["created"].as_array().unwrap().len(), 3);
    let mut broken = commands.as_array().unwrap().clone();
    broken.push(json!({"name": "update_node", "args": {"id": "$nobody", "set": {}}}));
    let error = s.call("apply_transaction", &json!({"commands": broken})).unwrap_err();
    assert!(error.contains("command 6 (update_node)"), "{error}");
    assert_eq!(s.ed.doc.undo_depth(), depth + 1);
    s.call("undo", &json!({}))?;
    assert_eq!(s.ed.doc.children(s.page).len(), 1);
    s.ed.doc.verify()
}

#[test]
fn a_draft_stays_hidden_and_notices_other_changes() -> Result<()> {
    let mut s = session();
    let made = card(&mut s);
    let title = made["refs"]["title"].clone();
    let id = |v: Value| v["transaction"].clone();
    let first = id(s.call("begin_transaction", &json!({}))?);
    let second = id(s.call("begin_transaction", &json!({}))?);
    let third = id(s.call("begin_transaction", &json!({}))?);
    for (draft, size) in [(&first, 30), (&second, 40)] {
        s.call("update_node", &json!({"transaction": draft, "id": title, "set": {"fontSize": size}}))?;
    }
    s.call("create_node", &json!({"transaction": third, "type": "RECTANGLE", "name": "Other"}))?;
    assert_eq!(s.call("get_node", &json!({"id": title}))?["fontSize"], 20);
    assert_eq!(s.call("get_node", &json!({"id": title, "transaction": second}))?["fontSize"], 40);
    let changes = s.call("validate_changes", &json!({"transaction": first}))?;
    assert_eq!((changes["ok"].clone(), changes["created"].clone()), (json!(true), json!([])));
    s.call("apply_transaction", &json!({"transaction": first}))?;
    assert_eq!(s.call("get_node", &json!({"id": title}))?["fontSize"], 30);
    let error = s.call("apply_transaction", &json!({"transaction": second})).unwrap_err();
    assert!(error.contains("changed meanwhile"), "{error}");
    // A change elsewhere does not get in the way.
    s.call("apply_transaction", &json!({"transaction": third}))?;
    assert_eq!(s.ed.doc.children(s.page).len(), 2);
    assert!(s.call("rollback_transaction", &json!({"transaction": first})).is_err());
    s.ed.doc.verify()
}

#[test]
fn a_draft_cannot_leave_children_of_a_deleted_frame() -> Result<()> {
    for remove_in_draft in [false, true] {
        let mut s = session();
        let parent = s.call("create_node", &json!({"type": "FRAME"}))?["id"].clone();
        let draft = s.call("begin_transaction", &json!({}))?["transaction"].clone();
        let add = json!({"type": "RECTANGLE", "parent": parent, "width": 20, "height": 20});
        if remove_in_draft {
            s.call("delete_node", &json!({"id": parent, "transaction": draft}))?;
            s.call("create_node", &add)?;
        } else {
            let mut inside = add;
            inside["transaction"] = draft.clone();
            s.call("create_node", &inside)?;
            s.call("delete_node", &json!({"id": parent}))?;
        }
        let before = (s.ed.doc.version(), s.ed.doc.len(), s.ed.doc.undo_depth());
        let result = s.call("apply_transaction", &json!({"transaction": draft, "allowProblems": true}));
        assert!(result.is_err(), "remove_in_draft={remove_in_draft}: {result:?}");
        assert_eq!((s.ed.doc.version(), s.ed.doc.len(), s.ed.doc.undo_depth()), before);
        s.ed.doc.verify()?;
    }
    Ok(())
}

#[test]
fn a_draft_cannot_close_the_last_remaining_page() -> Result<()> {
    let mut s = session();
    let first = s.page.to_string();
    let second = s.call("create_page", &json!({"name": "Second"}))?["id"].clone();
    let draft = s.call("begin_transaction", &json!({}))?["transaction"].clone();
    s.call("delete_node", &json!({"transaction": draft, "id": second}))?;
    s.call("delete_node", &json!({"id": first}))?;
    assert!(s.call("apply_transaction", &json!({"transaction": draft, "allowProblems": true})).is_err());
    assert_eq!(s.ed.doc.pages().count(), 1);
    s.ed.doc.verify()
}

#[test]
fn validation_refuses_moves_that_would_form_a_cycle() -> Result<()> {
    let mut s = session();
    let a = s.call("create_node", &json!({"type": "FRAME"}))?["id"].clone();
    let b = s.call("create_node", &json!({"type": "FRAME"}))?["id"].clone();
    let draft = s.call("begin_transaction", &json!({}))?["transaction"].clone();
    s.call("move_node", &json!({"transaction": draft, "id": a, "parent": b}))?;
    s.call("move_node", &json!({"id": b, "parent": a}))?;
    let check = s.call("validate_changes", &json!({"transaction": draft}));
    assert!(check.is_err(), "{check:?}");
    assert!(s.call("apply_transaction", &json!({"transaction": draft, "allowProblems": true})).is_err());
    s.call("rollback_transaction", &json!({"transaction": draft}))?;
    s.ed.doc.verify()
}

#[test]
fn invalid_base_versions_do_not_commit_or_discard_a_draft() -> Result<()> {
    let mut s = session();
    let made = s.call("begin_transaction", &json!({}))?;
    let draft = &made["transaction"];
    s.call("create_node", &json!({"type": "RECTANGLE", "transaction": draft}))?;
    let before = s.ed.doc.version();
    for invalid in [json!(-1), json!(0.1), json!("0"), json!(false), json!(null), json!(before + 1)] {
        let result = s.call("apply_transaction", &json!({"transaction": draft, "baseVersion": invalid}));
        assert!(result.unwrap_err().contains("baseVersion"), "{invalid}");
        assert_eq!(s.ed.doc.version(), before);
    }
    assert_eq!(s.call("apply_transaction", &json!({"transaction": draft, "baseVersion": before}))?["applied"], true);
    s.ed.doc.verify()
}

#[test]
fn previewing_or_refusing_extra_commands_keeps_the_original_draft() -> Result<()> {
    for preview in [true, false] {
        let mut s = session();
        let rect = s.call("create_node", &json!({"type": "RECTANGLE", "width": 10}))?["id"].clone();
        let draft = s.call("begin_transaction", &json!({}))?["transaction"].clone();
        s.call("update_node", &json!({"transaction": draft, "id": rect, "set": {"width": 60}}))?;
        let commands = json!([{"name": "update_node", "args": {"id": rect, "set": {"width": 120}}}]);
        if preview {
            let out = s.call("apply_transaction", &json!({"transaction": draft, "commands": commands, "dryRun": true}))?;
            assert_eq!(out["applied"], false);
        } else {
            assert!(s.call("apply_transaction", &json!({"transaction": draft, "commands": commands, "baseVersion": 0})).is_err());
        }
        assert_eq!(s.call("get_node", &json!({"id": rect, "transaction": draft}))?["width"], 60);
        assert_eq!(s.call("apply_transaction", &json!({"transaction": draft, "commands": commands}))?["applied"], true);
        assert_eq!(s.call("get_node", &json!({"id": rect}))?["width"], 120);
        s.call("undo", &json!({}))?;
        assert_eq!(s.call("get_node", &json!({"id": rect}))?["width"], 10);
    }
    Ok(())
}

#[test]
fn a_null_draft_argument_cannot_redirect_an_edit_to_the_main_document() -> Result<()> {
    let mut s = session();
    let before = s.ed.doc.version();
    let draft = s.call("begin_transaction", &json!({}))?["transaction"].clone();
    s.call("create_node", &json!({"type": "RECTANGLE", "transaction": draft}))?;
    assert!(s.call("create_node", &json!({"type": "RECTANGLE", "transaction": null})).is_err());
    assert!(s.call("apply_transaction", &json!({"transaction": draft, "commands": null})).is_err());
    assert!(s.call("apply_transaction", &json!({"transaction": draft, "dryRun": null})).is_err());
    assert_eq!(s.ed.doc.version(), before);
    s.call("rollback_transaction", &json!({"transaction": draft}))?;
    Ok(())
}

#[test]
fn commands_must_not_ignore_a_draft_argument() -> Result<()> {
    let mut s = session();
    let rect = s.call("create_node", &json!({"type": "RECTANGLE", "name": "first"}))?["id"].clone();
    let draft = s.call("begin_transaction", &json!({}))?["transaction"].clone();
    let before = s.ed.doc.version();
    let nested = json!([{"name": "update_node", "args": {"id": rect, "set": {"name": "second"}, "transaction": draft}}]);
    assert!(s.call("apply_transaction", &json!({"commands": nested})).is_err());
    assert!(s.call("undo", &json!({"transaction": draft})).is_err());
    assert_eq!(s.ed.doc.version(), before);
    assert_eq!(s.call("get_node", &json!({"id": rect}))?["name"], "first");
    Ok(())
}

#[test]
fn a_rejected_command_does_not_erase_the_open_draft() -> Result<()> {
    let mut s = session();
    let draft = s.call("begin_transaction", &json!({}))?["transaction"].clone();
    let rect = s.call("create_node", &json!({"type": "RECTANGLE", "transaction": draft, "width": 60}))?["id"].clone();
    let commands = json!([
        {"name": "update_node", "args": {"id": rect, "set": {"width": 120}}},
        {"name": "delete_node", "args": {"id": "88:99"}}
    ]);
    assert!(s.call("apply_transaction", &json!({"transaction": draft, "commands": commands})).is_err());
    assert_eq!(s.call("get_node", &json!({"id": rect, "transaction": draft}))?["width"], 60);
    assert_eq!(s.call("apply_transaction", &json!({"transaction": draft}))?["applied"], true);
    assert_eq!(s.call("get_node", &json!({"id": rect}))?["width"], 60);
    s.ed.doc.verify()
}

#[test]
fn new_errors_keep_a_transaction_back() -> Result<()> {
    let mut s = session();
    let made = card(&mut s);
    let title = made["refs"]["title"].clone();
    let shrink = json!([{"name": "update_node", "args": {"id": title, "set": {"width": 20, "height": 10}}}]);
    let kept = s.call("apply_transaction", &json!({"commands": shrink}))?;
    assert_eq!((kept["applied"].clone(), kept["newProblems"][0]["check"].clone()), (json!(false), json!("text-cut")));
    let forced = s.call("apply_transaction", &json!({"commands": shrink, "allowProblems": true}))?;
    assert_eq!(forced["applied"], true);
    // The suggested fix works as it is.
    let found = s.call("inspect_design", &json!({"id": title}))?;
    let fix = found["problems"].as_array().unwrap().iter().find(|p| p["check"] == "text-cut").unwrap()["fix"].clone();
    s.call(fix["name"].as_str().unwrap(), &fix["args"])?;
    let left = s.call("inspect_design", &json!({"id": title, "checks": ["text-cut"]}))?;
    assert_eq!(left["total"], 0);
    let stale = s.call("apply_transaction", &json!({"commands": shrink, "baseVersion": 1}));
    assert!(stale.unwrap_err().contains("after version 1"));
    Ok(())
}

#[test]
fn a_gesture_becomes_one_step() -> Result<()> {
    let mut s = session();
    let made = s.call("create_node", &json!({"type": "RECTANGLE"}))?;
    let depth = s.ed.doc.undo_depth();
    s.begin_gesture();
    for x in 1..=20 {
        s.call("move_node", &json!({"id": id(&made), "by": [x, 0]}))?;
    }
    s.end_gesture(true);
    assert_eq!(s.ed.doc.undo_depth(), depth + 1);
    assert_eq!(s.call("get_node", &json!({"id": id(&made)}))?["x"], 20);
    s.begin_gesture();
    s.call("move_node", &json!({"id": id(&made), "by": [500, 0]}))?;
    s.end_gesture(false);
    assert_eq!(s.call("get_node", &json!({"id": id(&made)}))?["x"], 20);
    Ok(())
}

#[test]
fn text_ranges_are_styled_and_typed_into() -> Result<()> {
    let mut s = session();
    let text = s.call("create_node", &json!({"type": "TEXT", "characters": "가격 1,000원", "fontSize": 16}))?;
    let id = id(&text);
    s.call("set_text", &json!({"id": id, "start": 3, "end": 8, "style": {"fontWeight": 700, "fills": "#FF0000"}}))?;
    s.call("set_text", &json!({"id": id, "start": 8, "end": 8, "text": "0"}))?;
    let now = s.call("get_node", &json!({"id": id}))?;
    assert_eq!(now["characters"], "가격 1,0000원");
    assert_eq!(now["name"], "가격 1,0000원");
    assert_eq!((now["styledRanges"][0]["start"].clone(), now["styledRanges"][0]["end"].clone()), (json!(3), json!(9)));
    assert!(s.call("set_text", &json!({"id": id, "start": 0, "end": 2, "style": {"padding": 3}})).unwrap_err().contains("padding"));
    Ok(())
}

#[test]
fn a_line_height_in_percent_is_of_the_font_size() -> Result<()> {
    let mut s = session();
    let text = s.call("create_node", &json!({"type": "TEXT", "characters": "가나", "fontSize": 20, "lineHeight": "150%"}))?;
    let now = s.call("get_node", &json!({"id": id(&text)}))?;
    assert_eq!((now["height"].clone(), now["lineHeight"].clone()), (json!(30), json!("150%")));
    s.call("update_node", &json!({"id": id(&text), "set": {"lineHeight": "AUTO"}}))?;
    assert!(s.call("get_node", &json!({"id": id(&text)}))?["height"].as_f64() < Some(30.0));
    Ok(())
}

#[test]
fn layers_moved_together_keep_their_order() -> Result<()> {
    let mut s = session();
    let ids: Vec<String> = (0..5).map(|i| id(&s.call("create_node", &json!({"type": "RECTANGLE", "name": i.to_string()})).unwrap())).collect();
    let order = |s: &mut Session| -> String {
        let page = s.call("get_page", &json!({"depth": 1})).unwrap();
        page["children"].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap().to_owned()).collect()
    };
    for (moved, index, want) in [([0, 1], Some(3), "23401"), ([0, 1], Some(1), "20134"), ([3, 4], Some(0), "34201"), ([3, 2], None, "40132")] {
        let list = moved.map(|i| ids[i].clone());
        let mut args = json!({"ids": list, "index": index});
        if index.is_none() {
            args = json!({"ids": list, "parent": s.call("get_page", &json!({}))?["id"]});
        }
        s.call("move_node", &args)?;
        assert_eq!(order(&mut s), want, "{moved:?} {index:?}");
    }
    Ok(())
}

#[test]
fn queries_page_through_what_they_find() -> Result<()> {
    let mut s = session();
    for i in 0..5 {
        s.call("create_node", &json!({"type": "RECTANGLE", "name": format!("Tile {i}"), "fills": "#ABCDEF"}))?;
    }
    card(&mut s);
    let page = s.call("query_nodes", &json!({"type": "RECTANGLE", "name": "tile", "limit": 2, "offset": 1}))?;
    assert_eq!((page["total"].clone(), page["nodes"][0]["name"].clone(), page["nextOffset"].clone()), (json!(5), json!("Tile 1"), json!(3)));
    assert_eq!(s.call("query_nodes", &json!({"color": "#abcdef"}))?["total"], 5);
    assert_eq!(s.call("query_nodes", &json!({"text": "본문"}))?["total"], 1);
    assert_eq!(s.call("query_nodes", &json!({"type": ["TEXT", "FRAME"], "in": "document"}))?["total"], 3);
    Ok(())
}

#[test]
fn variables_and_styles_reach_the_layers_that_use_them() -> Result<()> {
    let mut s = session();
    let set = id(&s.call("create_collection", &json!({"name": "Theme", "modes": ["Light", "Dark"]}))?);
    let blue = id(&s.call("create_variable", &json!({"collection": set, "name": "blue", "type": "COLOR", "value": "#0000FF"}))?);
    let accent = id(&s.call(
        "create_variable",
        &json!({"collection": set, "name": "accent", "type": "COLOR", "values": {"Light": {"alias": "blue"}, "Dark": "#FFFF00"}}),
    )?);
    let made = s.call(
        "create_node",
        &json!({"type": "FRAME", "children": [{"type": "RECTANGLE", "ref": "box", "fills": [{"type": "SOLID", "variable": accent}]}]}),
    )?;
    let shown = |s: &mut Session| s.call("get_node", &json!({"id": made["refs"]["box"]})).unwrap()["fills"][0]["color"].clone();
    assert_eq!(shown(&mut s), "#0000FF");
    s.call("set_variable", &json!({"id": blue, "value": "#0011EE"}))?;
    assert_eq!(shown(&mut s), "#0011EE");
    let modes = s.call("get_variables", &json!({}))?;
    let dark = modes["collections"][0]["modes"][1]["id"].clone();
    s.call("update_node", &json!({"id": id(&made), "set": {"variableModes": {set.as_str(): dark}}}))?;
    assert_eq!(shown(&mut s), "#FFFF00");
    let looped = s.call("set_variable", &json!({"id": blue, "value": {"alias": "accent"}}));
    assert!(looped.unwrap_err().contains("itself"));

    let style = id(&s.call("create_style", &json!({"type": "TEXT", "name": "Heading", "fontSize": 32, "fontWeight": 700}))?);
    let text = id(&s.call("create_node", &json!({"type": "TEXT", "characters": "안녕", "textStyle": style}))?);
    assert_eq!(s.call("get_node", &json!({"id": text}))?["fontSize"], 32);
    s.call("update_node", &json!({"id": style, "set": {"fontSize": 40}}))?;
    assert_eq!(s.call("get_node", &json!({"id": text}))?["fontSize"], 40);
    Ok(())
}

#[test]
fn design_tokens_round_trip() -> Result<()> {
    let mut s = session();
    let light = json!({
        "color": {"$type": "color", "base": {"$value": "#101010"}, "text": {"$value": "{color.base}"}},
        "space": {"m": {"$type": "dimension", "$value": "1rem"}},
        "title": {"$type": "typography", "$value": {"fontFamily": ["Inter"], "fontSize": "24px", "fontWeight": 700, "lineHeight": 1.5}},
        "card": {"$type": "shadow", "$value": {"color": "#00000033", "offsetX": "0px", "offsetY": "4px", "blur": "12px", "spread": 0}},
    });
    let dark = json!({"color": {"$type": "color", "base": {"$value": "#EFEFEF"}, "text": {"$value": "{color.base}"}}});
    let done = s.call("apply_design_tokens", &json!({"collection": "Brand", "modes": {"Light": light, "Dark": dark}}))?;
    assert_eq!((done["variables"].clone(), done["styles"].clone()), (json!(5), json!(2)));
    let out = s.call("export_tokens", &json!({}))?;
    assert_eq!(out["Brand"]["Light"]["color"]["text"]["$value"], "{color.base}");
    assert_eq!(out["Brand"]["Light"]["space"]["m"]["$value"], 16);
    assert_eq!(out["Brand"]["Dark"]["color"]["base"]["$value"], "#EFEFEF");
    let css = s.call("export_tokens", &json!({"format": "CSS"}))?["css"].as_str().unwrap().to_owned();
    assert!(css.contains("--color-text: var(--color-base);") && css.contains("[data-theme=\"dark\"]"), "{css}");
    // Applying the same tokens again updates instead of adding.
    s.call("apply_design_tokens", &json!({"collection": "Brand", "modes": {"Light": light}}))?;
    assert_eq!(s.call("get_variables", &json!({}))?["collections"][0]["variables"].as_array().unwrap().len(), 3);
    assert_eq!(s.call("get_styles", &json!({}))?["styles"].as_array().unwrap().len(), 2);
    Ok(())
}

#[test]
fn variants_and_exposed_properties_work_from_an_instance() -> Result<()> {
    let mut s = session();
    let mut parts = Vec::new();
    for (name, color) in [("Button/Normal", "#1144CC"), ("Button/Hover", "#0033AA")] {
        let made = s.call(
            "create_node",
            &json!({"type": "COMPONENT", "name": name, "layoutMode": "HORIZONTAL", "padding": 8, "fills": color,
                "children": [{"type": "TEXT", "name": "label", "ref": "label", "characters": "OK"}]}),
        )?;
        parts.push((id(&made), made["refs"]["label"].as_str().unwrap().to_owned()));
    }
    let set = id(&s.call("combine_variants", &json!({"ids": [parts[0].0, parts[1].0]}))?);
    for (_, label) in &parts {
        s.call("expose_property", &json!({"id": label, "property": "characters", "name": "Label"}))?;
        assert_eq!(s.call("get_node", &json!({"id": label}))?["component"], json!(set), "whose properties the layer can follow");
    }
    s.call("set_variant", &json!({"id": parts[1].0, "values": {"Size": "Large"}}))?;
    let copy = id(&s.call("create_instance", &json!({"component": set, "set": {"componentProperties": {"Label": "보내기"}}}))?);
    let words = |s: &mut Session| s.call("get_node", &json!({"id": copy, "depth": 1})).unwrap()["children"][0]["characters"].clone();
    assert_eq!(words(&mut s), "보내기");
    s.call("update_node", &json!({"id": copy, "set": {"componentProperties": {"Property 1": "Hover"}}}))?;
    let now = s.call("get_node", &json!({"id": copy}))?;
    assert_eq!((now["mainComponent"].clone(), now["fills"][0]["color"].clone()), (json!(parts[1].0), json!("#0033AA")));
    assert_eq!(words(&mut s), "보내기");
    let inner = s.call("get_node", &json!({"id": copy, "depth": 1}))?["children"][0]["id"].clone();
    s.call("update_node", &json!({"id": inner, "set": {"fontSize": 30}}))?;
    assert_eq!(s.call("get_node", &json!({"id": inner}))?["fontSize"], 30);
    s.call("reset_instance", &json!({"id": inner}))?;
    assert_eq!(s.call("get_node", &json!({"id": inner}))?["fontSize"], 12);
    s.ed.doc.verify()
}

#[test]
fn a_new_text_keeps_the_styles_of_its_parts_in_any_order_of_properties() {
    let mut s = crate::api::session_for_tests();
    let part = json!([{"start": 5, "end": 9, "fontSize": 30}]);
    for given in [json!({"type": "TEXT", "characters": "Read this now", "fontSize": 14, "styledRanges": part}), json!({"styledRanges": part, "fontSize": 14, "characters": "Read this now", "type": "TEXT"})] {
        let id = s.call("create_node", &given).unwrap()["id"].clone();
        let node = s.call("get_node", &json!({"id": id})).unwrap();
        assert_eq!((&node["fontSize"], &node["styledRanges"]), (&json!(14), &json!([{"fontSize": 30, "start": 5, "end": 9}])));
        s.call("update_node", &json!({"id": id, "set": {"styledRanges": [{"start": 0, "end": 2, "fontSize": 9}], "characters": "Other"}})).unwrap();
        let node = s.call("get_node", &json!({"id": id})).unwrap();
        assert_eq!(node["styledRanges"], json!([{"fontSize": 9, "start": 0, "end": 2}]));
    }
}

#[test]
fn a_drag_can_be_cancelled_when_the_history_is_full() {
    let mut s = session();
    let id = ok(&mut s, "create_node", json!({"type": "RECTANGLE", "x": 0, "y": 0, "width": 10, "height": 10}))["id"].clone();
    for step in 0..520 {
        ok(&mut s, "update_node", json!({"id": id, "set": {"x": step}}));
    }
    let at = |s: &mut Session| ok(s, "get_node", json!({"id": id}))["x"].clone();
    let layer = s.ed.doc.pages().next().map(|p| s.ed.doc.children(p.id)[0]).unwrap();
    s.begin_gesture();
    for step in 1..5 {
        s.amend("Move", |tx| tx.nudge(&[layer], [step.into(), 0.0])).unwrap();
    }
    assert_eq!(at(&mut s), json!(523), "each step starts from where the drag began");
    s.end_gesture(false);
    assert_eq!(at(&mut s), json!(519));
}
