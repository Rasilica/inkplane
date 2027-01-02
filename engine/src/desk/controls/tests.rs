use crate::{api::session_for_tests, desk::Desk};
use serde_json::{Value, json};

struct Stage {
    d: Desk,
    screen: String,
}

impl Stage {
    fn new() -> Self {
        let mut s = Self { d: Desk::new(session_for_tests()), screen: String::new() };
        s.screen = s.make(json!({"type": "FRAME", "name": "Screen", "width": 400, "height": 300, "fills": "#FFFFFF"}));
        s
    }

    fn ask(&mut self, name: &str, args: Value) -> Value {
        self.d.ask(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn make(&mut self, args: Value) -> String {
        self.ask("create_node", args)["id"].as_str().unwrap().to_string()
    }

    /// A set of variants, spelled as `Checked=True`, each filled with a color.
    fn set(&mut self, behaviour: Value, variants: &[(&str, &str)]) -> Vec<String> {
        let ids: Vec<String> = variants.iter().map(|(name, fill)| self.make(json!({"type": "COMPONENT", "name": name, "x": 1000, "width": 20, "height": 20, "fills": fill}))).collect();
        let set = self.ask("combine_variants", json!({"ids": ids}))["id"].clone();
        self.ask("update_node", json!({"ids": [set], "set": {"behaviour": behaviour}}));
        ids
    }

    fn place(&mut self, main: &str, x: i32, y: i32) -> String {
        let screen = self.screen.clone();
        self.ask("create_instance", json!({"component": main, "parent": screen, "x": x, "y": y}))["id"].as_str().unwrap().to_string()
    }

    fn play(&mut self) -> Value {
        let id = self.screen.clone();
        self.ask("play", json!({"id": id}))
    }

    fn pointer(&mut self, kind: &str, at: [f64; 2]) -> Value {
        self.ask("play_pointer", json!({"kind": kind, "at": at}))
    }

    fn click(&mut self, at: [f64; 2]) -> Value {
        self.pointer("DOWN", at);
        self.pointer("UP", at)
    }

    fn key(&mut self, key: &str) -> Value {
        self.ask("play_key", json!({"key": key}))
    }

    fn pixel(&mut self, x: usize, y: usize) -> [u8; 3] {
        let picture = self.d.play_picture(0, 1.0, 1.0, None).unwrap();
        let at = (y * usize::from(picture.width()) + x) * 4;
        picture.data_as_u8_slice()[at..at + 3].try_into().unwrap()
    }
}

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const GREEN: [u8; 3] = [0, 255, 0];
const WHITE: [u8; 3] = [255; 3];

#[test]
fn a_checkbox_turns_and_shows_the_pointer() {
    let mut s = Stage::new();
    let ids = s.set(json!({"kind": "CHECKBOX"}), &[("Checked=False, State=Default", "#FF0000"), ("Checked=False, State=Hover", "#00FF00"), ("Checked=True, State=Default", "#0000FF")]);
    s.place(&ids[0], 10, 10);
    s.place(&ids[0], 50, 10);
    s.play();
    assert_eq!(s.pointer("MOVE", [20.0, 20.0])["controls"]["cursor"], "pointer");
    assert_eq!(s.pixel(20, 20), GREEN);
    let now = s.click([20.0, 20.0]);
    assert_eq!((&now["change"]["what"], &now["change"]["smart"]), (&json!("STATE"), &json!(true)));
    s.pointer("MOVE", [200.0, 200.0]);
    assert_eq!((s.pixel(20, 20), s.pixel(60, 20)), (BLUE, RED));
    s.click([20.0, 20.0]);
    s.pointer("MOVE", [200.0, 200.0]);
    assert_eq!(s.pixel(20, 20), RED);
    // The click left the focus here, so Tab reaches the second, and once more leaves.
    let now = s.key("Tab");
    assert_eq!((&now["handled"], &now["controls"]["focus"]["box"][0], &now["controls"]["focus"]["seen"]), (&json!(true), &json!(50.0), &json!(true)));
    s.key(" ");
    assert_eq!(s.pixel(60, 20), BLUE);
    assert_eq!(s.key("Tab")["handled"], false);
}

#[test]
fn one_of_a_group_is_on() {
    let mut s = Stage::new();
    let ids = s.set(json!({"kind": "RADIO"}), &[("Selected=No", "#FF0000"), ("Selected=Yes", "#0000FF")]);
    let list: Vec<Value> = [&ids[1], &ids[0], &ids[0]].iter().enumerate().map(|(i, id)| json!({"type": "INSTANCE", "mainComponent": id, "x": i * 40, "y": 0})).collect();
    let screen = s.screen.clone();
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Group", "x": 10, "y": 10, "width": 200, "height": 20, "fills": [], "behaviour": {"kind": "RADIO_GROUP"}, "children": list}));
    s.play();
    let all = |s: &mut Stage| [20, 60, 100].map(|x| s.pixel(x, 20) == BLUE);
    assert_eq!(all(&mut s), [true, false, false]);
    s.click([60.0, 20.0]);
    s.pointer("LEAVE", [-1.0, -1.0]);
    assert_eq!(all(&mut s), [false, true, false]);
    // The group is one stop, at the item that is on.
    assert_eq!(s.key("ArrowRight")["handled"], true);
    assert_eq!(all(&mut s), [false, false, true]);
    s.key("ArrowRight");
    assert_eq!(all(&mut s), [true, false, false]);
}

#[test]
fn a_switch_without_variants_moves_its_thumb() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Switch", "x": 10, "y": 10, "width": 60, "height": 20, "fills": "#FF0000", "behaviour": {"kind": "SWITCH", "duration": 0},
        "children": [{"type": "RECTANGLE", "name": "Track on", "width": 60, "height": 20, "fills": "#00FF00", "visible": false}, {"type": "RECTANGLE", "name": "Thumb", "x": 2, "y": 2, "width": 16, "height": 16, "fills": "#0000FF"}]}));
    s.play();
    assert_eq!((s.pixel(20, 20), s.pixel(60, 20)), (BLUE, RED));
    let now = s.click([40.0, 20.0]);
    assert_eq!(now["change"]["smart"], false);
    assert_eq!((s.pixel(20, 20), s.pixel(60, 20)), (RED, BLUE));
    s.click([40.0, 20.0]);
    assert_eq!((s.pixel(20, 20), s.pixel(60, 20)), (BLUE, RED));
}

