use super::{
    drawing::{Drawing, archive},
    lottie::{from_archive, is_animation, is_archive, read},
    tests_drawio::{accepted, all},
};
use crate::api::Session;
use serde_json::{Value, json};
use std::io::Write;

/// Keyframes at an even pace: `[(frame, value)]`.
fn keys(list: &[(f64, Value)]) -> Value {
    let one = |(t, s): &(f64, Value)| json!({"t": t, "s": s, "i": {"x": 1, "y": 1}, "o": {"x": 0, "y": 0}});
    json!({"a": 1, "k": list.iter().map(one).collect::<Vec<_>>()})
}

fn still(value: Value) -> Value {
    json!({"a": 0, "k": value})
}

/// Ten frames a second for two seconds.
fn animation(layers: Value) -> Value {
    json!({"v": "5.9", "fr": 10, "ip": 0, "op": 20, "w": 200, "h": 100, "layers": layers})
}

fn solid(more: Value) -> Value {
    let mut layer = json!({"ty": 1, "ind": 1, "nm": "Box", "sw": 20, "sh": 10, "sc": "#FF0000", "ip": 0, "op": 20, "st": 0, "ks": {"p": still(json!([50, 40]))}});
    layer.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    layer
}

fn shapes(list: Value) -> Value {
    json!([{"ty": 4, "ind": 1, "nm": "Drawn", "ip": 0, "op": 20, "ks": {}, "shapes": list}])
}

fn fill(color: Value) -> Value {
    json!({"ty": "fl", "c": still(color), "o": still(json!(100))})
}

fn oval(x: f64, y: f64, size: f64) -> Value {
    json!({"ty": "el", "p": still(json!([x, y])), "s": still(json!([size, size]))})
}

fn open(document: &Value) -> Drawing {
    read(document.to_string().as_bytes()).unwrap()
}

fn lost(document: &Value) -> Vec<String> {
    let drawing = open(document);
    let out = drawing.skipped.iter().map(|s| s.0.clone()).collect();
    accepted(drawing);
    out
}

/// The document with its frame, to look at moments of it.
struct Film {
    session: Session,
    frame: Value,
}

impl Film {
    fn new(document: &Value) -> Self {
        let mut session = accepted(open(document));
        let frame = session.call("query_nodes", &json!({"type": "FRAME"})).unwrap()["nodes"][0]["id"].clone();
        Self { session, frame }
    }

    /// Red, green, blue and opacity of a pixel, from 0 to 255.
    fn pixel(&mut self, time: f64, x: u32, y: u32) -> [u8; 4] {
        let made = self.session.call("export_image", &json!({"id": self.frame, "time": time, "width": 200, "format": "PNG", "cropped": true})).unwrap();
        let bytes = base64::Engine::decode(&base64::prelude::BASE64_STANDARD, made["data"].as_str().unwrap()).unwrap();
        let picture = image::load_from_memory(&bytes).unwrap().to_rgba8();
        picture.get_pixel(x, y).0
    }

    fn is_there(&mut self, time: f64, x: u32, y: u32) -> bool {
        self.pixel(time, x, y)[3] > 200
    }
}

