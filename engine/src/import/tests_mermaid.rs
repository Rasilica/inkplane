use super::{mermaid::read, tests_drawio::{accepted, all}};
use serde_json::Value;

fn named<'a>(layers: &'a [Value], name: &str) -> &'a Value {
    all(layers).into_iter().find(|l| l["name"] == name).unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn flowchart_shapes_links_and_subgraphs() {
    let text = "---\ntitle: T\n---\nflowchart TD\n a[A] --> b(B) & c{C}\n b -- yes --> d((D))\n c -.->|no| d\n d ==> a\n subgraph s [Group]\n direction LR\n e([E]) --x f[[F]]\n end\n d --- e\n g@{ shape: hex, label: \"x #quot;y#quot;\" }\n style a fill:#f00\n click a go";
    let drawing = read(text).unwrap();
    assert_eq!((drawing.pages[0].0.as_str(), drawing.skipped.len()), ("T", 0));
    let layers = &drawing.pages[0].1;
    let at = |name: &str, key: &str| named(layers, name)["children"][0][key].as_f64().unwrap();
    assert!(at("A", "y") < at("B", "y") && at("B", "y") < at("D", "y"));
    let words = |name: &str| named(layers, name)["children"][1]["y"].as_f64().unwrap();
    assert_eq!(words("B"), words("C"));
    assert!(at("E", "x") < at("F", "x"));
    assert_eq!(named(layers, "A")["children"][0]["fills"], "#ff0000");
    assert_eq!(named(layers, "B → D")["children"][2]["characters"], "yes");
    assert_eq!(named(layers, "C → D")["children"][0]["dashPattern"][0], 4);
    assert_eq!(named(layers, "x \"y\"")["children"][1]["characters"], "x \"y\"");
    accepted(drawing);
}

#[test]
fn many_nodes_are_fast_and_apart() {
    let mut text = "graph LR\n".to_owned();
    for i in 1..500 {
        text += &format!("n{} --> n{i}\nn{i} --> n{}\n", i / 3, (i * 7) % 500);
    }
    let started = std::time::Instant::now();
    let drawing = read(&text).unwrap();
    assert!(started.elapsed().as_secs_f64() < 2.0);
    let boxes: Vec<_> = drawing.pages[0].1.iter().filter_map(|g| g["children"][0]["width"].as_f64().map(|w| (g["children"][0]["x"].as_f64().unwrap(), g["children"][0]["y"].as_f64().unwrap(), w))).collect();
    for (i, a) in boxes.iter().enumerate() {
        assert!(boxes[i + 1..].iter().all(|b| a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || (a.1 - b.1).abs() > 30.0));
    }
    assert_eq!(boxes.len(), 500);
}

#[test]
fn sequence_messages_notes_and_blocks() {
    let text = "sequenceDiagram\n autonumber\n actor a as Ann\n participant b\n a->>+b: hi\n Note over a,b: n\n loop x\n b-->>-a: ok\n else y\n b-xb: self\n end";
    let drawing = read(text).unwrap();
    let layers = &drawing.pages[0].1;
    named(layers, "Ann → b");
    named(layers, "Note");
    named(layers, "loop x");
    assert!(all(layers).iter().any(|l| l["characters"] == "1. hi"));
    accepted(drawing);
}

#[test]
fn unknown_and_damaged_input() {
    assert_eq!(read("gantt\n x").unwrap_err(), "this kind of Mermaid diagram is not supported: gantt");
    assert!(read("graph TD\n subgraph a\n subgraph a\n end\n end").is_err());
    let good = "flowchart TD\n a[\"A\"] -- t --> b{{B}} & c\n subgraph s\n d\n end\n c@{ shape: cyl }".as_bytes();
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = |most: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % most as u64) as usize
    };
    for round in 0..2000 {
        let mut bad = good.to_vec();
        if round % 2 == 0 {
            bad.truncate(next(good.len()));
        } else {
            for _ in 0..=next(4) {
                let at = next(good.len());
                bad[at] = next(256) as u8;
            }
        }
        let _ = read(&String::from_utf8_lossy(&bad));
    }
}

