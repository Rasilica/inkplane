use super::Desk;
use crate::api::session_for_tests;
use serde_json::{Value, json};

fn ok(d: &mut Desk, name: &str, args: Value) -> Value {
    d.ask(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn make(d: &mut Desk, args: Value) -> Value {
    let made = ok(d, "create_node", args);
    let mut ids = made["refs"].clone();
    ids["id"] = made["id"].clone();
    ids
}

fn set(d: &mut Desk, id: &Value, set: Value) {
    ok(d, "update_node", json!({"id": id, "set": set}));
}

fn click(d: &mut Desk, at: [f64; 2]) -> Value {
    ok(d, "play_pointer", json!({"kind": "DOWN", "at": at}));
    ok(d, "play_pointer", json!({"kind": "UP", "at": at}))
}

/// Color of a pixel of the shown screen or overlay, at one pixel for each unit.
fn pixel(d: &mut Desk, layer: usize, t: f64, x: usize, y: usize) -> [u8; 4] {
    let picture = d.play_picture(layer, 1.0, t, None).unwrap();
    let at = (y * usize::from(picture.width()) + x) * 4;
    picture.data_as_u8_slice()[at..at + 4].try_into().unwrap()
}

fn screens(d: &mut Desk) -> [Value; 2] {
    let first = make(d, json!({"type": "FRAME", "name": "Home", "width": 200, "height": 100, "fills": "#FFFFFF", "isStartingPoint": true,
        "children": [{"type": "RECTANGLE", "name": "Box", "ref": "box", "x": 10, "y": 10, "width": 40, "height": 40, "fills": "#FF0000"}]}));
    let second = make(d, json!({"type": "FRAME", "name": "Next", "x": 400, "width": 200, "height": 100, "fills": "#FFFFFF",
        "children": [{"type": "RECTANGLE", "name": "Box", "ref": "box", "x": 110, "y": 10, "width": 40, "height": 40, "fills": "#0000FF"}]}));
    [first, second]
}

#[test]
fn a_click_opens_the_next_screen_and_back_returns() {
    let mut d = Desk::new(session_for_tests());
    let [first, second] = screens(&mut d);
    set(&mut d, &first["box"], json!({"reactions": [{"trigger": "ON_CLICK", "target": second["id"], "navigation": "NAVIGATE", "transition": "DISSOLVE", "duration": 0.2}]}));
    let version = ok(&mut d, "state", json!({}))["version"].clone();
    let now = ok(&mut d, "play", json!({}));
    assert_eq!(now["screen"]["name"], "Home");
    assert_eq!(click(&mut d, [150.0, 80.0])["change"], Value::Null);
    let now = click(&mut d, [20.0, 20.0]);
    assert_eq!((now["screen"]["name"].as_str(), now["change"]["transition"].as_str()), (Some("Next"), Some("DISSOLVE")));
    assert_eq!(now["canBack"], true);
    assert_eq!(ok(&mut d, "play_back", json!({}))["screen"]["name"], "Home");
    // Playing changes nothing in the document.
    assert_eq!(ok(&mut d, "state", json!({}))["version"], version);
}

#[test]
fn smart_animate_moves_and_recolors_what_has_the_same_name() {
    let mut d = Desk::new(session_for_tests());
    let [first, second] = screens(&mut d);
    make(&mut d, json!({"type": "RECTANGLE", "name": "Gone", "parent": first["id"], "x": 0, "y": 80, "width": 200, "height": 20, "fills": "#00FF00"}));
    set(&mut d, &first["id"], json!({"reactions": [{"target": second["id"], "transition": "SMART_ANIMATE", "duration": 0.3}]}));
    ok(&mut d, "play", json!({}));
    assert_eq!(pixel(&mut d, 0, 1.0, 20, 20), [255, 0, 0, 255]);
    let now = click(&mut d, [5.0, 5.0]);
    assert_eq!(now["change"]["smart"], true);
    assert_eq!(pixel(&mut d, 0, 0.0, 20, 20), [255, 0, 0, 255]);
    assert_eq!(pixel(&mut d, 0, 0.0, 100, 90), [0, 255, 0, 255]);
    let middle = pixel(&mut d, 0, 0.5, 80, 20);
    assert!((126..=129).contains(&middle[0]) && (126..=129).contains(&middle[2]) && middle[1] == 0, "{middle:?}");
    let fading = pixel(&mut d, 0, 0.5, 100, 90);
    assert!(fading[1] == 255 && (126..=129).contains(&fading[0]), "{fading:?}");
    assert_eq!(pixel(&mut d, 0, 1.0, 130, 20), [0, 0, 255, 255]);
    assert_eq!(pixel(&mut d, 0, 1.0, 20, 20), [255, 255, 255, 255]);
}

#[test]
fn hovering_changes_a_variant_until_the_pointer_leaves() {
    let mut d = Desk::new(session_for_tests());
    let variant = |d: &mut Desk, name: &str, color: &str, x: i32| {
        let id = make(d, json!({"type": "FRAME", "name": name, "x": x, "y": 500, "width": 60, "height": 30, "fills": color}))["id"].clone();
        ok(d, "create_component", json!({"id": id}));
        id
    };
    let rest = variant(&mut d, "State=Rest", "#FF0000", 0);
    let over = variant(&mut d, "State=Over", "#0000FF", 100);
    ok(&mut d, "combine_variants", json!({"ids": [rest, over]}));
    set(&mut d, &rest, json!({"reactions": [{"trigger": "ON_HOVER", "target": over, "navigation": "SWAP_STATE"}]}));
    let screen = make(&mut d, json!({"type": "FRAME", "name": "Screen", "width": 200, "height": 100, "fills": "#FFFFFF"}))["id"].clone();
    ok(&mut d, "create_instance", json!({"component": rest, "parent": screen, "x": 10, "y": 10}));
    ok(&mut d, "play", json!({"id": screen}));
    assert_eq!(pixel(&mut d, 0, 1.0, 20, 20), [255, 0, 0, 255]);
    let now = ok(&mut d, "play_pointer", json!({"kind": "MOVE", "at": [20, 20]}));
    assert_eq!(now["change"]["what"], "STATE");
    assert_eq!(pixel(&mut d, 0, 1.0, 20, 20), [0, 0, 255, 255]);
    ok(&mut d, "play_pointer", json!({"kind": "MOVE", "at": [150, 90]}));
    assert_eq!(pixel(&mut d, 0, 1.0, 20, 20), [255, 0, 0, 255]);
}

#[test]
fn an_overlay_is_placed_and_closed_by_a_click_beside_it() {
    let mut d = Desk::new(session_for_tests());
    let [first, _] = screens(&mut d);
    let sheet = make(&mut d, json!({"type": "FRAME", "name": "Sheet", "x": 800, "width": 100, "height": 40, "fills": "#00FF00",
        "overlayPositionType": "BOTTOM_CENTER", "overlayCloseOutside": true, "overlayBackground": "#00000080"}))["id"].clone();
    set(&mut d, &first["box"], json!({"reactions": [{"target": sheet, "navigation": "OVERLAY", "transition": "MOVE_FROM_BOTTOM"}]}));
    ok(&mut d, "play", json!({}));
    let now = click(&mut d, [20.0, 20.0]);
    let shown = &now["overlays"][0];
    assert_eq!((shown["x"].as_f64(), shown["y"].as_f64(), shown["dim"].as_str()), (Some(50.0), Some(60.0), Some("#00000080")));
    assert_eq!(pixel(&mut d, 1, 1.0, 5, 5), [0, 255, 0, 255]);
    assert_eq!(click(&mut d, [60.0, 70.0])["overlays"].as_array().unwrap().len(), 1);
    assert_eq!(click(&mut d, [180.0, 5.0])["overlays"].as_array().unwrap().len(), 0);
}

#[test]
fn a_frame_scrolls_its_content_but_not_what_is_fixed() {
    let mut d = Desk::new(session_for_tests());
    let made = make(&mut d, json!({"type": "FRAME", "name": "List", "width": 100, "height": 100, "fills": "#FFFFFF", "clipsContent": true, "overflowDirection": "VERTICAL",
        "layoutMode": "VERTICAL", "layoutSizingVertical": "FIXED", "children": [
            {"type": "RECTANGLE", "name": "A", "width": 100, "height": 100, "fills": "#FF0000"},
            {"type": "RECTANGLE", "name": "B", "width": 100, "height": 100, "fills": "#0000FF"},
            {"type": "RECTANGLE", "name": "Bar", "ref": "bar", "width": 100, "height": 10, "layoutPositioning": "ABSOLUTE", "x": 0, "y": 0, "fills": "#00FF00", "fixedWhenScrolling": true},
        ]}));
    set(&mut d, &made["bar"], json!({"x": 0, "y": 0}));
    ok(&mut d, "play", json!({"id": made["id"]}));
    assert_eq!(pixel(&mut d, 0, 1.0, 50, 90), [255, 0, 0, 255]);
    assert_eq!(ok(&mut d, "play_scroll", json!({"at": [50, 50], "by": [0, 60]}))["scrolled"], true);
    assert_eq!(pixel(&mut d, 0, 1.0, 50, 90), [0, 0, 255, 255]);
    assert_eq!(pixel(&mut d, 0, 1.0, 50, 5), [0, 255, 0, 255]);
    ok(&mut d, "play_scroll", json!({"at": [50, 50], "by": [0, 900]}));
    assert_eq!(ok(&mut d, "play_scroll", json!({"at": [50, 50], "by": [0, 1]}))["scrolled"], false);
    assert_eq!(pixel(&mut d, 0, 1.0, 50, 20), [0, 0, 255, 255]);
}

#[test]
fn a_delay_goes_on_by_itself() {
    let mut d = Desk::new(session_for_tests());
    let [first, second] = screens(&mut d);
    set(&mut d, &first["id"], json!({"reactions": [{"trigger": "AFTER_TIMEOUT", "delay": 0.8, "target": second["id"]}]}));
    assert_eq!(ok(&mut d, "play", json!({}))["delay"].as_f64().map(|v| (v * 10.0).round()), Some(8.0));
    let now = ok(&mut d, "play_delay", json!({}));
    assert_eq!((now["screen"]["name"].as_str(), &now["delay"]), (Some("Next"), &Value::Null));
}

fn deck(d: &mut Desk) -> [Value; 3] {
    let slide = |d: &mut Desk, name: &str, x: i32, own: Value, children: Value| {
        make(d, json!({"type": "FRAME", "name": name, "x": x, "width": 200, "height": 100, "fills": "#FFFFFF", "slide": own, "children": children}))
    };
    let block = |name: &str, color: &str, x: i32, appears: Value| json!({"type": "RECTANGLE", "name": name, "x": x, "y": 10, "width": 20, "height": 20, "fills": color, "appears": appears});
    // Made in another order than they stand in.
    let last = slide(d, "Last", 900, json!({"delay": 5}), json!([]));
    let first = slide(d, "First", 0, json!({"notes": "Say hello", "transition": "PUSH_FROM_LEFT", "duration": 0.4}), json!([
        block("Second", "#0000FF", 60, json!({"style": "FADE", "order": 2, "trigger": "AFTER_PREVIOUS", "duration": 1})),
        block("First", "#FF0000", 10, json!({"style": "SLIDE_FROM_LEFT", "order": 1, "duration": 1, "easing": "LINEAR"})),
        block("Leaves", "#00FF00", 110, json!({"style": "FADE", "order": 3, "phase": "OUT"})),
    ]));
    let middle = slide(d, "Skipped", 450, json!({"skipped": true}), json!([]));
    [first, middle, last]
}

#[test]
fn slides_follow_each_other_and_their_layers_come_one_by_one() {
    let mut d = Desk::new(session_for_tests());
    deck(&mut d);
    let now = ok(&mut d, "play", json!({"slides": true}));
    assert_eq!((now["screen"]["name"].as_str(), &now["deck"]["count"], &now["deck"]["steps"]), (Some("First"), &json!(2), &json!(2)));
    assert_eq!(now["deck"]["notes"], "Say hello");
    let (red, blue, green, white) = ([255, 0, 0, 255], [0, 0, 255, 255], [0, 255, 0, 255], [255; 4]);
    let seen = |d: &mut Desk, t: f64| [20, 70, 120].map(|x| pixel(d, 0, t, x, 20));
    assert_eq!(seen(&mut d, 1.0), [white, white, green]);
    // Two layers in one step: the second starts when the first is there.
    let now = ok(&mut d, "play_next", json!({}));
    assert_eq!((now["change"]["what"].as_str(), &now["change"]["duration"], &now["change"]["smart"]), (Some("STEP"), &json!(2.0), &json!(true)));
    assert_eq!(seen(&mut d, 0.25), [white, white, green]);
    let middle = seen(&mut d, 0.75);
    assert!(middle[0] == red && middle[1][2] == 255 && (1..255).contains(&middle[1][0]), "{middle:?}");
    assert_eq!(seen(&mut d, 1.0), [red, blue, green]);
    // A click anywhere goes on too.
    click(&mut d, [190.0, 90.0]);
    assert_eq!(seen(&mut d, 1.0), [red, blue, white]);
    let now = ok(&mut d, "play_next", json!({}));
    assert_eq!((now["screen"]["name"].as_str(), now["change"]["transition"].as_str()), (Some("Last"), Some("PUSH_FROM_LEFT")));
    // The last slide has nothing to wait for.
    assert_eq!((&now["delay"], &now["deck"]["next"]), (&Value::Null, &Value::Null));
    assert_eq!(ok(&mut d, "play_next", json!({}))["change"]["what"], "END");
    // Back is the slide as it was left, and one step less at a time.
    let now = ok(&mut d, "play_previous", json!({}));
    assert_eq!((now["screen"]["name"].as_str(), &now["deck"]["step"]), (Some("First"), &json!(2)));
    assert_eq!(seen(&mut d, 1.0), [red, blue, white]);
    ok(&mut d, "play_previous", json!({}));
    assert_eq!(seen(&mut d, 1.0), [red, blue, green]);
}

#[test]
fn a_skipped_slide_is_shown_when_the_show_starts_there() {
    let mut d = Desk::new(session_for_tests());
    let [_, middle, _] = deck(&mut d);
    let now = ok(&mut d, "play", json!({"slides": true, "id": middle["id"]}));
    assert_eq!((now["screen"]["name"].as_str(), &now["deck"]["index"], &now["deck"]["count"]), (Some("Skipped"), &json!(1), &json!(3)));
    ok(&mut d, "play", json!({}));
    assert_eq!(ok(&mut d, "play_pointer", json!({"kind": "MOVE", "at": [1, 1]}))["deck"], Value::Null);
}

#[test]
fn a_frame_that_moves_is_drawn_as_it_is_at_that_moment() {
    let mut d = Desk::new(session_for_tests());
    let [first, second] = screens(&mut d);
    ok(&mut d, "set_keyframes", json!({"id": first["box"], "field": "x", "keyframes": [{"time": 0, "value": 0}, {"time": 1, "value": 100, "easing": "LINEAR"}]}));
    set(&mut d, &first["id"], json!({"timeline": {"duration": 1, "loop": false}}));
    set(&mut d, &first["box"], json!({"reactions": [{"trigger": "ON_CLICK", "target": second["id"], "navigation": "NAVIGATE"}]}));
    let now = ok(&mut d, "play", json!({}));
    assert_eq!(now["motions"], json!([{"layer": 0, "duration": 1.0, "loop": false, "autoplay": true}]));
    let mut red = |seconds: Option<f64>, x: usize| {
        let picture = d.play_picture(0, 1.0, 1.0, seconds).unwrap();
        let at = (20 * usize::from(picture.width()) + x) * 4;
        picture.data_as_u8_slice()[at..at + 4] == [255, 0, 0, 255]
    };
    assert!(red(Some(0.0), 20) && red(Some(0.5), 70) && !red(Some(0.5), 20));
    // It stays at its end, and without a moment it is as it was drawn.
    assert!(red(Some(9.0), 120) && red(None, 20) && red(Some(0.5), 70));
    // Pressing works where the layer is now.
    assert_eq!(click(&mut d, [20.0, 20.0])["change"], Value::Null);
    let now = click(&mut d, [70.0, 20.0]);
    assert_eq!((now["screen"]["name"].as_str(), now["motions"].as_array().map(Vec::len)), (Some("Next"), Some(0)));
}
