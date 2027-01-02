use super::tests::session;
use crate::{api::Session, text::Fonts};
use base64::{Engine as _, prelude::BASE64_STANDARD};
use serde_json::{Value, json};

const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

fn at(node: &Value) -> [f64; 4] {
    ["x", "y", "width", "height"].map(|key| node[key].as_f64().unwrap())
}

const WEB: &str = "<title>모바일</title><style>body{margin:0}#hero{width:50vw;height:50vh;background:#001122}
    @media (max-height:850px) and (orientation:portrait){#hero{background:#aabbcc}}</style>
    <div id=hero><h1>확인</h1></div><script>throw 1</script>";

fn web(s: &mut Session, mut args: Value) -> Value {
    args["html"] = WEB.into();
    args["url"] = "https://example.test/intro?discard=test#fragment".into();
    let out = s.call("import_web_page", &args).unwrap();
    let id = &out["id"];
    assert!(id.is_string());
    let layer = s.call("get_node", &json!({"id":id, "depth":5})).unwrap();
    assert_eq!(out["url"], layer["webPage"]["url"]);
    assert_eq!(out["height"], layer["height"]);
    assert!(layer.to_string().contains("확인"));
    assert!(!layer.to_string().contains("discard") && !layer.to_string().contains("throw 1"));
    layer
}

#[test]
fn a_web_page_keeps_its_source_and_window_as_editable_layers() {
    let mut s = session();
    let parent = s.call("create_node", &json!({"type":"FRAME","width":1000,"height":1000})).unwrap()["id"].take();
    let frame = web(&mut s, json!({"width":390,"height":844,"parent":parent,"x":10,"y":20}));
    let id = &frame["id"];
    assert_eq!(frame["name"], "모바일");
    assert_eq!(at(&frame), [10.0, 20.0, 390.0, 844.0]);
    assert_eq!(frame["clipsContent"], true);
    assert_eq!(frame["webPage"], json!({"url":"https://example.test/intro","viewport":{"width":390,"height":844}}));
    assert_eq!(s.call("get_node", &json!({"id":parent,"depth":1})).unwrap()["children"][0]["id"], *id);
    let hero = &frame["children"][0];
    assert_eq!(at(hero)[2..], [195.0, 422.0]);
    assert_eq!(hero["fills"][0]["color"], "#AABBCC");
    s.call("undo", &json!({})).unwrap();
    assert!(s.call("get_node", &json!({"id":id})).is_err());
    s.call("redo", &json!({})).unwrap();
    s.call("update_node", &json!({"id":hero["id"],"set":{"name":"교정"}})).unwrap();
    let mut saved = super::tests_round::reopened(&mut s);
    let back = saved.call("get_node", &json!({"id":id,"depth":1})).unwrap();
    assert_eq!(back["webPage"], frame["webPage"]);
    assert_eq!(back["children"][0]["name"], "교정");
    assert_eq!(at(&back), at(&frame));
}

#[test]
fn a_web_page_covers_the_content_below_the_fold_and_leaves_room_for_the_next_page() {
    let mut s = session();
    let default = web(&mut s, json!({}));
    assert_eq!(at(&default), [0.0,0.0,1440.0,900.0]);
    assert_eq!(at(&default["children"][0])[2..], [720.0,450.0]);
    assert_eq!(default["children"][0]["fills"][0]["color"], "#001122");
    let out = s.call("import_web_page", &json!({"html":"<body style='margin:0'><div style='height:1100px'>글</div></body>",
        "url":"http://localhost:4000/","name":"긴 글","height":844,"width":390})).unwrap();
    let next = s.call("get_node", &json!({"id":out["id"]})).unwrap();
    assert!(at(&next)[0] >= 1440.0);
    assert_eq!(next["height"], 1100);
    assert_eq!(next["webPage"]["viewport"]["height"], 844);
    assert_eq!(next["name"], "긴 글");
    assert_eq!(laid_out("<div id=old style='height:50vh'></div>")("old")[3], 450.0);
}

#[test]
fn minified_media_conditions_and_viewport_lengths_agree() {
    let html = "<style>body{margin:0}#hero{height:50vh;width:50vmin;background:#353a47;padding:32px}
        @media(max-width:500px) and (max-height:850px){#hero{background:#18564d}}
        @MEDIA(min-height:880px) and (orientation:landscape){#hero{width:25vmax}}</style><div id=hero>첫 화면</div>";
    for (width, height, hero, color) in [(390, 844, [259.0, 486.0], "#18564D"), (1440, 900, [424.0, 514.0], "#353A47")] {
        let mut s = session();
        let made = s.call("import_web_page", &json!({"url":"https://example.test/", "html":html, "width":width, "height":height})).unwrap();
        let frame = s.call("get_node", &json!({"id":made["id"], "depth":1})).unwrap();
        let section = &frame["children"][0];
        assert_eq!(section["fills"][0]["color"], color);
        assert_eq!(at(section)[2..], hero);
    }
}

#[test]
fn a_web_page_is_read_with_its_sheets_and_pictures() {
    let mut s = session();
    let html = "<link rel=stylesheet href='css/a.css'><style>/* @import 'no.css'; */</style><div id=box>x</div><img src='/p.png'><img src='https://cdn.test/far.png'>";
    let mut args = json!({"html": html, "url": "http://localhost:3000/app/page?q=1"});
    let needs = |s: &mut Session, args: &Value| s.call("find_web_files", args).unwrap()["files"].clone();
    assert_eq!(needs(&mut s, &args), json!(["http://localhost:3000/app/css/a.css", "http://localhost:3000/p.png", "https://cdn.test/far.png"]));
    args["files"] = json!([{"url": "http://localhost:3000/app/css/a.css", "type": "text/css", "text": "@import 'b.css';#box{width:70px;height:30px;background:#123456 url(../bg.png)}"}]);
    assert_eq!(needs(&mut s, &args), json!(["http://localhost:3000/app/bg.png", "http://localhost:3000/app/css/b.css", "http://localhost:3000/p.png", "https://cdn.test/far.png"]));
    for (url, kind, key, value) in [("app/css/b.css", "text/css", "text", "#box{color:red}"), ("app/bg.png", "image/png", "data", PNG), ("p.png", "image/png", "data", PNG)] {
        let file = json!({"url": format!("http://localhost:3000/{url}"), "type": kind, (key): value});
        args["files"].as_array_mut().unwrap().push(file);
    }
    assert_eq!(needs(&mut s, &args), json!(["https://cdn.test/far.png"]));
    assert_eq!(s.ed.doc.undo_depth(), 0);
    let out = s.call("import_web_page", &args).unwrap();
    let frame = s.call("get_node", &json!({"id": out["id"], "depth": 5})).unwrap();
    assert_eq!(frame["webPage"]["url"], "http://localhost:3000/app/page");
    assert!(frame.to_string().contains("#FF0000") && frame.to_string().matches("\"IMAGE\"").count() == 2, "{frame}");
    args["files"] = json!([{"url": "a", "type": "image/png", "data": "*"}]);
    assert!(s.call("import_web_page", &args).unwrap_err().contains("base64"));
    args["files"] = json!([{"url": "a"}]);
    assert!(s.call("import_web_page", &args).unwrap_err().contains("its type"));
}

#[test]
fn a_saved_archive_brings_its_own_address() {
    let page = "From: <Saved by Blink>\r\nSnapshot-Content-Location: https://a.test/x?secret=1\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related;\r\n\ttype=\"text/html\";\r\n\tboundary=\"--b\"\r\n\r\n----b\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: quoted-printable\r\nContent-Location: https://a.test/x?secret=1\r\n\r\n<link rel=3Dstylesheet href=3Da.css><p>=EA=B8=80</p>\r\n----b\r\nContent-Type: text/css\r\nContent-Location: https://a.test/a.css\r\n\r\np{color:#00ff00}\r\n----b--\r\n";
    let mut s = session();
    let out = s.call("import_web_page", &json!({"html": page, "width": 390})).unwrap();
    let frame = s.call("get_node", &json!({"id": out["id"], "depth": 5})).unwrap();
    assert_eq!((&frame["webPage"]["url"], &frame["width"]), (&json!("https://a.test/x"), &json!(390)));
    assert!(frame.to_string().contains("글") && frame.to_string().contains("#00FF00") && !frame.to_string().contains("secret"), "{frame}");
    let out = s.call("import_web_page", &json!({"html": page, "url": "https://b.test/shown"})).unwrap();
    assert_eq!(out["url"], "https://b.test/shown");
    let out = s.call("import_web_page", &json!({"html": page.replace("https://a.test", "file:///C:/a")})).unwrap();
    let frame = s.call("get_node", &json!({"id": out["id"], "depth": 5})).unwrap();
    assert!(out["url"].is_null() && frame.get("webPage").is_none() && frame.to_string().contains("#00FF00"), "{frame}");
}

#[test]
fn an_invalid_web_page_never_changes_the_document() {
    let mut s = session();
    let original = s.call("get_document", &json!({})).unwrap();
    for bad in [
        json!({"width":239}), json!({"height":4321}), json!({"width":7681}), json!({"height":0}),
        json!({"height":844.25}), json!({"html":""}), json!({"html":"<script>alert(1)</script>"}),
        json!({"url":"https://"}), json!({"url":"https://example.test:bad/"}), json!({"url":"https://reader:secret@example.test"}),
        json!({"url":"data:text/html,bad"}), json!({"url":"file:///tmp/a"}), json!({"url":"javascript:alert(1)"}),
        json!({"url":"https://bad host/"}), json!({"url":"https://example.test\\@bad/"}), json!({"parent":"9:99"}),
    ] {
        let mut args = json!({"html":WEB, "url":"https://example.test/"});
        args.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        let error = s.call("import_web_page", &args).unwrap_err();
        assert!(!error.contains("secret"), "{error}");
        assert_eq!(s.call("get_document", &json!({})).unwrap(), original, "{bad}");
    }
}

#[test]
fn a_diagram_becomes_one_frame_where_it_is_put() {
    let mut s = session();
    let out = s.call("import_file", &json!({"text": "flowchart LR\n a[One] --> b[Two]", "name": "Plan", "x": 40, "y": 60})).unwrap();
    let frame = s.call("get_node", &json!({"id": out["ids"][0], "depth": 1})).unwrap();
    assert_eq!((&frame["name"], &frame["type"], &frame["x"], &frame["y"]), (&json!("Plan"), &json!("FRAME"), &json!(40), &json!(60)));
    assert_eq!((frame["children"].as_array().unwrap().len(), out["ids"].as_array().unwrap().len()), (3, 1));
    let whole = at(&frame);
    assert!(frame["children"].as_array().unwrap().iter().map(at).all(|[x, y, w, h]| x >= -0.1 && y >= -0.1 && x + w <= whole[2] + 0.1 && y + h <= whole[3] + 0.1), "{frame}");
    s.call("undo", &json!({})).unwrap();
    assert!(s.call("get_node", &json!({"id": out["ids"][0]})).is_err());
}

#[test]
fn a_design_keeps_its_pages_components_and_pictures() {
    let picture = json!({"type": "image", "url": format!("data:image/png;base64,{PNG}"), "mode": "fill"});
    let button = json!({"type": "frame", "id": "b", "name": "Button", "reusable": true, "width": 80, "height": 20, "children": [
        {"type": "text", "id": "w", "name": "Words", "content": "Hi", "fontSize": 12}]});
    let use_ = json!({"type": "ref", "id": "u", "name": "Use", "ref": "b", "x": 100, "y": 5});
    let photo = json!({"type": "rectangle", "id": "p", "name": "Photo", "width": 10, "height": 10, "y": 50, "fill": picture});
    let file = json!({"version": "2.0", "children": [button, use_, photo]}).to_string();
    let mut s = session();
    let out = s.call("import_file", &json!({"data": BASE64_STANDARD.encode(&file), "pages": true})).unwrap();
    assert_eq!((&out["skipped"], out["pages"].as_array().unwrap().len()), (&json!({}), 2));
    let document = s.call("get_document", &json!({})).unwrap();
    let pages = document["pages"].as_array().unwrap();
    // The page that was still empty is the first.
    assert_eq!(pages.iter().map(|p| p["id"].clone()).collect::<Vec<_>>(), out["pages"].as_array().unwrap()[..].to_vec());
    let page = s.call("get_node", &json!({"id": pages[0]["id"], "depth": 1})).unwrap();
    let named = |name: &str| page["children"].as_array().unwrap().iter().find(|n| n["name"] == name).unwrap().clone();
    assert_eq!((&named("Use")["type"], &named("Photo")["type"]), (&json!("INSTANCE"), &json!("RECTANGLE")));
    let photo = s.call("get_node", &json!({"id": named("Photo")["id"]})).unwrap();
    assert!(s.ed.origin.image(photo["fills"][0]["image"].as_str().unwrap()).is_some());
    s.ed.doc.verify().unwrap();
}

#[test]
fn unknown_files_are_refused_and_change_nothing() {
    let mut s = session();
    for (args, why) in [
        (json!({"text": "gantt\n title Plan"}), "not supported"),
        (json!({"data": "@@"}), "not base64"),
        (json!({"data": BASE64_STANDARD.encode([0xff, 0xfe, 0, 1])}), "not known"),
        (json!({"text": "flowchart LR"}), "nothing to show"),
        (json!({}), "data"),
    ] {
        let error = s.call("import_file", &args).unwrap_err();
        assert!(error.contains(why), "{args}: {error}");
    }
    assert_eq!(s.ed.doc.undo_depth(), 0);
}

#[test]
fn layers_are_placed_by_the_sides_around_them() {
    let mut s = session();
    let badge = json!({"type": "FRAME", "name": "badge", "width": 20, "height": 10, "inset": [4, 6, null, null], "ref": "badge"});
    let shade = json!({"type": "RECTANGLE", "name": "shade", "inset": [0, 0, 0, 0], "ref": "shade"});
    let middle = json!({"type": "RECTANGLE", "name": "middle", "width": 10, "height": 10, "inset": [{"share": 0.5}, null, null, {"share": 0.5}], "shift": [-0.5, -0.5], "ref": "middle"});
    let text = json!({"type": "FRAME", "name": "content", "width": 100, "height": 50, "fills": []});
    let card = s.call("create_node", &json!({"type": "FRAME", "layoutMode": "VERTICAL", "padding": 10, "children": [text, shade, badge, middle]})).unwrap();
    let mut get = |name: &str| s.call("get_node", &json!({"id": card["refs"][name]})).unwrap();
    assert_eq!(at(&get("badge")), [94.0, 4.0, 20.0, 10.0]);
    assert_eq!((at(&get("shade")), &get("shade")["constraints"]["horizontal"]), ([0.0, 0.0, 120.0, 70.0], &json!("STRETCH")));
    assert_eq!((at(&get("middle")), &get("middle")["constraints"]["vertical"]), ([55.0, 30.0, 10.0, 10.0], &json!("CENTER")));
    assert_eq!(get("badge")["constraints"]["horizontal"], "MAX");
    assert!(s.call("create_node", &json!({"type": "FRAME", "inset": [1, 2]})).is_err());
}

#[test]
fn an_svg_can_be_a_layer_of_a_tree() {
    let mut s = session();
    let svg = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' width='24' height='24'><path d='M0 0h24v24z'/></svg>";
    let icon = json!({"type": "SVG", "name": "icon", "svg": svg, "width": 48, "height": 48, "ref": "icon"});
    let out = s.call("create_node", &json!({"type": "FRAME", "layoutMode": "HORIZONTAL", "children": [icon]})).unwrap();
    let icon = s.call("get_node", &json!({"id": out["refs"]["icon"], "depth": 1})).unwrap();
    assert_eq!((&icon["name"], &icon["width"], &icon["children"][0]["width"]), (&json!("icon"), &json!(48), &json!(48)));
}

#[test]
fn the_ends_of_a_line_have_their_own_signs() {
    let mut s = session();
    let points = json!([{"x": 0, "y": 0, "strokeCap": "CIRCLE_FILLED"}, {"x": 50, "y": 0}, {"x": 90, "y": 0, "strokeCap": "ARROW_LINES"}]);
    let net = json!({"vertices": points, "segments": [{"start": 0, "end": 1}, {"start": 1, "end": 2}]});
    let line = s.call("create_node", &json!({"type": "VECTOR", "strokes": "#000000", "vectorNetwork": net})).unwrap();
    let caps = |s: &mut super::Session| {
        let shown = s.call("get_vector", &json!({"id": line["id"]})).unwrap();
        shown["vertices"].as_array().unwrap().iter().map(|v| v["strokeCap"].as_str().unwrap_or("").to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(caps(&mut s), ["CIRCLE_FILLED", "", "ARROW_LINES"]);
    // What was read can be given back, and equal ends share a style.
    let mut shown = s.call("get_vector", &json!({"id": line["id"]})).unwrap();
    shown["vertices"][1]["strokeCap"] = json!("ARROW_LINES");
    s.call("update_node", &json!({"id": line["id"], "set": {"vectorNetwork": {"vertices": shown["vertices"], "segments": shown["segments"]}}})).unwrap();
    assert_eq!(caps(&mut s), ["CIRCLE_FILLED", "ARROW_LINES", "ARROW_LINES"]);
    let shown = s.call("get_vector", &json!({"id": line["id"]})).unwrap();
    assert_eq!(shown["vertices"][1]["style"], shown["vertices"][2]["style"]);
}

/// Position in the page and size of every layer of a page 800 pixels wide, by name.
fn laid_out(html: &str) -> impl Fn(&str) -> [f64; 4] + use<> {
    let mut s = session();
    let out = s.call("import_file", &json!({"text": html, "width": 800, "x": 0, "y": 0})).unwrap();
    let root = s.call("get_node", &json!({"id": out["ids"][0], "depth": 20})).unwrap();
    let mut found = Vec::new();
    let mut open = vec![([0.0, 0.0], root)];
    while let Some(([left, top], node)) = open.pop() {
        let [x, y, w, h] = at(&node);
        let place = [left + x, top + y];
        for child in node["children"].as_array().into_iter().flatten() {
            open.push((place, child.clone()));
        }
        found.push((node["name"].as_str().unwrap().to_owned(), [place[0], place[1], w, h]));
    }
    move |name| found.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no {name}: {found:?}")).1
}

#[test]
fn boxes_of_a_page_take_the_size_of_their_content() {
    let get = laid_out("<head><meta charset=utf-8><style>body{margin:0;font:16px/20px Inter}.wrap{max-width:400px;margin:0 auto}.row{display:flex;gap:10px}
        .btn{display:inline-block;padding:10px 20px}.grid{display:grid;grid-template-columns:3fr 1fr}td{padding:5px}input{flex:1}</style></head>
        <div class=wrap><div class=row><a class=btn id=start>Get started now</a><div id=tall>a<br>b<br>c<br>d</div></div>
        <div class=grid><div id=long>one<br>two</div><div id=short style='border-top:1px solid'>one</div></div>
        <table id=table><tr id=tr><td>1<td>2</table><form class=row><input id=in><button id=send>Send</button></form></div>");
    assert_eq!(get("wrap")[0..3], [200.0, 0.0, 400.0]);
    let start = get("start");
    // One line of words, as high as its neighbour.
    assert!(start[2] > 140.0 && start[2] < 170.0 && start[3] == 80.0, "{start:?}");
    assert_eq!((get("one two")[2], get("one two")[3], get("short")[2], get("short")[3]), (300.0, 40.0, 100.0, 40.0));
    assert_eq!(get("tr")[3], 30.0);
    let send = get("send");
    assert!(send[2] < 60.0 && send[3] < 30.0 && (send[0] + send[2] - 600.0).abs() < 0.1, "{send:?}");
}

#[test]
fn words_that_do_not_fit_beside_others_wrap() {
    let words = "word ".repeat(60);
    let get = laid_out(&format!("<style>body{{margin:0;font:16px/20px Inter}}</style><div id=row style='display:flex;gap:20px'><div id=icon style='width:40px;height:40px;flex-shrink:0'></div><div id=side><p id=p style='margin:0'>{words}</p></div></div>
        <div id=box style='position:relative;height:100px'><span id=chip style='position:absolute;right:10px;top:10px;padding:4px'>Two words</span></div>"));
    let side = get("side");
    assert!((side[0], side[2]) == (60.0, 740.0) && side[3] >= 60.0, "{side:?}");
    let chip = get("chip");
    assert!(chip[3] == 28.0 && (chip[0] + chip[2] - 790.0).abs() < 0.1, "{chip:?}");
}

#[test]
fn floats_stand_beside_the_rest_of_their_block() {
    let get = laid_out("<style>body{margin:0;font:16px/20px Inter}.menu{overflow:hidden;margin:0;padding:0;list-style:none;background:#eee}.menu li{float:left;width:80px;height:30px}.menu li.last{float:right}
        #side{float:left;width:200px;height:300px;background:#ddd}#main{margin-left:220px;background:#ccc}#foot{clear:both;height:10px}.tile{float:left;width:400px;height:40px;background:#bbb}h2{margin:0;font-size:20px;line-height:30px}p{margin:0}</style>
        <ul id=menu class=menu><li id=one>One</li><li id=two>Two</li><li id=three class=last>Three</li></ul>
        <h2 id=head><span>Title</span> <a id=more style='float:right;width:60px;height:30px'>More</a></h2>
        <div id=page><div id=side>s</div><div id=main><p id=words>The words of the page</p></div><div id=foot>f</div></div>
        <div id=tiles><div id=t1 class=tile>1</div><div id=t2 class=tile>2</div><div id=t3 class=tile>3</div><p id=below style='height:20px'>below</p></div>");
    assert_eq!([get("one")[0], get("two")[0], get("three")[0]], [0.0, 80.0, 720.0]);
    assert_eq!((get("menu")[3], get("more")[0], get("more")[1], get("head")[3]), (30.0, 740.0, 30.0, 30.0));
    assert_eq!((get("side")[1], get("main")[0], get("main")[1], get("main")[2]), (60.0, 220.0, 60.0, 580.0));
    assert_eq!(get("foot")[1], 360.0);
    assert_eq!((get("t2")[0], get("t2")[1], get("t3")[0], get("t3")[1]), (400.0, 370.0, 0.0, 410.0));
    assert_eq!(get("below")[1], 450.0);
}

#[test]
fn blocks_in_a_box_as_wide_as_its_words_do_not_break_them() {
    let get = laid_out("<style>body{margin:0;font:16px/20px Inter}a{display:block;padding:10px;background:#eee}</style>
        <div style='display:flex'><div id=side><a id=long>Documentation page</a><a id=short>One</a></div></div>
        <div id=head><a style='display:inline;padding:0;background:none'><img style='float:left;width:50px;height:50px'></a><div></div><div id=right style='float:right;width:90px;height:20px'>More</div><p id=beside style='margin:0'>words</p></div>");
    assert!(get("long")[2] > 140.0 && get("long")[3] == 40.0, "{:?}", get("long"));
    assert_eq!((get("side")[2], get("short")[2]), (get("long")[2], get("long")[2]));
    assert_eq!((get("right")[0], get("right")[1], get("head")[3]), (710.0, 80.0, 50.0));
    assert_eq!((get("words")[0], get("words")[1]), (50.0, 80.0));
}

#[test]
fn icons_are_made_by_name() {
    let mut s = session();
    let found = s.call("find_icons", &json!({"query": "heart", "limit": 2})).unwrap();
    assert_eq!(found["icons"][0], "heart");
    let made = s.call("create_node", &json!({"type": "ICON", "icon": "circle-alert", "color": "#FF0000", "iconStroke": 1, "width": 48})).unwrap();
    let icon = s.call("get_node", &json!({"id": made["id"], "depth": 3})).unwrap();
    assert_eq!((icon["name"].as_str(), icon["width"].as_f64(), icon["height"].as_f64()), (Some("circle-exclamation-point"), Some(48.0), Some(48.0)));
    let text = icon["children"].to_string();
    assert!(text.contains("#FF0000") && !text.contains("#000000"), "{text}");
    assert!(s.call("create_node", &json!({"type": "ICON", "icon": "nothing-like-it"})).unwrap_err().contains("find_icons"));
}

#[test]
fn parts_of_a_new_layer_grow_when_it_is_stretched() {
    let mut s = session();
    let icon = json!({"type": "ICON", "icon": "house", "width": 24, "height": 24, "layoutSizingHorizontal": "FILL", "layoutSizingVertical": "FILL"});
    let ends = json!({"horizontal": "MAX", "vertical": "MIN"});
    let dot = json!({"type": "ELLIPSE", "x": 10, "width": 10, "height": 10, "constraints": ends});
    let bar = json!({"type": "FRAME", "width": 20, "height": 10, "layoutSizingHorizontal": "FILL", "children": [dot]});
    for (inside, want) in [(icon, 3.0 * 2.0), (bar, 38.0)] {
        let frame = json!({"type": "FRAME", "layoutMode": "VERTICAL", "width": 48, "height": 48, "children": [inside]});
        let made = s.call("create_node", &frame).unwrap();
        let shown = s.call("get_node", &json!({"id": made["id"], "depth": 3})).unwrap();
        let outer = &shown["children"][0];
        assert_eq!(outer["width"], 48.0);
        assert!(outer["children"].as_array().unwrap().iter().any(|part| part["x"] == want), "{outer}");
    }
}

#[test]
fn a_changed_instance_in_a_component_is_arranged_in_its_uses() {
    let mut s = session();
    let label = json!({"type": "TEXT", "ref": "label", "characters": "Quite a long label"});
    let button = json!({"type": "COMPONENT", "ref": "button", "layoutMode": "HORIZONTAL", "width": 200, "height": 40,
        "primaryAxisAlignItems": "CENTER", "counterAxisAlignItems": "CENTER", "children": [label]});
    let used = json!({"type": "INSTANCE", "mainComponent": "$button", "overrides": [{"layer": "label", "set": {"characters": "Buy"}}]});
    let card = json!({"type": "COMPONENT", "ref": "card", "layoutMode": "VERTICAL", "children": [used]});
    let all = json!({"type": "FRAME", "width": 500, "height": 500, "children": [button, card, {"type": "INSTANCE", "mainComponent": "$card"}]});
    s.call("create_node", &all).unwrap();
    let found = s.call("query_nodes", &json!({"text": "Buy", "in": "document", "insideInstances": true, "full": true})).unwrap();
    let places: Vec<_> = found["nodes"].as_array().unwrap().iter().map(|n| (&n["x"], &n["width"])).collect();
    assert_eq!((places.len(), places[0]), (2, places[1]));
    assert!(places[0].0.as_f64().unwrap() > 80.0, "{places:?}");
}

#[test]
fn components_without_a_place_stand_in_rows_on_the_last_page() {
    let part = |id: &str| json!({"type": "frame", "id": id, "name": id, "reusable": true, "width": 900, "height": 50});
    let file = json!({"children": [{"type": "frame", "id": "f", "name": "Screen", "width": 10, "height": 10, "children": [part("a"), part("b"), part("c")]}]});
    let (mut s, _) = Session::from_file(file.to_string().as_bytes(), "file", Fonts::new(false)).unwrap();
    let info = s.call("get_document", &json!({})).unwrap();
    let names: Vec<_> = info["pages"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Page 1", "Components"]);
    let page = s.call("get_node", &json!({"id": info["pages"][1]["id"], "depth": 1})).unwrap();
    let places: Vec<_> = page["children"].as_array().unwrap().iter().map(|n| [n["x"].as_f64().unwrap(), n["y"].as_f64().unwrap()]).collect();
    assert_eq!(places, [[0.0, 0.0], [980.0, 0.0], [0.0, 130.0]]);
}