#[test]
fn a_field_takes_text_and_shows_its_placeholder_when_empty() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Name", "x": 10, "y": 10, "width": 200, "height": 40, "fills": [], "behaviour": {"kind": "TEXT_FIELD"},
        "children": [{"type": "TEXT", "characters": "Your name", "x": 10, "y": 10, "fontSize": 16, "fills": "#000000"}]}));
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Age", "x": 10, "y": 60, "width": 100, "height": 40, "fills": [], "behaviour": {"kind": "NUMBER_FIELD", "min": 0, "max": 120, "step": 5},
        "children": [{"type": "TEXT", "characters": "20", "x": 10, "y": 10, "fontSize": 16, "fills": "#000000"}, {"type": "RECTANGLE", "name": "Plus", "x": 80, "width": 20, "height": 20, "fills": "#FF0000"}]}));
    s.play();
    assert!(s.d.ask("play_type", &json!({"text": "x"})).unwrap_err().contains("focus"));
    let empty = s.d.play_picture(0, 1.0, 1.0, None).unwrap();
    let now = s.click([50.0, 30.0]);
    let text = &now["controls"]["focus"]["text"];
    assert_eq!((&text["value"], &text["end"], &text["caret"][0]), (&json!(""), &json!(0), &json!(20.0)));
    let now = s.ask("play_type", json!({"text": "민\n서", "start": 1, "end": 2}));
    let text = &now["controls"]["focus"]["text"];
    assert_eq!((&text["value"], text["covered"].as_array().unwrap().len(), now["change"]["what"].as_str()), (&json!("민서"), 1, Some("STATE")));
    assert_ne!(s.d.play_picture(0, 1.0, 1.0, None).unwrap().data_as_u8_slice(), empty.data_as_u8_slice());
    s.ask("play_type", json!({"text": ""}));
    assert_eq!(s.d.play_picture(0, 1.0, 1.0, None).unwrap().data_as_u8_slice(), empty.data_as_u8_slice());
    // Tab selects all of the next field, whose number steps and stays in its range.
    let now = s.key("Tab");
    assert_eq!((&now["controls"]["focus"]["text"]["value"], &now["controls"]["focus"]["text"]["end"]), (&json!("20"), &json!(2)));
    assert_eq!(s.key("ArrowUp")["controls"]["focus"]["text"]["value"], "25");
    assert_eq!(s.click([100.0, 70.0])["controls"]["focus"]["text"]["value"], "30");
    s.ask("play_type", json!({"text": "999"}));
    s.click([300.0, 250.0]);
    assert_eq!(s.click([30.0, 80.0])["controls"]["focus"]["text"]["value"], "120");
    s.ask("play_type", json!({"text": "abc"}));
    s.click([300.0, 250.0]);
    assert_eq!(s.click([30.0, 80.0])["controls"]["focus"]["text"]["value"], "0");
}