#[test]
fn a_layer_is_where_and_when_the_file_has_it() {
    let moving = solid(json!({"ip": 5, "op": 15, "ks": {"p": keys(&[(0.0, json!([10, 40])), (20.0, json!([170, 40]))]), "a": still(json!([10, 5]))}}));
    let document = animation(json!([moving]));
    assert!(is_animation(&document.to_string()) && !is_animation(r#"{"layers": []}"#));
    let frame = &open(&document).pages[0].1[0];
    assert_eq!((&frame["width"], &frame["timeline"]["duration"], &frame["timeline"]["loop"]), (&json!(200.0), &json!(2.0), &json!(true)));
    let mut film = Film::new(&document);
    assert_eq!(film.pixel(1.0, 90, 40), [255, 0, 0, 255]);
    // It is not there before and after its own time.
    assert!(!film.is_there(0.4, 42, 40) && film.is_there(0.6, 58, 40) && film.is_there(1.4, 122, 40) && !film.is_there(1.6, 138, 40));
}

#[test]
fn parents_carry_their_layers() {
    let turning = json!({"ty": 3, "ind": 7, "ip": 0, "op": 20, "ks": {"p": still(json!([100, 50])), "r": keys(&[(0.0, json!([0])), (20.0, json!([180]))])}});
    let mut film = Film::new(&animation(json!([solid(json!({"parent": 7, "ks": {"p": still(json!([20, -5]))}})), turning])));
    assert!(film.is_there(0.0, 130, 50) && !film.is_there(0.0, 100, 80));
    assert!(film.is_there(1.0, 100, 80) && !film.is_there(1.0, 130, 50));
    // A parent that is its own.
    assert_eq!(lost(&animation(json!([solid(json!({"parent": 1}))]))), ["layer that is its own parent"]);
}

#[test]
fn compositions_can_start_later_run_backwards_and_stop() {
    let inside = solid(json!({"ks": {"p": keys(&[(0.0, json!([0, 0])), (20.0, json!([180, 0]))])}}));
    let with = |more: Value| {
        let mut layer = json!({"ty": 0, "refId": "c", "ind": 1, "w": 200, "h": 100, "ip": 0, "op": 20, "st": 0, "ks": {}});
        layer.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let mut document = animation(json!([layer]));
        document["assets"] = json!([{"id": "c", "layers": [inside]}]);
        Film::new(&document)
    };
    let mut late = with(json!({"st": 5}));
    assert!(!late.is_there(0.3, 2, 5) && late.is_there(0.5, 5, 5) && late.is_there(1.5, 100, 5));
    let mut slow = with(json!({"sr": 2}));
    assert!(slow.is_there(1.0, 50, 5) && !slow.is_there(1.0, 100, 5));
    let mut back = with(json!({"sr": -1, "st": 20, "ip": 20, "op": 0}));
    assert!(back.is_there(0.2, 172, 5) && back.is_there(1.5, 55, 5) && !back.is_there(1.5, 140, 5));
    // Its own second: to the end within one second, and then it stands still.
    let mut told = with(json!({"tm": keys(&[(0.0, json!([0])), (10.0, json!([1.5]))])}));
    assert!(told.is_there(0.5, 77, 5) && told.is_there(1.0, 145, 5) && told.is_there(1.9, 145, 5));
}

#[test]
fn a_layer_in_a_composition_that_stops_is_seen_as_long_as_its_moment() {
    let mut document = animation(json!([{"ty": 0, "refId": "c", "ind": 1, "w": 200, "h": 100, "ip": 0, "op": 20, "ks": {}, "tm": keys(&[(0.0, json!([0])), (10.0, json!([2])), (20.0, json!([0]))])}]));
    document["assets"] = json!([{"id": "c", "layers": [solid(json!({"ip": 10, "op": 16}))]}]);
    let mut film = Film::new(&document);
    let seen: Vec<bool> = [0.3, 0.6, 0.95, 1.35, 1.7].iter().map(|t| film.is_there(*t, 60, 45)).collect();
    assert_eq!(seen, [false, true, false, true, false]);
}

#[test]
fn mattes_of_all_four_kinds() {
    let matte = |color: &str| solid(json!({"td": 1, "ind": 2, "sc": color, "sw": 100, "sh": 100, "ks": {"p": still(json!([0, 0]))}}));
    let seen = |kind: u8, color: &str| {
        let shown = solid(json!({"tt": kind, "sw": 200, "sh": 100, "ks": {"p": still(json!([0, 0]))}}));
        let mut film = Film::new(&animation(json!([matte(color), shown])));
        [film.is_there(0.0, 50, 50), film.is_there(0.0, 150, 50)]
    };
    assert_eq!([seen(1, "#000000"), seen(2, "#000000")], [[true, false], [false, true]]);
    assert_eq!([seen(3, "#FFFFFF"), seen(3, "#000000")], [[true, false], [false, false]]);
    assert_eq!([seen(4, "#FFFFFF"), seen(4, "#000000")], [[false, true], [true, true]]);
    // Without its matte nothing is seen, or everything.
    let gone = |kind: u8| Film::new(&animation(json!([solid(json!({"td": 1, "ip": 30, "op": 40})), solid(json!({"tt": kind}))]))).is_there(0.0, 60, 45);
    assert_eq!([gone(1), gone(2)], [false, true]);
}

#[test]
fn masks_go_on_from_the_ones_before() {
    let square = |x: f64, y: f64, w: f64| {
        let none = json!([[0, 0], [0, 0], [0, 0], [0, 0]]);
        json!({"i": none, "o": none, "v": [[x, y], [x + w, y], [x + w, y + 100.0], [x, y + 100.0]], "c": true})
    };
    let seen = |masks: &[(&str, f64, f64, f64, bool)]| {
        let masks: Vec<Value> = masks.iter().map(|(mode, x, w, o, inv)| json!({"mode": mode, "pt": still(square(*x, 0.0, *w)), "o": still(json!(o)), "inv": inv})).collect();
        let mut film = Film::new(&animation(json!([solid(json!({"sw": 200, "sh": 100, "masksProperties": masks, "ks": {"p": still(json!([0, 0]))}}))])));
        [25, 75, 125, 175].map(|x| film.pixel(0.0, x, 50)[3])
    };
    let (on, off) = (255, 0);
    assert_eq!(seen(&[("a", 0.0, 100.0, 100.0, false)]), [on, on, off, off]);
    assert_eq!(seen(&[("a", 0.0, 100.0, 100.0, true)]), [off, off, on, on]);
    assert_eq!(seen(&[("s", 0.0, 50.0, 100.0, false), ("a", 0.0, 25.0, 100.0, false)]), [off, on, on, on]);
    assert_eq!(seen(&[("a", 0.0, 100.0, 100.0, false), ("a", 150.0, 50.0, 100.0, false), ("s", 50.0, 50.0, 100.0, false)]), [on, off, off, on]);
    assert_eq!(seen(&[("a", 0.0, 100.0, 100.0, false), ("i", 50.0, 100.0, 100.0, false)]), [off, on, off, off]);
    assert_eq!(seen(&[("a", 0.0, 100.0, 100.0, false), ("f", 50.0, 100.0, 100.0, false)]), [on, off, on, off]);
    assert_eq!(seen(&[("n", 0.0, 100.0, 100.0, false)]), [on; 4]);
    // Half of what is cut away stays.
    let half = seen(&[("s", 0.0, 100.0, 50.0, false)]);
    assert!((120..=135).contains(&half[0]) && half[3] == on, "{half:?}");
}

#[test]
fn a_mask_moves_softens_and_joins_an_inverted_matte() {
    let none = json!([[0, 0], [0, 0], [0, 0], [0, 0]]);
    let square = |x: f64| json!({"i": none, "o": none, "v": [[x, 0], [x + 50.0, 0], [x + 50.0, 100], [x, 100]], "c": true});
    let covered = |mask: Value| solid(json!({"sw": 200, "sh": 100, "masksProperties": [mask], "ks": {"p": still(json!([0, 0]))}}));
    let going = json!({"a": 1, "k": [{"t": 0, "s": [square(0.0)], "o": {"x": 0, "y": 0}, "i": {"x": 1, "y": 1}}, {"t": 10, "s": [square(100.0)]}]});
    let mut film = Film::new(&animation(json!([covered(json!({"mode": "a", "pt": going, "o": still(json!(100))}))])));
    assert_eq!([(0.0, 25), (0.0, 75), (0.5, 75), (1.0, 125), (1.0, 25)].map(|(t, x)| film.is_there(t, x, 50)), [true, false, true, true, false]);
    // A soft edge lets some through on both sides of it, and more of it as it gets softer.
    let soft = json!({"mode": "a", "pt": still(square(50.0)), "o": still(json!(100)), "f": keys(&[(0.0, json!([0, 0])), (10.0, json!([30, 30]))])});
    let mut film = Film::new(&animation(json!([covered(soft)])));
    assert_eq!((film.pixel(0.0, 45, 50)[3], film.pixel(0.0, 55, 50)[3]), (0, 255));
    let edge = [45, 55].map(|x| film.pixel(1.0, x, 50)[3]);
    assert!(edge[0] > 40 && edge[1] < 215 && edge[0] < edge[1], "{edge:?}");
    // Whatever color a matte has, what it covers is hidden when it is inverted.
    let gradient = json!({"ty": "gf", "o": still(json!(100)), "t": 1, "s": still(json!([0, 0])), "e": still(json!([100, 0])), "g": {"p": 2, "k": still(json!([0, 1, 0, 0, 1, 0, 0, 1]))}});
    let mut matte = shapes(json!([{"ty": "gr", "it": [oval(50.0, 50.0, 80.0), gradient, {"ty": "tr"}]}, {"ty": "gr", "it": [oval(150.0, 50.0, 40.0), {"ty": "fl", "o": still(json!(100)), "c": keys(&[(0.0, json!([0, 0, 0])), (10.0, json!([1, 0, 0]))])}, {"ty": "tr"}]}]));
    (matte[0]["td"], matte[0]["bm"]) = (json!(1), json!(1));
    let shown = solid(json!({"tt": 2, "sw": 200, "sh": 100, "ks": {"p": still(json!([0, 0]))}}));
    let mut film = Film::new(&animation(json!([matte[0], shown])));
    assert_eq!([50, 110, 150].map(|x| film.pixel(1.0, x, 50)[3]), [0, 255, 0]);
    let odd = json!([
        covered(json!({"mode": "?", "pt": still(square(0.0))})),
        covered(json!({"mode": "a", "pt": still(square(0.0)), "x": still(json!(5)), "f": still(json!([3, 9]))})),
    ]);
    assert_eq!(lost(&animation(odd)), ["mask that is grown", "mask that is softer along one side", "kind of mask"]);
}

#[test]
fn a_repeater_makes_copies_that_move_along() {
    let repeater = |count: Value| json!({"ty": "rp", "c": count, "o": still(json!(0)), "m": 1,
        "tr": {"p": keys(&[(0.0, json!([30, 0])), (20.0, json!([60, 0]))]), "s": still(json!([100, 100])), "so": still(json!(100)), "eo": still(json!(100))}});
    let mut film = Film::new(&animation(shapes(json!([oval(10.0, 50.0, 16.0), fill(json!([0, 0, 1])), repeater(still(json!(3)))]))));
    assert_eq!([10, 40, 70, 100].map(|x| film.is_there(0.0, x, 50)), [true, true, true, false]);
    assert_eq!([10, 40, 70, 130].map(|x| film.is_there(1.99, x, 50)), [true, false, true, true]);
    // The number of them can change too.
    let count = keys(&[(0.0, json!([1])), (20.0, json!([3]))]);
    let mut growing = Film::new(&animation(shapes(json!([oval(10.0, 50.0, 16.0), repeater(count), fill(json!([0, 0, 1]))]))));
    assert!(!growing.is_there(0.0, 40, 50) && growing.is_there(0.0, 10, 50));
}

#[test]
fn merged_paths_become_one_shape() {
    let seen = |how: u8| {
        let group = json!({"ty": "gr", "it": [oval(60.0, 50.0, 60.0), oval(100.0, 50.0, 60.0), fill(json!([1, 0, 0])), {"ty": "tr"}]});
        let mut film = Film::new(&animation(shapes(json!([group, {"ty": "mm", "mm": how}, fill(json!([0, 1, 0]))]))));
        [40, 80, 120].map(|x| film.pixel(0.0, x, 50)[..2] == [0, 255])
    };
    assert_eq!([2, 3, 4, 5].map(seen), [[true; 3], [true, false, false], [false, true, false], [true, false, true]]);
}

#[test]
fn trims_cut_lines_and_what_they_fill() {
    let line = json!({"ty": "sh", "ks": still(json!({"i": [[0, 0], [0, 0]], "o": [[0, 0], [0, 0]], "v": [[10, 20], [190, 20]], "c": false}))});
    let below = json!({"ty": "sh", "ks": still(json!({"i": [[0, 0], [0, 0]], "o": [[0, 0], [0, 0]], "v": [[10, 80], [190, 80]], "c": false}))});
    let stroke = json!({"ty": "st", "c": still(json!([0, 0, 0])), "o": still(json!(100)), "w": still(json!(10)), "lc": 1, "lj": 1});
    let trim = |mode: u8| json!({"ty": "tm", "s": still(json!(0)), "e": keys(&[(0.0, json!([0])), (20.0, json!([100]))]), "o": still(json!(0)), "m": mode});
    let seen = |mode: u8, time: f64| {
        let mut film = Film::new(&animation(shapes(json!([line, below, trim(mode), stroke]))));
        [(50, 20), (150, 20), (50, 80), (150, 80)].map(|(x, y)| film.is_there(time, x, y))
    };
    assert_eq!(seen(1, 1.0), [true, false, true, false]);
    // One after the other.
    assert_eq!([seen(2, 0.6), seen(2, 1.4)], [[true, false, false, false], [true, true, true, false]]);
    let half = json!({"ty": "tm", "s": still(json!(0)), "e": keys(&[(0.0, json!([25])), (20.0, json!([75]))]), "o": still(json!(0)), "m": 1});
    let mut filled = Film::new(&animation(shapes(json!([oval(100.0, 50.0, 80.0), half, fill(json!([0, 0, 0]))]))));
    assert!(filled.is_there(1.0, 120, 50) && !filled.is_there(1.0, 80, 50));
}

#[test]
fn paints_effects_and_texts_are_kept() {
    let gradient = json!({"ty": "gf", "t": 1, "s": still(json!([0, 0])), "e": still(json!([200, 0])), "o": still(json!(100)), "g": {"p": 2, "k": still(json!([0, 1, 0, 0, 1, 0, 0, 1]))}});
    let area = json!({"ty": "rc", "p": still(json!([100, 50])), "s": still(json!([200, 100])), "r": still(json!(0))});
    let mut film = Film::new(&animation(shapes(json!([area, gradient]))));
    let (left, right) = (film.pixel(0.0, 5, 50), film.pixel(0.0, 195, 50));
    assert!(left[0] > 240 && left[2] < 15 && right[2] > 240 && right[0] < 15, "{left:?} {right:?}");
    let effects = json!([{"ty": 25, "ef": [{"v": still(json!([0, 0, 0, 1]))}, {"v": still(json!(127.5))}, {"v": still(json!(90))}, {"v": still(json!(10))}, {"v": still(json!(8))}]},
        {"ty": 29, "ef": [{"v": keys(&[(0.0, json!([0])), (20.0, json!([10]))])}]}, {"ty": 5, "mn": "ADBE Slider Control"}, {"ty": 5, "mn": "ADBE Tile"}]);
    let styled = open(&animation(json!([solid(json!({"ef": effects, "sy": [{"ty": 3, "c": still(json!([1, 1, 0])), "o": still(json!(50)), "s": still(json!(20))}, {"ty": 8}]}))])));
    let layer = &styled.pages[0].1[0]["children"][0];
    let found = all(std::slice::from_ref(layer));
    let kinds: Vec<&str> = found.iter().flat_map(|l| l["effects"].as_array().into_iter().flatten()).map(|e| e["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["DROP_SHADOW", "DROP_SHADOW", "LAYER_BLUR"]);
    assert!(found.iter().any(|l| l["effects"][0]["offset"] == json!({"x": 10.0, "y": 0.0}) && l["motion"]["effects/1/radius"].is_array()));
    assert_eq!(styled.skipped, [("effect".to_owned(), 1), ("layer style".to_owned(), 1)]);
    accepted(styled);
    let text = json!({"ty": 5, "ind": 1, "ip": 0, "op": 20, "ks": {"p": still(json!([100, 50]))}, "t": {"d": {"k": [{"t": 0, "s": {"t": "One\rTwo", "f": "Inter-SemiBoldItalic", "s": 20, "j": 2, "tr": 50, "fc": [0, 0, 1], "ca": 1}}]}}});
    let words = open(&animation(json!([text])));
    let words = &words.pages[0].1[0]["children"][0];
    assert_eq!((&words["characters"], &words["fontFamily"], &words["fontWeight"], &words["italic"]), (&json!("One\nTwo"), &json!("Inter"), &json!(600), &json!(true)));
    assert_eq!((&words["textAlignHorizontal"], &words["letterSpacing"], &words["fills"], &words["textCase"]), (&json!("CENTER"), &json!(1.0), &json!("#0000FF"), &json!("UPPER")));
}

fn packed(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn archives_of_both_versions_with_their_pictures() {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 200, 0, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let mut document = animation(json!([{"ty": 2, "refId": "p", "ip": 0, "op": 20, "ks": {}}]));
    document["assets"] = json!([{"id": "p", "w": 40, "h": 30, "u": "/images/", "p": "a.png", "e": 0}]);
    let document = document.to_string();
    for (animations, pictures) in [("animations", "images"), ("a", "i")] {
        let (first, second, picture) = (format!("{animations}/one.json"), format!("{animations}/two.json"), format!("{pictures}/a.png"));
        let bytes = packed(&[("manifest.json", br#"{"version": "2", "themes": [{"id": "x"}]}"#), (&first, document.as_bytes()), (&second, document.as_bytes()), (&picture, &png)]);
        let zip = archive(&bytes).unwrap();
        assert!(is_archive(&zip));
        let drawing = from_archive(zip).unwrap();
        let frames = &drawing.pages[0].1;
        assert_eq!((&frames[0]["name"], &frames[1]["name"], &frames[1]["x"]), (&json!("one"), &json!("two"), &json!(300.0)));
        assert_eq!((drawing.pictures.len(), &drawing.skipped), (1, &vec![("theme".to_owned(), 1)]));
        accepted(drawing);
    }
    // One that is not there is a gray box, and is not asked for anywhere.
    assert_eq!(lost(&serde_json::from_str(&document).unwrap()), ["picture that is not in the file"]);
}

#[test]
fn broken_files_are_refused_and_odd_ones_are_read_as_far_as_they_go() {
    for bad in ["{", "[]", r#"{"layers": []}"#, r#"{"layers": [], "fr": 0, "op": 10, "w": 10, "h": 10}"#, r#"{"layers": [], "fr": 10, "op": 0, "w": 10, "h": 10}"#, r#"{"layers": [], "fr": 10, "op": 10, "w": 0, "h": 10}"#] {
        assert!(read(bad.as_bytes()).is_err(), "{bad}");
    }
    let sheet = |v: Value| animation(json!([v]));
    let cases = [
        (json!({"ty": 6, "ks": {}}), "sound"), (json!({"ty": 13, "ks": {}}), "camera"), (json!({"ty": 99, "ks": {}}), "kind of layer"),
        (json!({"ty": 0, "refId": "none", "ks": {}}), "composition that is not in the file"),
        (solid(json!({"ao": 1})), "turn along the way of a layer"),
        (solid(json!({"ddd": 1, "ks": {"rx": still(json!(30))}})), "turn in space"),
        (solid(json!({"ks": {"p": {"k": [1, 2], "x": "var $bm_rt;"}}})), "value from an expression"),
        (solid(json!({"ks": {"sk": keys(&[(0.0, json!([0])), (20.0, json!([30]))])}})), "skew that changes"),
        (solid(json!({"masksProperties": [{"mode": "a", "pt": {"k": 3}}]})), "path that cannot be read"),
    ];
    for (layer, what) in cases {
        assert_eq!(lost(&sheet(layer)), [what]);
    }
    // Compositions inside themselves come to an end.
    let mut endless = animation(json!([{"ty": 0, "refId": "c", "w": 10, "h": 10, "ks": {}}]));
    endless["assets"] = json!([{"id": "c", "layers": [{"ty": 0, "refId": "c", "w": 10, "h": 10, "ks": {}}]}]);
    assert!(read(endless.to_string().as_bytes()).is_err());
    // So do repeaters of repeaters.
    let many = |n: usize| (0..n).map(|_| json!({"ty": "rp", "c": still(json!(500)), "o": still(json!(0)), "tr": {}})).collect::<Vec<_>>();
    let list: Vec<Value> = [oval(0.0, 0.0, 5.0), fill(json!([0, 0, 0]))].into_iter().chain(many(4)).collect();
    assert!(read(animation(shapes(json!(list))).to_string().as_bytes()).is_err());
}
