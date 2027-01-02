use super::{Code, Flavor};
use crate::api::{Session, session_for_tests};
use serde_json::{Value, json};

fn call(s: &mut Session, name: &str, args: Value) -> Value {
    s.call(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn code(s: &mut Session, id: &Value, more: Value) -> Code {
    let mut args = more;
    args["id"] = id.clone();
    s.code(&args).unwrap()
}

/// The declarations of one class.
fn rules(code: &str, class: &str) -> Vec<String> {
    let from = code.find(&format!("\n.{class} {{\n")).unwrap_or_else(|| panic!("no .{class} in\n{code}"));
    let body = &code[from..];
    let body = &body[body.find('{').unwrap() + 1..body.find("\n}").unwrap()];
    body.lines().map(|l| l.trim().trim_end_matches(';').to_owned()).filter(|l| !l.is_empty()).collect()
}

fn has(code: &str, class: &str, wanted: &[&str]) {
    let found = rules(code, class);
    for rule in wanted {
        assert!(found.iter().any(|r| r == rule), ".{class} has no `{rule}`: {found:#?}");
    }
}

#[test]
fn auto_layout_becomes_flex_and_grid() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({
        "type": "FRAME", "name": "Card", "width": 320, "layoutMode": "VERTICAL", "itemSpacing": 12, "padding": [16, 20, 16, 20],
        "fills": "#FFFFFF", "cornerRadius": 8,
        "children": [
            {"type": "TEXT", "name": "Title", "characters": "제목 <1>", "fontSize": 20, "layoutSizingHorizontal": "FILL"},
            {"type": "FRAME", "name": "Row", "layoutMode": "HORIZONTAL", "itemSpacing": 8, "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "HUG", "primaryAxisAlignItems": "SPACE_BETWEEN", "counterAxisAlignItems": "CENTER", "children": [
                {"type": "RECTANGLE", "name": "Wide", "height": 40, "fills": "#FF0000", "layoutSizingHorizontal": "FILL"},
                {"type": "RECTANGLE", "name": "Dot", "width": 24, "height": 24, "fills": "#00FF00"}]},
            {"type": "FRAME", "name": "Badge", "width": 30, "height": 30, "layoutPositioning": "ABSOLUTE", "x": 280, "y": 10, "constraints": {"horizontal": "MAX", "vertical": "MIN"}, "fills": "#0000FF"}],
    }));
    let html = code(&mut s, &made["id"], json!({})).text;
    has(&html, "card", &["display: flex", "flex-direction: column", "gap: 12px", "padding: 16px 20px", "width: 320px", "border-radius: 8px", "background: #ffffff"]);
    has(&html, "title", &["align-self: stretch", "font-size: 20px", "white-space: pre-wrap"]);
    has(&html, "row", &["justify-content: space-between", "align-items: center", "align-self: stretch"]);
    has(&html, "wide", &["flex: 1 1 0", "min-width: 0", "height: 40px"]);
    has(&html, "dot", &["width: 24px", "flex-shrink: 0"]);
    has(&html, "badge", &["position: absolute", "right: 10px", "top: 10px"]);
    assert!(html.contains(">제목 &lt;1&gt;</p>") && html.contains("<html lang=\"ko\">"));

    let inside = call(&mut s, "query_nodes", json!({"name": "Wide"}))["nodes"][0]["id"].clone();
    let css = code(&mut s, &inside, json!({"format": "CSS"})).text;
    assert!(css.starts_with(".wide {") && css.contains("flex: 1 1 0;") && css.matches('{').count() == 1, "{css}");

    let grid = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Grid", "width": 300, "height": 200, "layoutMode": "GRID", "children": [{"type": "RECTANGLE", "name": "Cell", "width": 20, "height": 20, "fills": "#111111"}]}));
    let html = code(&mut s, &grid["id"], json!({})).text;
    has(&html, "grid", &["display: grid", "grid-template-columns: minmax(0, 1fr) minmax(0, 1fr)"]);
}

#[test]
fn free_layers_hold_on_to_the_edges_of_their_frame() {
    let mut s = session_for_tests();
    let kid = |name: &str, h: &str, v: &str| json!({"type": "RECTANGLE", "name": name, "x": 20, "y": 30, "width": 60, "height": 40, "fills": "#333333", "constraints": {"horizontal": h, "vertical": v}});
    let mut turned = kid("Turned", "MAX", "MIN");
    turned["rotation"] = json!(30);
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Box", "width": 200, "height": 100, "clipsContent": true, "children": [
        kid("Middle", "CENTER", "CENTER"), kid("Wide", "STRETCH", "MAX"), kid("Part", "SCALE", "SCALE"), turned]}));
    let html = code(&mut s, &made["id"], json!({})).text;
    has(&html, "box", &["position: relative", "overflow: hidden", "width: 200px", "height: 100px"]);
    has(&html, "middle", &["left: calc(50% + -80px)", "top: calc(50% + -20px)", "width: 60px"]);
    has(&html, "wide", &["left: 20px", "right: 120px", "bottom: 30px", "height: 40px"]);
    assert!(!rules(&html, "wide").iter().any(|r| r.starts_with("width")));
    has(&html, "part", &["left: 10%", "width: 30%", "top: 30%", "height: 40%"]);
    let turned = rules(&html, "turned");
    assert!(turned.iter().any(|r| r.starts_with("transform: rotate(")) && turned.contains(&"transform-origin: 0 0".to_owned()), "{turned:?}");
}

