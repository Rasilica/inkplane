use crate::api::{Session, session_for_tests, tests_round::reopened};
use serde_json::{Value, json};

const TEXT: &str = r#"# 결제 화면

A **bold** start with `code`, a [link](https://a.kr) and ~~old~~ words.\
Second line.

## Rules

- one
- two **strong**
  - deeper
    1. first
    2. second
- [x] done
- [ ] open

3. three
4. four

> [!WARNING]
> Careful with *this*.
>
> - and that

> plain quote

```rust
fn main() {
    println!("```");
}
```

| Name | Size | Note |
| :-- | --: | --- |
| `a\|b` | 12 | one<br>two |
| **c** | 3 |  |

---

![from afar](https://a.kr/x.png)

<details>
<summary>more</summary>
</details>

- item

  ```sh
  ls
  ```
"#;

fn text_of(s: &mut Session, id: &Value) -> String {
    s.call("get_markdown", &json!({"id": id})).unwrap()["markdown"].as_str().unwrap().to_owned()
}

fn children(s: &mut Session, id: &Value) -> Vec<Value> {
    s.call("get_node", &json!({"id": id, "depth": 1})).unwrap()["children"].as_array().unwrap().clone()
}

#[test]
fn a_spec_gives_back_the_text_it_was_made_from() {
    let mut s = session_for_tests();
    let out = s.call("create_spec", &json!({"markdown": TEXT, "x": 40})).unwrap();
    // A fence with fewer marks than its text would end too early.
    let wanted = TEXT.replace("```rust", "````rust").replace("}\n```", "}\n````");
    assert_eq!(text_of(&mut s, &out["id"]), wanted);
    let layers = children(&mut s, &out["id"]);
    let kinds: Vec<_> = layers.iter().map(|c| c["block"]["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["heading", "text", "heading", "list", "list", "quote", "quote", "code", "table", "rule", "raw", "raw", "raw"]);
    assert_eq!(layers[3]["characters"], "one\ntwo strong\ndeeper\nfirst\nsecond\n☑ done\n☐ open");
    assert_eq!((&layers[4]["block"]["start"], &layers[4]["characters"]), (&json!(3), &json!("3. three\n4. four")));
    // Everything is as wide as the column and nothing lies on top of the next.
    let frame = s.call("get_node", &json!({"id": out["id"]})).unwrap();
    assert_eq!((frame["name"].as_str(), frame["width"].as_f64()), (Some("결제 화면"), Some(720.0)));
    for pair in layers.windows(2) {
        assert_eq!(pair[0]["width"], 624, "{}", pair[0]["name"]);
        let (y, height) = (pair[0]["y"].as_f64().unwrap(), pair[0]["height"].as_f64().unwrap());
        assert!(height > 0.5 && pair[1]["y"].as_f64().unwrap() > y + height, "{}", pair[0]["name"]);
    }
    let mut again = reopened(&mut s);
    assert_eq!(text_of(&mut again, &out["id"]), wanted);
}

#[test]
fn words_changed_on_the_canvas_are_changed_in_the_text() {
    let mut s = session_for_tests();
    let id = s.call("create_spec", &json!({"markdown": "# Title\n\nfirst *one*\n\n- a\n- b\n"})).unwrap()["id"].clone();
    let layers = children(&mut s, &id);
    s.call("set_text", &json!({"id": layers[1]["id"], "start": 0, "end": 5, "text": "# 1st"})).unwrap();
    s.call("update_node", &json!({"id": layers[2]["id"], "set": {"characters": "a\nb\nc"}})).unwrap();
    s.call("create_node", &json!({"type": "TEXT", "parent": id, "characters": "loose words"})).unwrap();
    assert_eq!(text_of(&mut s, &id), "# Title\n\n\\# 1st *one*\n\n- a\n- b\n- c\n\nloose words\n");
}

#[test]
fn a_new_text_keeps_the_layers_of_what_it_leaves_as_it_was() {
    let mut s = session_for_tests();
    let id = s.call("create_spec", &json!({"markdown": "# Title\n\none\n\ntwo\n\nthree\n"})).unwrap()["id"].clone();
    let before = children(&mut s, &id);
    s.call("update_node", &json!({"id": before[2]["id"], "set": {"fills": "#FF0000"}})).unwrap();
    let drawing = s.call("create_node", &json!({"type": "ELLIPSE", "parent": id, "index": 2})).unwrap()["id"].clone();
    let out = s.call("set_spec", &json!({"id": id, "markdown": "# New title\n\nzero\n\ntwo\n\nhalf\n\nthree\n"})).unwrap();
    assert_eq!((&out["kept"], &out["made"]), (&json!(2), &json!(3)));
    let after = children(&mut s, &id);
    let ids: Vec<_> = after.iter().map(|c| c["id"].clone()).collect();
    let at = |id: &Value| ids.iter().position(|other| other == id).unwrap();
    assert_eq!((at(&before[2]["id"]), at(&before[3]["id"])), (3, 5));
    assert!(ids.contains(&drawing));
    assert_eq!(after[3]["fills"][0]["color"], "#FF0000");
    assert_eq!(text_of(&mut s, &id), "# New title\n\nzero\n\ntwo\n\nhalf\n\nthree\n");
    assert_eq!(s.call("get_node", &json!({"id": id})).unwrap()["name"], "New title");
    assert!(s.call("set_spec", &json!({"id": before[2]["id"], "markdown": "x"})).unwrap_err().contains("not a spec"));
}

#[test]
fn components_variables_and_pictures_stand_in_the_text() {
    let mut s = session_for_tests();
    let mut make = |state: &str| s.call("create_node", &json!({"type": "COMPONENT", "name": format!("State={state}"), "width": 80, "height": 30})).unwrap()["id"].clone();
    let (rest, hover) = (make("Rest"), make("Hover"));
    let set = s.call("combine_variants", &json!({"ids": [rest, hover]})).unwrap()["id"].clone();
    s.call("update_node", &json!({"id": set, "set": {"name": "Button"}})).unwrap();
    s.call("apply_design_tokens", &json!({"collection": "Colors", "tokens": {"primary": {"$type": "color", "$value": "#0055FF"}, "gap": {"$type": "number", "$value": 8}}})).unwrap();
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let text = format!("::instance{{component=\"Button\"}}\n\n::instance{{component=\"Button\" variant=\"State=Hover\"}}\n\n::tokens{{collection=\"Colors\"}}\n\n![dot](data:image/png;base64,{png})\n\n::instance{{component=\"None\"}}\n");
    let out = s.call("create_spec", &json!({"markdown": text})).unwrap();
    assert_eq!(out["missing"], json!(["::instance{component=\"None\"}"]));
    let layers = children(&mut s, &out["id"]);
    assert_eq!((&layers[1]["type"], &layers[1]["mainComponent"], &layers[3]["width"]), (&json!("INSTANCE"), &hover, &json!(1)));
    assert_eq!(s.call("get_markdown", &json!({"id": out["id"], "pictures": true})).unwrap()["markdown"], text);
    // Without the data a picture is named, and the name is enough to make it again.
    let short = text_of(&mut s, &out["id"]);
    assert!(short.contains("![dot](image:") && s.call("create_spec", &json!({"markdown": short})).is_ok());
    // The color follows its variable.
    s.call("set_variable", &json!({"id": "primary", "value": "#FF0000"})).unwrap();
    let rows = children(&mut s, &layers[2]["id"]);
    assert_eq!(children(&mut s, &rows[0]["id"])[0]["fills"][0]["color"], "#FF0000");
}

const DESIGN: &str = r##"---
version: alpha
name: Heritage # kept
colors:
  primary: "#1a1c1e"
  accent: "{colors.primary}"
typography:
  h1:
    fontFamily: Public Sans, sans-serif
    fontSize: 3rem
    fontWeight: 700
    lineHeight: 1.1
    letterSpacing: -0.02em
rounded:
  sm: 4px
spacing:
  md: 16px
components:
  button:
    backgroundColor: "{colors.accent}"
---

# Overview

Quiet and exact.
"##;

#[test]
fn a_design_file_becomes_variables_and_follows_them() {
    let mut s = session_for_tests();
    let out = s.call("import_file", &json!({"text": DESIGN})).unwrap();
    assert_eq!(out["tokens"], json!({"created": 5, "changed": 0, "unread": []}));
    let id = &out["ids"][0];
    assert_eq!(text_of(&mut s, id), DESIGN);
    let set = s.call("get_variables", &json!({})).unwrap()["collections"][0].clone();
    assert_eq!((&set["name"], &set["variables"][0]["name"]), (&json!("Heritage"), &json!("colors/primary")));
    let style = s.call("get_styles", &json!({})).unwrap();
    assert!(style.to_string().contains("typography/h1"), "{style}");
    // A new value is written, and what stays the same keeps its form and its notes.
    s.call("set_variable", &json!({"id": "colors/primary", "value": "#202020"})).unwrap();
    let text = text_of(&mut s, id);
    assert_eq!(text, DESIGN.replace("\"#1a1c1e\"", "\"#202020\""));
    // The other way round, through the text.
    let next = text.replace("4px", "6px").replace("  md: 16px", "  md: 16px\n  lg: 24px");
    let out = s.call("set_spec", &json!({"id": id, "markdown": next})).unwrap();
    assert_eq!((&out["tokens"], &out["made"]), (&json!({"created": 1, "changed": 1, "unread": []}), &json!(0)));
    assert_eq!(s.call("export_tokens", &json!({"format": "DESIGN_MD"})).unwrap()["markdown"], next);
    let mut again = reopened(&mut s);
    assert_eq!(text_of(&mut again, id), next);
}

#[test]
fn a_document_without_a_spec_has_a_design_file_too() {
    let mut s = session_for_tests();
    s.call("apply_design_tokens", &json!({"tokens": {"Brand": {"Main Blue": {"$type": "color", "$value": "#0055FF"}}, "Radius": {"L": {"$type": "number", "$value": 12}}, "z": {"$type": "number", "$value": 3}}})).unwrap();
    s.call("create_style", &json!({"type": "TEXT", "name": "Body/Large", "fontFamily": "Inter", "fontSize": 18, "lineHeight": 28})).unwrap();
    let out = s.call("export_tokens", &json!({"format": "DESIGN_MD", "name": "Shop"})).unwrap();
    let text = out["markdown"].as_str().unwrap();
    assert!(text.starts_with("---\nversion: alpha\nname: Shop\ncolors:\n  Brand-Main-Blue: \"#0055FF\"\ntypography:\n  Body-Large:\n    fontFamily: Inter\n    fontSize: 18px\n    fontWeight: 400\n    lineHeight: 28px\nrounded:\n  Radius-L: 12px\n---\n\n# Shop\n"), "{text}");
    assert_eq!(out["omitted"], 1);
    // Reading it again finds the same variables under their own names.
    let out = s.call("create_spec", &json!({"markdown": text.replace("12px", "10px")})).unwrap();
    assert_eq!(out["tokens"], json!({"created": 0, "changed": 1, "unread": []}));
    assert_eq!(s.call("get_variables", &json!({})).unwrap()["collections"][0]["variables"][1]["values"]["Default"], 10);
}

#[test]
fn any_design_can_be_read_as_markdown() {
    let mut s = session_for_tests();
    let id = s.call("create_node", &json!({"type": "FRAME", "name": "Screen", "width": 400, "height": 400, "children": [
        {"type": "TEXT", "characters": "a long plain text that says most of what there is", "x": 20, "y": 90, "fontSize": 14},
        {"type": "TEXT", "characters": "Settings", "x": 20, "y": 20, "fontSize": 28},
        {"type": "TEXT", "characters": "Right", "x": 200, "y": 60, "fontSize": 18},
        {"type": "TEXT", "characters": "Left", "x": 20, "y": 61, "fontSize": 18},
        {"type": "TEXT", "characters": "hidden", "x": 20, "y": 61, "visible": false},
        {"type": "STAR", "x": 20, "y": 200},
    ]})).unwrap()["id"].clone();
    let out = s.call("get_markdown", &json!({"id": id})).unwrap();
    assert_eq!(out, json!({"markdown": "# Settings\n\n## Left\n\n## Right\n\na long plain text that says most of what there is\n", "omitted": 1}));
}

#[test]
fn files_are_told_apart_and_mistakes_leave_nothing_behind() {
    let mut s = session_for_tests();
    let count = s.ed.doc.len();
    assert!(s.call("import_file", &json!({"text": "---\ncolors:\n  a: [1\n---\nx"})).unwrap_err().contains("front matter"));
    assert_eq!(s.ed.doc.len(), count);
    assert_eq!(s.call("import_file", &json!({"text": "graph the numbers of last year in a table"})).unwrap()["layers"], 1);
    assert!(s.call("import_file", &json!({"text": "graph TD\n a --> b"})).unwrap()["skipped"].is_object());
    // Front matter that is not a design may be anything.
    let odd = "---\n&anything: goes\n---\n\ntext\n";
    let id = s.call("create_spec", &json!({"markdown": odd})).unwrap()["id"].clone();
    assert_eq!(text_of(&mut s, &id), odd);
    let nested = format!("{}x", "> ".repeat(40));
    assert!(s.call("create_spec", &json!({"markdown": nested})).unwrap_err().contains("too deeply"));
}