#[test]
fn a_slider_follows_the_pointer_and_the_keys() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Volume", "x": 10, "y": 10, "width": 200, "height": 20, "fills": [], "clipsContent": false,
        "behaviour": {"kind": "SLIDER", "min": 0, "max": 10, "step": 1, "value": 5, "parts": {"text": "Value"}},
        "children": [{"type": "RECTANGLE", "name": "Track", "y": 5, "width": 200, "height": 10, "fills": "#FF0000"}, {"type": "RECTANGLE", "name": "Fill", "y": 5, "width": 20, "height": 10, "fills": "#0000FF"},
            {"type": "ELLIPSE", "name": "Thumb", "x": 10, "y": 0, "width": 20, "height": 20, "fills": "#00FF00"}, {"type": "TEXT", "name": "Value", "characters": "?", "x": 210}]}));
    s.play();
    assert_eq!([60, 110, 160].map(|x| s.pixel(x, 20)), [BLUE, GREEN, RED]);
    s.pointer("DOWN", [30.0, 20.0]);
    s.pointer("MOVE", [172.0, 90.0]);
    s.pointer("UP", [172.0, 90.0]);
    assert_eq!([60, 110, 170, 200].map(|x| s.pixel(x, 20)), [BLUE, BLUE, GREEN, RED]);
    s.key("ArrowLeft");
    s.key("End");
    assert_eq!([60, 110, 170, 209].map(|x| s.pixel(x, 20)), [BLUE, BLUE, BLUE, GREEN]);
}

#[test]
fn tabs_show_one_panel() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    let tab = |name: &str, x: i32| json!({"type": "FRAME", "name": name, "x": x, "width": 40, "height": 20, "fills": "#CCCCCC"});
    let panel = |name: &str, fill: &str| json!({"type": "RECTANGLE", "name": name, "width": 100, "height": 40, "fills": fill});
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Tabs", "x": 10, "y": 10, "width": 100, "height": 60, "fills": [], "behaviour": {"kind": "TABS"}, "children": [
        {"type": "FRAME", "name": "Bar", "width": 100, "height": 20, "fills": [], "children": [tab("One", 0), tab("Two", 50)]},
        {"type": "FRAME", "name": "Panels", "y": 20, "width": 100, "height": 40, "fills": [], "children": [panel("Two", "#0000FF"), panel("One", "#FF0000")]}]}));
    s.play();
    assert_eq!(s.pixel(50, 50), RED);
    s.click([70.0, 20.0]);
    assert_eq!(s.pixel(50, 50), BLUE);
    s.key("ArrowLeft");
    assert_eq!(s.pixel(50, 50), RED);
}

#[test]
fn an_accordion_keeps_one_fold_open() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    let fold = |y: i32, fill: &str, open: bool| {
        json!({"type": "FRAME", "name": "Fold", "y": y, "width": 100, "height": 40, "fills": [], "children": [
            {"type": "RECTANGLE", "name": "Header", "width": 100, "height": 20, "fills": "#CCCCCC"}, {"type": "RECTANGLE", "name": "Body", "y": 20, "width": 100, "height": 20, "fills": fill, "visible": open}]})
    };
    let id = s.make(json!({"type": "FRAME", "parent": screen, "name": "Folds", "width": 100, "height": 80, "fills": [], "behaviour": {"kind": "ACCORDION"}, "children": [fold(0, "#FF0000", true), fold(40, "#0000FF", false)]}));
    s.play();
    let now = |s: &mut Stage| [s.pixel(50, 30), s.pixel(50, 70)];
    assert_eq!(now(&mut s), [RED, WHITE]);
    s.click([50.0, 50.0]);
    assert_eq!(now(&mut s), [WHITE, BLUE]);
    s.click([50.0, 50.0]);
    assert_eq!(now(&mut s), [WHITE, WHITE]);
    s.ask("update_node", json!({"ids": [id], "set": {"behaviour": {"kind": "ACCORDION", "multiple": true}}}));
    s.play();
    s.click([50.0, 50.0]);
    assert_eq!(now(&mut s), [RED, BLUE]);
}

