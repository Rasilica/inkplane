use crate::api::{Session, session_for_tests};
use serde_json::{Value, json};

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn button(s: &mut Session) -> Value {
    let mut ids = Vec::new();
    for (tone, color) in [("기본", "#112233"), ("강조", "#445566")] {
        let part = call(s, "create_node", json!({
            "type":"COMPONENT", "name":format!("Tone={tone}"), "width":160, "height":48, "fills":color,
            "children":[{"type":"TEXT","name":"제목","ref":"label","characters":"확인"}]
        }));
        ids.push(part["id"].clone());
    }
    let set = call(s, "combine_variants", json!({"ids":ids}))["id"].take();
    call(s, "update_node", json!({"id":set,"set":{"name":"단추 \"전송\""}}));
    for id in ids {
        let label = call(s, "get_node", json!({"id":id,"depth":1}))["children"][0]["id"].take();
        call(s, "expose_property", json!({"id":label,"property":"characters","name":"Label"}));
    }
    set
}

fn stories(s: &mut Session, mut args: Value) -> String {
    args["format"] = "STORYBOOK".into();
    let out = call(s, "export_code", args);
    assert_eq!(out["pictures"], json!([]));
    out["code"].as_str().unwrap().into()
}

#[test]
fn code_exports_accept_the_last_layer_and_reject_partial_output() {
    let mut s = session_for_tests();
    let mut children = vec![json!({"type":"RECTANGLE","width":5,"height":5}); super::MOST - 2];
    children.push(json!({"type":"TEXT","characters":"마지막 항목"}));
    let id = call(&mut s, "create_node", json!({"type":"FRAME","children":children}))["id"].take();
    let html = s.code(&json!({"id":id})).unwrap().text;
    assert!(html.contains("마지막 항목"), "lost a layer at the exact limit");
    call(&mut s, "create_node", json!({"type":"RECTANGLE","parent":id}));
    for format in ["HTML", "REACT", "STORYBOOK"] {
        let result = s.code(&json!({"id":id, "format":format}));
        assert!(result.is_err_and(|e| e.contains("5000 layers")), "silent truncation for {format}");
    }
    let ids = vec![id; super::MOST + 1];
    assert!(s.code(&json!({"ids":ids, "format":"CSS"})).is_err_and(|e| e.contains("5000 layers")));
}

#[test]
fn story_titles_can_be_punctuation_only_or_shared_by_several_layers() {
    let mut s = session_for_tests();
    let mut seen = std::collections::BTreeSet::new();
    for name in ["!!!", "---", "/", "단추", "단추", "  "] {
        let id = call(&mut s, "create_node", json!({"type":"COMPONENT","name":name}))["id"].take();
        let text = stories(&mut s, json!({"id":id}));
        let meta = text.lines().find_map(|line| line.strip_prefix("  id: ")).expect("safe CSF id");
        let title = if name.trim().is_empty() { "Selection" } else { name };
        assert!(text.contains(&format!("title: {},", json!(title))));
        assert!(meta.starts_with("\"inkplane-") && seen.insert(meta.to_owned()), "{meta}");
    }
}

#[test]
fn stories_expose_the_visible_variants_with_their_own_styles() {
    let mut s = session_for_tests();
    let id = button(&mut s);
    let before = call(&mut s, "get_document", json!({}));
    let code = stories(&mut s, json!({"id":id}));
    assert_eq!(code, stories(&mut s, json!({"id":id})));
    assert_eq!(code.matches("export const ").count(), 2);
    for part in ["export default {", r#"단추 \"전송\""#, "argTypes", r#""Tone":"기본""#, r#""Tone":"강조""#, "#112233", "#445566", "확인"] {
        assert!(code.contains(part), "missing {part} in {code}");
    }
    assert_eq!(call(&mut s, "get_document", json!({})), before);
    let tw = stories(&mut s, json!({"id":id,"styles":"TAILWIND"}));
    assert!(tw.contains("[font-family:'Inter',_sans-serif]"));
    assert!(!tw.contains("<style") && !tw.contains("https://") && tw.contains("className="));
    let node = call(&mut s, "get_node", json!({"id":id,"depth":1}))["children"][1]["id"].take();
    call(&mut s, "update_node", json!({"id":node,"set":{"visible":false}}));
    let rest = stories(&mut s, json!({"id":id}));
    assert_eq!(rest.matches("export const ").count(), 1);
    assert!(!rest.contains("#445566"));
}

