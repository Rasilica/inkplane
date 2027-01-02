//! Exercise import through the public session, including project save and reopen.
use inkplane_engine::{
    api::Session,
    fig::{self, Contents},
    text::Fonts,
};
use serde_json::{Value, json};
use std::{
    io::{Cursor, Write},
    sync::Arc,
};

fn fixture() -> Value {
    json!({
        "v":"5.12.0", "nm":"이동 시험", "fr":30, "ip":0, "op":60, "w":160, "h":90,
        "layers":[{"ind":1, "ty":1, "nm":"파랑", "sw":20, "sh":12, "sc":"#3366FF", "ip":0, "op":60,
            "ks":{"a":{"k":[0,0,0]},"s":{"k":[100,100,100]},"o":{"k":100},"r":{"k":0},
                "p":{"a":1,"k":[{"t":0,"s":[10,20,0],"e":[70,20,0],
                  "o":{"x":0.333333,"y":0.333333},"i":{"x":0.666667,"y":0.666667}},{"t":30,"s":[70,20,0]}]}}}]
    })
}

fn movement(s: &mut Session, id: &Value) -> Value {
    let motion = |s: &mut Session, time: f64| s.call("get_motion", &json!({"id":id,"time":time})).unwrap();
    let first = motion(s, 0.);
    assert_eq!(first["duration"].as_f64(), Some(2.0));
    assert_eq!(first["layers"][0]["name"], "파랑");
    let x = |v: &Value| v["layers"][0]["values"]["x"].as_f64().unwrap();
    for (time, delta) in [(0.5, 30.), (1., 60.), (1.9, 60.)] {
        let now = motion(s, time);
        assert!((x(&now) - x(&first) - delta).abs() < 0.02, "{time}: {now}");
    }
    first["layers"][0]["id"].clone()
}

#[test]
fn lottie_motion_survives_edit_and_project_reopen() {
    let mut s = Session::blank(Fonts::new(false));
    let out = s.import(fixture().to_string().as_bytes(), &json!({"pages":false})).unwrap();
    assert_eq!(out["skipped"], json!({}));
    let frame = &out["ids"][0];
    let layer = movement(&mut s, frame);
    s.call("update_node", &json!({"id":frame,"set":{"name":"편집한 장면"}})).unwrap();
    let mut bytes = Vec::new();
    s.ed.origin.save(&mut s.ed.doc, None, Contents::Everything, &mut bytes).unwrap();
    let mut saved = Session::new(fig::open(Arc::new(bytes)).unwrap(), Fonts::new(false));
    assert_eq!(saved.call("get_node", &json!({"id":frame})).unwrap()["name"], "편집한 장면");
    assert_eq!(movement(&mut saved, frame), layer);
}

#[test]
fn lottie_archives_import_as_separate_frames_and_undo_once() {
    for prefix in ["animations", "a"] {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let mut put = |path: &str, data: &Value| {
            zip.start_file(path, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data.to_string().as_bytes()).unwrap();
        };
        put("manifest.json", &json!({"animations":[{"id":"one"},{"id":"two"}]}));
        for id in ["one", "two"] {
            put(&format!("{prefix}/{id}.json"), &fixture());
        }
        let mut s = Session::blank(Fonts::new(false));
        let ids = s.import(&zip.finish().unwrap().into_inner(), &json!({"pages":false})).unwrap()["ids"].clone();
        assert_eq!(ids.as_array().unwrap().len(), 2);
        for id in ids.as_array().unwrap() {
            movement(&mut s, id);
        }
        s.call("undo", &json!({})).unwrap();
        for id in ids.as_array().unwrap() {
            assert!(s.call("get_node", &json!({"id":id})).is_err());
        }
    }
}

#[test]
fn invalid_animation_preserves_the_drawing_and_undo_history() {
    let mut s = Session::blank(Fonts::new(false));
    let original = s.call("create_node", &json!({"type":"RECTANGLE","name":"유지"})).unwrap();
    let query = json!({"id":original["id"]});
    for key in ["fr", "op", "w", "h"] {
        let mut input = fixture();
        input[key] = json!(0);
        assert!(s.import(input.to_string().as_bytes(), &json!({})).is_err());
    }
    assert!(s.import(b"{", &json!({})).is_err());
    assert_eq!(s.call("get_node", &query).unwrap()["name"], "유지");
    s.call("undo", &json!({})).unwrap();
    assert!(s.call("get_node", &query).is_err());
}

#[test]
fn lottie_keeps_a_mask_a_gradient_and_editable_korean_text() {
    use inkplane_engine::import::lottie;
    fn visit<'a>(layers: &'a [Value], out: &mut Vec<&'a Value>) {
        for layer in layers {
            out.push(layer);
            if let Some(children) = layer["children"].as_array() {
                visit(children, out);
            }
        }
    }
    let mut file = fixture();
    let handles = [[0, 0]; 4];
    let path = json!({"c":true, "v":[[0,0],[12,0],[12,12],[0,12]], "i":handles, "o":handles});
    file["layers"][0]["masksProperties"] = json!([{"mode":"a", "pt":{"k":path}, "o":{"k":100}}]);
    let layers = file["layers"].as_array_mut().unwrap();
    layers.push(json!({"ind":2, "ty":4, "nm":"색상", "ks":{}, "shapes":[
        {"ty":"rc", "s":{"k":[64,24]}, "p":{"k":[32,12]}, "r":{"k":4}},
        {"ty":"gf", "t":1, "s":{"k":[0,0]}, "e":{"k":[64,0]}, "o":{"k":100},
            "g":{"p":2,"k":{"k":[0,1,0,0,1,0,0,1,0,1,1,0.5]}}}
    ]}));
    layers.push(json!({"ind":3, "ty":5, "nm":"제목", "ks":{}, "t":{"d":{"k":[
        {"s":{"t":"첫 줄\r둘째 줄", "s":14, "lh":20, "fc":[0,0,0], "sz":[140,60]}, "t":0}
    ]}}}));
    let bytes = file.to_string();
    let drawing = lottie::read(bytes.as_bytes()).unwrap();
    let mut all = Vec::new();
    visit(&drawing.pages[0].1, &mut all);
    assert!(all.iter().any(|n| n["isMask"] == true && n["maskType"] == "ALPHA"));
    assert!(all.iter().any(|n| n["fills"][0]["type"] == "GRADIENT_LINEAR"));
    assert!(all.iter().any(|n| n["characters"] == "첫 줄\n둘째 줄"));
    let mut s = Session::blank(Fonts::new(false));
    s.import(bytes.as_bytes(), &json!({})).unwrap();
    let id = s.call("query_nodes", &json!({"type":"TEXT"})).unwrap()["nodes"][0]["id"].clone();
    s.call("set_text", &json!({"id":id, "text":"수정한 제목"})).unwrap();
    assert_eq!(s.call("get_node", &json!({"id":id})).unwrap()["characters"], "수정한 제목");
}