/// Boxes of the flowchart nodes as (x, y, width, height), by name.
fn frame(layers: &[Value], name: &str) -> [f64; 4] {
    let shape = &named(layers, name)["children"][0];
    ["x", "y", "width", "height"].map(|k| shape[k].as_f64().unwrap())
}

fn points(layers: &[Value], name: &str) -> Vec<(f64, f64)> {
    let network = &named(layers, name)["children"][0]["vectorNetwork"];
    let network = if network.is_null() { &named(layers, name)["vectorNetwork"] } else { network };
    network["vertices"].as_array().unwrap().iter().map(|v| (v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap())).collect()
}

#[test]
fn long_and_parallel_edges_keep_clear() {
    let drawing = read("flowchart TD\n A-->B-->C\n A-->C\n C-->D\n C-->D\n D-->C\n D-->D").unwrap();
    let layers = &drawing.pages[0].1;
    let [x, y, w, h] = frame(layers, "B");
    for pair in points(layers, "A → C").windows(2) {
        for step in 0..=100 {
            let t = f64::from(step) / 100.0;
            let p = (pair[0].0 + (pair[1].0 - pair[0].0) * t, pair[0].1 + (pair[1].1 - pair[0].1) * t);
            assert!(!(p.0 > x && p.0 < x + w && p.1 > y && p.1 < y + h), "{p:?} is in B");
        }
    }
    let same: Vec<_> = all(layers).into_iter().filter(|l| l["name"] == "C → D").map(|l| points(std::slice::from_ref(l), "C → D")).collect();
    assert_eq!(same.len(), 2);
    assert_ne!(same[0], same[1]);
    accepted(drawing);
    prefixes("flowchart TD\n a[\"A\"] -- t --> b{{B}} & c\n subgraph s\n d\n end\n d --> d");
}

fn apart(boxes: &[[f64; 4]]) {
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1], "{a:?} {b:?}");
        }
    }
}

/// No prefix of a sample makes the reader panic.
fn prefixes(sample: &str) {
    for (at, _) in sample.char_indices() {
        let _ = read(&sample[..at]);
    }
}

#[test]
fn actors_and_room_for_long_messages() {
    let text = "sequenceDiagram\n actor a as Ann\n participant b\n participant c\n a->>b: a very long message that does not fit between two ordinary columns\n b->>b: a long message to itself as well, longer than a column\n b->>c: ok";
    let drawing = read(text).unwrap();
    let layers = &drawing.pages[0].1;
    assert_eq!(named(layers, "Ann")["children"].as_array().unwrap().len(), 3);
    assert_eq!(named(layers, "Ann")["children"][0]["type"], "ELLIPSE");
    for words in all(layers).into_iter().filter(|l| l["characters"].as_str().is_some_and(|c| c.starts_with("a "))) {
        let (x, w) = (words["x"].as_f64().unwrap(), words["width"].as_f64().unwrap());
        let lines: Vec<_> = all(layers).into_iter().filter(|l| l["name"] == "Lifeline").map(|l| l["vectorNetwork"]["vertices"][0]["x"].as_f64().unwrap()).collect();
        assert!(lines.iter().all(|line| *line <= x || *line >= x + w), "{words} crosses {lines:?}");
    }
    accepted(drawing);
    prefixes(text);
}

#[test]
fn state_diagrams() {
    let text = "stateDiagram-v2\n direction LR\n [*] --> Still\n state \"Is moving\" as Moving\n Still --> Moving : go\n state Moving {\n [*] --> slow\n slow --> fast\n }\n state f <<fork>>\n state c <<choice>>\n Moving --> f\n f --> c\n c --> [*]\n note right of Still : resting\n note left of c\n two\n lines\n end note";
    let drawing = read(text).unwrap();
    assert!(drawing.skipped.is_empty(), "{:?}", drawing.skipped);
    let layers = &drawing.pages[0].1;
    let [still, moving, slow, fast] = ["Still", "Is moving", "slow", "fast"].map(|n| frame(layers, n));
    apart(&[still, moving]);
    apart(&[slow, fast]);
    assert!(still[0] < moving[0] && slow[0] >= moving[0] && fast[0] + fast[2] <= moving[0] + moving[2]);
    named(layers, "Still → Is moving");
    assert!(all(layers).iter().any(|l| l["characters"] == "two\nlines"));
    accepted(drawing);
    prefixes(text);
}