#[test]
fn a_select_opens_takes_an_item_and_closes() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    let item = |name: &str, y: i32| json!({"type": "FRAME", "name": "Item", "y": y, "width": 100, "height": 20, "fills": [], "children": [{"type": "TEXT", "characters": name}]});
    let text = s.ask("create_node", json!({"type": "FRAME", "parent": screen, "name": "Fruit", "x": 10, "y": 10, "width": 100, "height": 20, "fills": "#FF0000", "clipsContent": true, "behaviour": {"kind": "SELECT"}, "children": [
        {"type": "TEXT", "characters": "Choose", "ref": "text"}, {"type": "FRAME", "name": "Options", "y": 20, "width": 100, "height": 40, "fills": "#0000FF", "children": [item("Apple", 0), item("배", 20)]}]}))["refs"]["text"].clone();
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Behind", "x": 10, "y": 40, "width": 100, "height": 10, "fills": "#00FF00", "behaviour": {"kind": "CHECKBOX"}}));
    s.play();
    assert_eq!([45, 60].map(|y| s.pixel(100, y)), [GREEN, WHITE]);
    assert_eq!(s.click([100.0, 20.0])["controls"]["open"], 1);
    // Over what is drawn later, and past the frame that clips it.
    assert_eq!([45, 60].map(|y| s.pixel(100, y)), [BLUE, BLUE]);
    // Beside it closes.
    s.click([300.0, 200.0]);
    assert_ne!(s.pixel(100, 60), BLUE);
    s.key("Tab");
    let now = s.key("Enter");
    assert_eq!(now["controls"]["focus"]["box"][1], 30.0);
    s.key("ArrowDown");
    let now = s.key("Enter");
    assert_eq!((&now["controls"]["open"], &now["controls"]["focus"]["kind"]), (&json!(0), &json!("SELECT")));
    let player = s.d.player.as_mut().unwrap();
    let id = crate::api::find(&player.ed.doc, &mut player.ed.scene, text.as_str().unwrap()).unwrap();
    assert_eq!(&*player.node(id).unwrap().text().unwrap().characters, "배");
    s.key("Enter");
    assert_eq!((s.key("Escape")["controls"]["open"].clone(), s.key("x")["handled"].clone()), (json!(0), json!(false)));
}

#[test]
fn a_frame_of_the_page_can_be_the_dialog() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    s.make(json!({"type": "FRAME", "name": "Sure?", "x": 600, "width": 100, "height": 100, "fills": "#0000FF", "children": [{"type": "FRAME", "name": "Yes", "width": 40, "height": 20, "behaviour": {"kind": "BUTTON"}}]}));
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Delete", "x": 10, "y": 10, "width": 40, "height": 20, "behaviour": {"kind": "DIALOG", "parts": {"content": "Sure?"}}}));
    s.play();
    let now = s.click([20.0, 20.0]);
    assert_eq!((now["overlays"][0]["x"].as_f64(), &now["change"]["what"], &now["controls"]["stops"]), (Some(150.0), &json!("OVERLAY"), &json!(1)));
    let now = s.key("Escape");
    assert_eq!((now["overlays"].as_array().unwrap().len(), &now["change"]["what"]), (0, &json!("CLOSE")));
    assert_eq!(s.click([20.0, 20.0])["overlays"].as_array().unwrap().len(), 1);
}

#[test]
fn a_hint_is_there_while_the_pointer_is() {
    let mut s = Stage::new();
    let screen = s.screen.clone();
    s.make(json!({"type": "FRAME", "parent": screen, "name": "Help", "x": 10, "y": 10, "width": 40, "height": 20, "fills": "#FF0000", "clipsContent": false, "behaviour": {"kind": "TOOLTIP", "duration": 0}, "children": [
        {"type": "FRAME", "name": "Button", "width": 40, "height": 20, "fills": [], "behaviour": {"kind": "BUTTON"}}, {"type": "RECTANGLE", "name": "Tooltip", "y": 25, "width": 40, "height": 20, "fills": "#0000FF"}]}));
    s.play();
    assert_eq!(s.pixel(30, 45), WHITE);
    s.pointer("MOVE", [20.0, 20.0]);
    assert_eq!(s.pixel(30, 45), BLUE);
    s.pointer("LEAVE", [-1.0, -1.0]);
    assert_eq!(s.pixel(30, 45), WHITE);
}