#[test]
fn looks_become_css() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Look", "width": 200, "height": 100, "opacity": 0.5, "strokes": "#FF0000", "strokeWeight": 2, "strokeAlign": "INSIDE",
        "fills": [{"type": "SOLID", "color": "#FFFFFF"}, {"type": "GRADIENT_LINEAR", "angle": 0, "stops": [{"position": 0, "color": "#000000"}, {"position": 1, "color": "#FFFFFF80"}]}],
        "effects": [{"type": "DROP_SHADOW", "color": "#00000040", "offset": {"x": 0, "y": 4}, "radius": 12, "spread": 1}, {"type": "BACKGROUND_BLUR", "radius": 20}],
        "children": [{"type": "ELLIPSE", "name": "Round", "width": 10, "height": 10, "fills": "#123456"}]}));
    let html = code(&mut s, &made["id"], json!({})).text;
    has(&html, "look", &["opacity: 0.5", "outline: 2px solid #ff0000", "outline-offset: -2px", "box-shadow: 0 4px 12px 1px rgb(0 0 0 / 25.1%)", "backdrop-filter: blur(10px)"]);
    let background = rules(&html, "look").into_iter().find(|r| r.starts_with("background:")).unwrap();
    assert_eq!(background, "background: linear-gradient(90deg, #000000 0%, rgb(255 255 255 / 50.2%) 100%), #ffffff");
    has(&html, "round", &["border-radius: 50%", "background: #123456"]);
}

#[test]
fn shapes_become_pictures_in_the_place_of_the_layer() {
    let mut s = session_for_tests();
    let star = |x: i32| json!({"type": "STAR", "name": "Star", "x": x, "y": 10, "width": 20, "height": 20, "fills": "#FFCC00"});
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Rating", "width": 100, "height": 40, "children": [
        {"type": "GROUP", "name": "Icon", "children": [star(10), star(40)]}, {"type": "TEXT", "name": "Count", "characters": "2"}]}));
    let out = code(&mut s, &made["id"], json!({}));
    assert_eq!(out.pictures.len(), 1, "a group of shapes is one icon");
    assert_eq!(out.pictures[0].file, "images/icon.svg");
    assert!(out.text.contains("<img class=\"icon\" src=\"images/icon.svg\" alt=\"\">"), "{}", out.text);
    has(&out.text, "icon", &["left: 10px", "top: 10px", "width: 50px"]);
    let whole = code(&mut s, &made["id"], json!({"embed": true}));
    assert!(whole.pictures.is_empty() && whole.text.contains("src=\"data:image/svg+xml;base64,"));

    let line = call(&mut s, "create_node", json!({"type": "FRAME", "name": "List", "width": 100, "height": 40, "layoutMode": "VERTICAL", "children": [
        {"type": "LINE", "name": "Rule", "width": 100, "strokes": "#CCCCCC", "strokeWeight": 1, "layoutSizingHorizontal": "FILL"}]}));
    let html = code(&mut s, &line["id"], json!({})).text;
    has(&html, "rule", &["align-self: stretch", "height: 1px", "background: #cccccc", "margin: -1px 0 0"]);
}