/// The first box of each named group.
fn frames(layers: &[Value], names: &[&str]) -> Vec<[f64; 4]> {
    names.iter().map(|n| frame(layers, n)).collect()
}

#[test]
fn class_diagrams() {
    let text = "classDiagram\n direction TB\n class Animal {\n <<interface>>\n +String name\n +eat() void\n }\n class Box~T~\n Animal <|-- Dog\n Dog *-- \"1\" Tail : has\n Dog o-- \"many\" Toy\n Dog --> Box\n Dog ..> Toy\n Dog ..|> Animal\n Tail -- Toy\n Tail .. Box\n Dog : -int age";
    let drawing = read(text).unwrap();
    assert!(drawing.skipped.is_empty(), "{:?}", drawing.skipped);
    let layers = &drawing.pages[0].1;
    apart(&frames(layers, &["Animal", "Dog", "Box<T>", "Tail", "Toy"]));
    for words in ["«interface»", "+String name", "+eat() void", "-int age", "many", "has"] {
        assert!(all(layers).iter().any(|l| l["characters"] == words), "{words}");
    }
    accepted(drawing);
    prefixes(text);
}

#[test]
fn entity_diagrams() {
    let text = "erDiagram\n CUSTOMER ||--o{ ORDER : places\n ORDER }|..|{ ITEM : has\n CUSTOMER |o--o| CARD : owns\n CUSTOMER {\n string name PK \"the name\"\n int age\n }";
    let drawing = read(text).unwrap();
    assert!(drawing.skipped.is_empty(), "{:?}", drawing.skipped);
    let layers = &drawing.pages[0].1;
    apart(&frames(layers, &["CUSTOMER", "ORDER", "ITEM", "CARD"]));
    assert!(all(layers).iter().any(|l| l["characters"] == "the name"));
    accepted(drawing);
    prefixes(text);
}

#[test]
fn pie_charts() {
    let text = "pie showData title Pets\n \"Dogs\" : 3\n \"Cats\" : 1";
    let drawing = read(text).unwrap();
    let layers = &drawing.pages[0].1;
    assert!(named(layers, "Dogs")["arcData"]["endingAngle"].as_f64().unwrap() > 3.0);
    assert!(all(layers).iter().any(|l| l["characters"] == "Cats [1] 25.0%"));
    assert!(read("pie\n a : x").is_err() && read("pie\n a : -1").is_err());
    accepted(drawing);
    prefixes(text);
}

#[test]
fn mind_maps_and_markdown() {
    let text = "mindmap\n root((mind map))\n  Origins\n   Long history\n   ::icon(fa fa-book)\n  Research\n   On effectiveness\n  Tools\n   [Pen]";
    let drawing = read(text).unwrap();
    let layers = &drawing.pages[0].1;
    let names = ["mind map", "Origins", "Long history", "Research", "On effectiveness", "Tools", "Pen"];
    let boxes = frames(layers, &names);
    apart(&boxes);
    assert!(boxes[1][0] > boxes[0][0] && boxes[3][0] < boxes[0][0]);
    accepted(drawing);
    prefixes(text);
    let bold = read("flowchart TD\n a[\"`**bold** and *it* * x`\"]").unwrap();
    let words = &bold.pages[0].1[0]["children"][1];
    assert_eq!(words["characters"], "bold and it * x");
    assert_eq!(words["styledRanges"], serde_json::json!([{"start": 0, "end": 4, "fontWeight": 700}, {"start": 9, "end": 11, "italic": true}]));
    accepted(bold);
}