#[test]
fn stories_bind_exposed_instance_values_to_a_team_component() {
    let mut s = session_for_tests();
    let id = button(&mut s);
    let props = json!({"from":"@team/ui","name":"Button","props":{"Tone":"tone","Label":"children"}});
    let mapped = stories(&mut s, json!({"id":id,"component":props}));
    assert!(mapped.contains(r#"import { Button as Component } from "@team/ui""#), "{mapped}");
    assert_eq!(mapped.matches("export const ").count(), 2);
    assert!(mapped.contains(r#""tone":"기본""#) && mapped.contains(r#""tone":"강조""#));
    assert!(!mapped.contains("<style") && !mapped.contains("#112233"));
    let instance = call(&mut s, "create_instance", json!({"component":id,"set":{"componentProperties":{"Tone":"강조","Label":"보내기"}}}))["id"].take();
    let code = stories(&mut s, json!({"id":instance,"component":props}));
    assert!(code.contains(r#""children":"보내기""#) && code.contains(r#""tone":"강조""#), "{code}");
}

#[test]
fn stories_embed_icons_handle_duplicate_names_and_skip_hidden_layers() {
    let mut s = session_for_tests();
    assert!(s.call("export_code", &json!({"format":"STORYBOOK"})).is_err());
    let mut ids = vec![];
    for name in ["1 / 안녕", "1 / 안녕", "hidden"] {
        ids.push(call(&mut s, "create_node", json!({"type":"COMPONENT","name":name,"visible":name!="hidden",
            "children":[{"type":"STAR","width":24,"height":24,"fills":"#FFCC00"}]}))["id"].take());
    }
    let code = stories(&mut s, json!({}));
    assert_eq!(code.matches("export const ").count(), 2);
    assert!(code.contains("data:image/svg+xml;base64,") && !code.contains(r#""hidden""#));
    assert!(code.contains(r#""1 / 안녕 (2)""#));
    let selected = stories(&mut s, json!({"ids":[ids[1],ids[0]]}));
    assert_eq!(selected.matches("export const ").count(), 2);
    assert!(s.call("export_code", &json!({"id":ids[2],"format":"STORYBOOK"})).is_err());
    assert!(s.call("export_code", &json!({"id":ids[1],"format":"REACT"})).unwrap()["code"].as_str().unwrap().contains("export function "));
}

#[test]
fn story_bindings_cannot_inject_imports_or_silently_lose_props() {
    let mut s = session_for_tests();
    let id = button(&mut s);
    for component in [
        json!({"from":"./x","name":"Button } from 'x'; doBad()"}),
        json!({"from":"https://example.invalid/a","name":"Button"}),
        json!({"from":"./Button","name":"Button","props":{"Tone":"tone","Label":"tone"}}),
        json!({"from":"./Button","name":"Button","props":{"Tone":"__proto__"}}),
        json!({"from":"./Button","name":"Button","props":{"Undefined":"value"}}),
        json!({"from":"./Button","name":"Button","prop":{"Tone":"tone"}}),
        json!({"from":"","name":"Button"}),
    ] {
        assert!(s.call("export_code", &json!({"id":id,"format":"STORYBOOK","component":component})).is_err(), "{component}");
    }
    assert!(s.call("export_code", &json!({"id":id,"format":"HTML","component":{"from":"./Card","name":"Card"}})).is_err());
}

#[test]
fn stories_of_a_project_with_a_typed_preview_and_of_a_vue_component() {
    let mut s = session_for_tests();
    let id = button(&mut s);
    let code = stories(&mut s, json!({"id":id,"preview":"#.storybook/preview"}));
    assert!(code.contains("import preview from \"#.storybook/preview\"\n\nconst meta = preview.meta({\n  title: "), "{code}");
    assert!(code.contains("\n})\n\nexport const Story1 = meta.story({ name: ") && code.trim_end().ends_with("})") && !code.contains("export default"), "{code}");
    let bound = stories(&mut s, json!({"id":id,"component":{"from":"./Button.vue","name":"default"}}));
    assert!(bound.starts_with("import Component from \"./Button.vue\"") && !bound.contains("React"), "{bound}");
    assert!(s.call("export_code", &json!({"id":id,"preview":"a"})).unwrap_err().contains("STORYBOOK"));
}
