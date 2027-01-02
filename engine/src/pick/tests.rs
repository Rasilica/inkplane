use super::*;
use crate::api::{self, Session};
use serde_json::json;

fn session() -> Session {
    Session::blank(crate::text::Fonts::new(false))
}

fn names(s: &mut Session, ids: Vec<Id>) -> Vec<String> {
    ids.iter().map(|id| s.ed.scene.node(&s.ed.doc, *id).unwrap().name.to_string()).collect()
}

fn at(s: &mut Session, x: f64, y: f64) -> Vec<String> {
    let page = s.page;
    let ids = path_at(&mut s.ed, page, Point::new(x, y), 2.0);
    names(s, ids)
}

#[test]
fn a_click_finds_what_is_seen_there() {
    let mut s = session();
    let made = s
        .call(
            "create_node",
            &json!({"type": "FRAME", "name": "screen", "width": 200, "height": 200, "children": [
                {"type": "RECTANGLE", "name": "back", "width": 100, "height": 100},
                {"type": "GROUP", "name": "pair", "children": [
                    {"type": "ELLIPSE", "name": "ball", "x": 50, "y": 50, "width": 100, "height": 100},
                    {"type": "RECTANGLE", "name": "far", "x": 180, "y": 180, "width": 100, "height": 100}
                ]},
                {"type": "LINE", "name": "line", "x": 10, "y": 120, "width": 30},
                {"type": "RECTANGLE", "name": "locked", "locked": true, "x": 0, "y": 0, "width": 20, "height": 20},
            ]}),
        )
        .unwrap();
    assert_eq!(at(&mut s, 100.0, 100.0), ["screen", "pair", "ball"]);
    // The corner of the ellipse's box is outside the ellipse.
    assert_eq!(at(&mut s, 53.0, 53.0), ["screen", "back"]);
    assert_eq!(at(&mut s, 20.0, 121.5), ["screen", "line"]);
    assert_eq!(at(&mut s, 5.0, 5.0), ["screen", "back"]);
    assert_eq!(at(&mut s, 160.0, 160.0), ["screen"]);
    assert_eq!(at(&mut s, 250.0, 250.0), Vec::<String>::new(), "clipped by the frame");
    assert_eq!(at(&mut s, 500.0, 5.0), Vec::<String>::new());

    let page = s.page;
    let take = |s: &mut Session, area: Rect| {
        let ids = inside(&mut s.ed, page, area);
        names(s, ids)
    };
    assert_eq!(take(&mut s, Rect::new(-10.0, -10.0, 300.0, 300.0)), ["screen"]);
    assert_eq!(take(&mut s, Rect::new(5.0, 30.0, 45.0, 130.0)), ["back", "line"]);

    let instance = s.call("create_component", &json!({"id": made["id"]})).unwrap();
    let copy = s.call("create_instance", &json!({"component": instance["ids"][0], "x": 1000})).unwrap();
    let path = path_at(&mut s.ed, page, Point::new(1100.0, 100.0), 2.0);
    assert_eq!(names(&mut s, path.clone()), ["screen", "pair", "ball"]);
    assert_eq!(api::show(&s.ed.scene, path[0]), copy["id"].as_str().unwrap());
}

#[test]
fn a_moving_box_snaps_to_edges_centers_and_equal_gaps() {
    let mut s = session();
    let mut ids = Vec::new();
    for (x, y) in [(0, 0), (150, 0), (600, 300)] {
        ids.push(s.call("create_node", &json!({"type": "RECTANGLE", "x": x, "y": y})).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap());
    }
    let page = s.page;
    let snapper = Snapper::new(&mut s.ed, page, &ids[2..], Rect::new(-1000.0, -1000.0, 1000.0, 1000.0), [true; 2]);
    let all = [true; 4];
    let snap = snapper.snap(Rect::new(603.0, 98.0, 703.0, 198.0), 5.0, all);
    assert_eq!(snap.by, [0.0, 2.0]);
    assert!(snap.lines.iter().any(|l| !l.vertical && l.at == 100.0 && l.from == 0.0 && l.to == 703.0));
    // Third in the row: the gap of 50 repeats.
    let snap = snapper.snap(Rect::new(298.0, 1.0, 398.0, 101.0), 5.0, all);
    assert_eq!(snap.by, [2.0, -1.0]);
    assert_eq!(snap.lines.iter().filter(|l| l.gap).count(), 2);
    // Resizing by the right edge leaves the others alone.
    let snap = snapper.snap(Rect::new(20.0, 200.0, 148.0, 260.0), 5.0, [false, true, false, false]);
    assert_eq!(snap.by, [2.0, 0.0]);
    assert_eq!(snapper.snap(Rect::new(420.0, 520.0, 440.0, 540.0), 5.0, all), Snap::default());
}

#[test]
fn borders_glass_masks_and_turned_shapes_answer_where_they_show() {
    let mut s = api::session_for_tests();
    let mut make = |args| s.call("create_node", &args).unwrap()["id"].clone();
    make(json!({"type": "FRAME", "name": "screen", "width": 400, "height": 400, "children": [
        {"type": "RECTANGLE", "name": "paper", "width": 400, "height": 400},
        {"type": "FRAME", "name": "ring", "x": 20, "y": 20, "width": 100, "height": 100, "fills": null, "strokes": "#000000", "strokeWeight": 6},
        {"type": "FRAME", "name": "glass", "x": 200, "y": 20, "width": 100, "height": 100, "fills": null, "effects": [{"type": "GLASS", "radius": 4}]},
        {"type": "TEXT", "name": "word", "x": 20, "y": 200, "characters": "wide words"},
    ]}));
    assert_eq!(at(&mut s, 23.0, 60.0), ["screen", "ring"]);
    assert_eq!(at(&mut s, 60.0, 60.0), ["screen", "paper"]);
    assert_eq!(at(&mut s, 250.0, 60.0), ["screen", "glass"]);
    assert_eq!(at(&mut s, 22.0, 205.0), ["screen", "word"]);

    let mut make = |args| s.call("create_node", &args).unwrap()["id"].clone();
    let ids = [json!({"type": "ELLIPSE", "name": "hole", "x": 500, "width": 100, "height": 100}), json!({"type": "RECTANGLE", "name": "photo", "x": 500, "width": 200, "height": 100})].map(&mut make);
    make(json!({"type": "RECTANGLE", "name": "tilted", "x": 500, "y": 300, "width": 100, "height": 100, "rotation": 45}));
    s.call("mask", &json!({"ids": ids})).unwrap();
    assert_eq!(at(&mut s, 550.0, 50.0).last().unwrap(), "photo");
    assert!(at(&mut s, 650.0, 50.0).is_empty(), "the mask hides this part");

    let page = s.page;
    let mut within = |area: [f64; 4]| {
        let ids = inside(&mut s.ed, page, Rect::new(area[0], area[1], area[2], area[3]));
        names(&mut s, ids)
    };
    assert!(within([480.0, 280.0, 500.0, 300.0]).is_empty(), "only the box around the turned square is here");
    assert_eq!(within([540.0, 340.0, 545.0, 345.0]), ["tilted"], "wholly inside it");
    assert_eq!(within([470.0, 340.0, 490.0, 360.0]), ["tilted"], "across its corner");
}