#[test]
fn text_keeps_its_parts_lists_and_links() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "TEXT", "name": "Note", "characters": "Read {this} now", "fontSize": 16, "fills": "#111111",
        "styledRanges": [{"start": 5, "end": 11, "fontStyle": "Bold", "fills": "#FF0000", "hyperlink": "https://example.com/?a=1&b=2"}]}));
    let html = code(&mut s, &made["id"], json!({})).text;
    has(&html, "note-part", &["font-weight: 700", "color: #ff0000"]);
    assert!(html.contains("Read <a class=\"note-part\" href=\"https://example.com/?a=1&amp;b=2\">{this}</a> now</p>"), "{html}");
    let react = code(&mut s, &made["id"], json!({"format": "REACT"})).text;
    assert!(react.contains("export function Note() {") && react.contains("{\"Read \"}<a className=\"note-part\""), "{react}");
    assert!(react.contains(">{\"{this}\"}</a>{\" now\"}</p>"), "{react}");

    call(&mut s, "update_node", json!({"id": made["id"], "set": {"characters": "하나\n둘\n끝", "lists": [{"type": "UNORDERED"}, {"type": "UNORDERED"}, {"type": "NONE"}]}}));
    let html = code(&mut s, &made["id"], json!({})).text;
    let tags: String = html.lines().map(str::trim).filter(|l| l.starts_with("<ul") || l.starts_with("<li") || l.starts_with("</ul") || l.contains("끝")).map(|l| format!("{l}\n")).collect();
    assert_eq!(tags, "<ul class=\"note-list\">\n<li>하나</li>\n<li>둘</li>\n</ul>\n<p>끝</p>\n", "{html}");
    call(&mut s, "update_node", json!({"id": made["id"], "set": {"lists": [{"type": "NONE"}, {"type": "NONE", "indent": 2}]}}));
    assert_eq!(code(&mut s, &made["id"], json!({})).text.matches("margin-left: 3em").count(), 1);
}

#[test]
fn nothing_in_a_document_runs_or_leaves_its_place() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "TEXT", "name": "</style><script>x()</script>", "characters": "</p><script>alert(1)</script>", "fontFamily": "A\"</style><script>",
        "styledRanges": [{"start": 0, "end": 3, "hyperlink": "javascript:alert(1)"}]}));
    for format in ["HTML", "REACT"] {
        let text = code(&mut s, &made["id"], json!({"format": format})).text;
        // In JSX the characters are a string, which React writes as text.
        let text: String = text.split("{\"").enumerate().map(|(i, part)| if i == 0 { part } else { part.split_once("\"}").unwrap().1 }).collect();
        assert!(!text.contains("<script") && !text.contains("javascript:"), "{text}");
        assert_eq!(text.matches("</style").count(), usize::from(format == "HTML"), "{text}");
    }
}

#[test]
fn variables_and_pages_are_kept() {
    let mut s = session_for_tests();
    let set = call(&mut s, "create_collection", json!({"name": "Colors"}));
    let var = call(&mut s, "create_variable", json!({"collection": set["id"], "name": "Brand / Main", "type": "COLOR", "value": "#7B61FF"}));
    for x in [100, 400] {
        call(&mut s, "create_node", json!({"type": "RECTANGLE", "name": "Tile", "x": x, "y": 50, "width": 100, "height": 100, "fills": [{"type": "SOLID", "color": "#7B61FF", "variable": var["id"]}]}));
    }
    let page = s.code(&json!({"format": "HTML"})).unwrap();
    has(&page.text, "page-1", &["position: relative", "width: 400px", "height: 100px"]);
    has(&page.text, "tile", &["left: 0", "top: 0", "background: var(--brand-main, #7b61ff)"]);
    has(&page.text, "tile--2", &["left: 300px"]);
    let tokens = call(&mut s, "export_tokens", json!({"format": "CSS"}));
    assert!(tokens.to_string().contains("--brand-main:"), "both use the same name: {tokens}");
    let given = call(&mut s, "export_code", json!({"format": "REACT"}));
    assert!(given["code"].as_str().unwrap().contains("export function Page1()") && given["notes"] == json!([]));
    assert!(s.call("export_code", &json!({"format": "SVELTE"})).is_err());
}

#[test]
fn what_css_cannot_draw_is_said() {
    let mut s = session_for_tests();
    let diamond = json!([{"type": "GRADIENT_DIAMOND", "stops": [{"position": 0, "color": "#000000"}, {"position": 1, "color": "#FFFFFF"}]}]);
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Odd", "width": 50, "height": 50, "fills": diamond, "children": [
        {"type": "RECTANGLE", "name": "Leaf", "width": 20, "height": 20, "fills": diamond}, {"type": "TEXT", "characters": "a"}]}));
    let out = code(&mut s, &made["id"], json!({}));
    assert_eq!(out.notes, ["Odd: a fill CSS cannot draw is left out"]);
    assert_eq!(out.pictures.len(), 1, "a box with nothing inside can still be a picture");
    let args = json!({"id": made["id"], "format": "REACT"});
    let call = super::write(&mut s.ed, &mut crate::render::Renderer::default(), &[], Flavor::Html, false, false);
    assert!(call.is_err() && s.code(&args).is_ok());
}

#[test]
fn tailwind_font_tokens_are_the_same_in_the_source_and_the_dom() {
    let mut s = session_for_tests();
    for (family, token) in [
        ("Inter", "Inter"),
        ("한글 고딕", "한글_고딕"),
        ("O'Neil_A&B<>", r"O\'Neil\_A\000026B\00003c\00003e"),
    ] {
        let id = call(&mut s, "create_node", json!({"type":"TEXT","characters":"확인","fontFamily":family}))["id"].take();
        for format in ["HTML", "REACT"] {
            let text = code(&mut s, &id, json!({"format":format, "styles":"TAILWIND"})).text;
            assert!(text.contains(&format!("[font-family:'{token}',_sans-serif]")), "{format}: {text}");
        }
    }
}

#[test]
fn tailwind_classes_read_back_like_the_css() {
    let mut s = session_for_tests();
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Card", "width": 320, "height": 200, "layoutMode": "VERTICAL", "padding": [16, 13, 16, 13], "itemSpacing": 12,
        "cornerRadius": 8, "fills": ["#0F172A"], "children": [{"type": "TEXT", "characters": "Pro", "fontSize": 24, "fills": ["#0A1B2C"]}, {"type": "RECTANGLE", "name": "Bar", "width": 100, "height": 7, "fills": ["#22C55E"]}]}));
    let read = |s: &mut Session, styles: &str| {
        let text = code(s, &made["id"], json!({"styles": styles})).text;
        let drawing = crate::import::html::read(&text, 800.0).unwrap();
        let layers = crate::import::tests_drawio::all(&drawing.pages[0].1);
        let kept = ["width", "height", "padding", "itemSpacing", "fills", "fontSize", "cornerRadius"];
        (text, layers.iter().map(|l| kept.map(|k| l[k].clone())).collect::<Vec<_>>())
    };
    let (css, plain) = read(&mut s, "CSS");
    let (tailwind, classed) = read(&mut s, "TAILWIND");
    assert!(tailwind.contains("cdn.tailwindcss.com") && tailwind.contains("class=\"") && !tailwind.contains("\n."), "{tailwind}");
    assert_eq!(classed, plain, "{css}\n{tailwind}");
}

#[test]
fn controls_say_what_they_are() {
    let mut s = session_for_tests();
    let field = |kind: &str, more: Value| {
        let mut behaviour = json!({"kind": kind});
        behaviour.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({"type": "FRAME", "name": "Field", "width": 200, "height": 40, "layoutMode": "HORIZONTAL", "behaviour": behaviour, "children": [{"type": "TEXT", "characters": "a \"b\"", "fontSize": 14}]})
    };
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Form", "width": 300, "height": 300, "children": [
        field("TEXT_FIELD", json!({})), field("TEXT_FIELD", json!({"placeholder": "Password", "secret": true})), field("TEXT_AREA", json!({"placeholder": ""})),
        {"type": "FRAME", "name": "Volume", "width": 100, "height": 10, "behaviour": {"kind": "SLIDER", "max": 10, "value": 4, "disabled": true}}]}));
    let html = code(&mut s, &made["id"], json!({})).text;
    for part in [r#" type="text" placeholder="a &quot;b&quot;">"#, r#" type="password" value="a &quot;b&quot;" placeholder="Password">"#, r#" placeholder="">a &quot;b&quot;</textarea>"#,
        r#" role="slider" aria-valuemin="0" aria-valuemax="10" aria-valuenow="4" tabindex="0" aria-disabled="true">"#] {
        assert!(html.contains(part), "{part} in {html}");
    }
    let react = call(&mut s, "export_code", json!({"format": "REACT", "id": made["id"]}))["code"].as_str().unwrap().to_string();
    assert!(react.contains(r#"defaultValue="a &quot;b&quot;" placeholder="Password" />"#) && react.contains(r#"tabIndex="0""#), "{react}");
}

#[test]
fn a_vue_component_keeps_words_that_its_template_would_change() {
    let mut s = session_for_tests();
    let text = |name: &str, words: &str| json!({"type": "TEXT", "name": name, "characters": words});
    let made = call(&mut s, "create_node", json!({"type": "FRAME", "name": "Price card", "layoutMode": "VERTICAL", "fills": "#FFFFFF",
        "children": [text("a", "가격 & 할인"), text("b", "plain words"), text("c", "{{ total }} </p>"), text("d", "one\ntwo  three")]}));
    let vue = code(&mut s, &made["id"], json!({"format": "VUE"})).text;
    assert!(vue.starts_with("<template>\n  <div class=\"price-card\">") && vue.contains("</template>\n\n<style scoped>\n") && vue.ends_with("</style>\n"), "{vue}");
    for part in [">plain words<", r#">{{ "가격 \u0026 할인" }}<"#, r#">{{ "{{ total \u007d\u007d \u003c/p>" }}<"#, r#">{{ "one\ntwo  three" }}<"#] {
        assert!(vue.contains(part), "no {part} in {vue}");
    }
    assert!(!vue.contains("className"));
    let tailwind = code(&mut s, &made["id"], json!({"format": "VUE", "styles": "TAILWIND"})).text;
    assert!(tailwind.ends_with("</template>\n") && tailwind.contains(" class=\""), "{tailwind}");
}
