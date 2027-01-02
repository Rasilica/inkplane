use super::Project;
use std::cell::RefCell;

thread_local! {
    static AXES: RefCell<[super::SnapAxis;2]> = RefCell::default();
    static PROJECT: RefCell<Project> = RefCell::new(Project::default());
    static IO: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn prepare_snap() {
    IO.with_borrow(|mask| {
        PROJECT.with_borrow(|editor| AXES.set(editor.current().snap_targets(mask)))
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn snap(dx: i32, dy: i32, zoom: f64) -> usize {
    IO.with_borrow_mut(|io| {
        io.clear();
        AXES.with_borrow(|axes| {
            for (axis, delta) in axes.iter().zip([dx, dy]) {
                let (offset, guide) = axis.snap(delta, zoom).unwrap_or((delta, f64::NAN));
                io.extend_from_slice(&offset.to_le_bytes());
                io.extend_from_slice(&(guide as f32).to_le_bytes());
            }
        });
        io.as_ptr().addr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn blur(width: usize, height: usize, radius: usize) -> bool {
    IO.with_borrow_mut(|pixels| super::blur::filter(pixels, width, height, radius))
}

#[unsafe(no_mangle)]
pub extern "C" fn glass(
    width: usize,
    height: usize,
    pad: usize,
    blur: usize,
    refraction: u32,
    highlight: u32,
    radius: f32,
    ellipse: bool,
    light: u32,
    dispersion: u32,
    saturation: u32,
) -> bool {
    let (Ok(refraction), Ok(highlight), Ok(dispersion)) = (
        refraction.try_into(),
        highlight.try_into(),
        dispersion.try_into(),
    ) else {
        return false;
    };
    // 0 means the default 225 degrees; 1..=360 is the angle plus one.
    let light_angle = match light {
        0 => 225,
        1..=360 => (light - 1) as u16,
        _ => return false,
    };
    // 0 means the default 100 percent; 1..=201 is the percentage plus one.
    let saturation = match saturation {
        0 => 100,
        1..=201 => (saturation - 1) as u8,
        _ => return false,
    };
    let surface = super::glass::Surface {
        width,
        height,
        pad,
        blur,
        refraction,
        highlight,
        radius,
        ellipse,
        light_angle,
        dispersion,
        saturation,
    };
    IO.with_borrow_mut(|pixels| surface.filter(pixels))
}

// Only JS writes the input bytes, into a Rust-owned allocation of the requested length.
#[unsafe(no_mangle)]
pub extern "C" fn buffer(len: usize) -> usize {
    IO.with_borrow_mut(|io| {
        if len > super::MAX_COMMAND_BYTES {
            return 0;
        }
        if len != 0 {
            io.resize(len, 0);
        }
        io.as_ptr().addr()
    })
}

// The first state value: the whole document, or just what undo/redo changed.
#[derive(serde::Serialize)]
#[serde(untagged)]
enum ViewState<'a> {
    Full(&'a super::Document),
    Move {
        #[serde(rename = "move")]
        delta: (&'a [usize], i32, i32),
    },
    Replace {
        replace: Vec<(usize, &'a super::Layer)>,
    },
}

// `inverse` is the command that would revert the history step just taken.
fn view_state<'a>(doc: &'a super::Document, inverse: Option<&'a super::Command>) -> ViewState<'a> {
    use super::Command;
    let replace = |ids: &mut dyn ExactSizeIterator<Item = usize>| {
        // List up to 64 layers, or up to half the document; denser edits send it all.
        if ids.len() > 64 && ids.len() > doc.layers.len() / 2 {
            return ViewState::Full(doc);
        }
        ViewState::Replace {
            replace: ids.map(|i| (i, &doc.layers[i])).collect(),
        }
    };
    if doc.layout.is_some() {
        return ViewState::Full(doc);
    }
    match inverse {
        // The inverse moves back, so negate to get the delta just applied.
        Some(Command::Move(ids, dx, dy)) => ViewState::Move {
            delta: (ids, -dx, -dy),
        },
        Some(Command::Exchange(changes)) => replace(&mut changes.iter().map(|c| c.0)),
        Some(Command::Swap(i, j)) => replace(&mut [*i, *j].into_iter()),
        Some(Command::Visibility(i)) if doc.layers[*i].group.is_none() => {
            replace(&mut [*i].into_iter())
        }
        Some(Command::Regroup(ids, _)) => replace(&mut ids.iter().copied()),
        _ => ViewState::Full(doc),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn apply(ack_only: bool, layer_index: i32) -> usize {
    IO.with_borrow_mut(|io| {
        PROJECT.with_borrow_mut(|project| {
            let Ok(s) = std::str::from_utf8(io) else {
                return 0;
            };
            if project.apply(s).is_err() {
                return 0;
            }
            // A successful translation needs no full document transfer.
            if ack_only {
                return 1;
            }
            let editor = project.current();
            // -2 requests compact history, -3 a new edit that pushed history, -1 a full document.
            let inverse = match (layer_index, s) {
                (-2, r#""undo""#) => editor.future.last(),
                (-2, r#""redo""#) | (-3, _) => editor.past.back(),
                _ => None,
            };
            io.clear();
            if let Some(layer) = editor.doc.layers.get(layer_index as usize) {
                return match serde_json::to_writer(&mut *io, layer) {
                    Ok(()) => io.len(),
                    Err(_) => 0,
                };
            }
            let state = (
                view_state(&editor.doc, inverse),
                !editor.past.is_empty(),
                !editor.future.is_empty(),
                project.active,
                project.len_frames(),
            );
            if serde_json::to_writer(&mut *io, &state).is_err() {
                return 0;
            }
            io.len()
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn pick(x: f64, y: f64) -> i32 {
    PROJECT.with_borrow(|project| project.current().hit(x, y).map_or(-1, |i| i as i32))
}

// Short labels rarely justify copying. On long repeated text, overlapping
// comparisons can take quadratic time. Use str's substring search there.
fn matches_layer_text(text: &str, folded: &str) -> bool {
    if folded.is_empty() || text.len() < folded.len() {
        return folded.is_empty();
    }
    if text.len() <= 32 || folded.len() <= 4 {
        return text
            .as_bytes()
            .windows(folded.len())
            .any(|w| w.eq_ignore_ascii_case(folded.as_bytes()));
    }
    let mut copy = [0u8; super::MAX_TEXT_BYTES];
    let bytes = &mut copy[..text.len()];
    bytes.copy_from_slice(text.as_bytes());
    bytes.make_ascii_lowercase();
    std::str::from_utf8(bytes)
        .expect("folded UTF-8")
        .contains(folded)
}

// Reads a query of `len` bytes from IO and replaces it with at most nine matching
// layer indices (LE u32), searching downwards from `before`.
#[unsafe(no_mangle)]
pub extern "C" fn find_layers(before: usize, len: usize) -> i32 {
    IO.with_borrow_mut(|io| {
        // The query is copied to the stack so that IO can hold the reply.
        let mut query = [0; 320];
        let (Some(query), Some(input)) = (query.get_mut(..len), io.get(..len)) else {
            return -1;
        };
        query.copy_from_slice(input);
        query.make_ascii_lowercase();
        let Ok(query) = std::str::from_utf8(query) else {
            return -1;
        };
        let has = |s: &str| matches_layer_text(s, query);
        io.clear();
        PROJECT.with_borrow(|project| {
            let layers = &project.current().doc.layers;
            let found = layers[..before.min(layers.len())]
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, l)| {
                    !l.hidden
                        && (query.is_empty()
                            || l.name.as_deref().is_some_and(has)
                            || l.kind == super::Kind::Text && has(&l.text))
                })
                .take(9);
            for (index, _) in found {
                io.extend_from_slice(&(index as u32).to_le_bytes());
            }
        });
        (io.len() / 4) as i32
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn snapshot() -> usize {
    IO.with_borrow_mut(|io| {
        PROJECT.with_borrow(|project| {
            io.clear();
            if serde_json::to_writer(&mut *io, &project.snapshot()).is_err() {
                return 0;
            }
            io.len()
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn destination(index: usize, x: f64, y: f64) -> i32 {
    PROJECT.with_borrow(|p| p.destination(index, x, y).map_or(-1, |n| n as i32))
}

#[unsafe(no_mangle)]
pub extern "C" fn responsive(index: usize, width: u32, x: f64, y: f64, hit: bool) -> i32 {
    PROJECT.with_borrow(|p| {
        let Some(mut frame) = p.frame(index).cloned() else {
            return -1;
        };
        if !matches!(width, 390 | 768 | 1440)
            || frame
                .edit(super::Command::Paper(
                    width,
                    frame.height,
                    frame.background.clone(),
                ))
                .is_err()
        {
            return -1;
        }
        if hit {
            return frame
                .layers
                .iter()
                .rev()
                .find(|l| l.contains(x, y))
                .and_then(|l| p.jump_target(index, l.jump))
                .map_or(-1, |n| n as i32);
        }
        IO.with_borrow_mut(|io| {
            io.clear();
            if serde_json::to_writer(&mut *io, &frame).is_err() {
                return -1;
            }
            io.len() as i32
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn preview(index: usize) -> usize {
    PROJECT.with_borrow(|p| {
        IO.with_borrow_mut(|io| {
            let Some(frame) = p.frame(index) else {
                return 0;
            };
            io.clear();
            if serde_json::to_writer(&mut *io, frame).is_err() {
                return 0;
            }
            io.len()
        })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn batch(index: usize) -> i32 {
    PROJECT.with_borrow(|p| {
        IO.with_borrow_mut(|io| {
            if p.batch(index, io) {
                let len = io.len();
                let frame = p.frame(index).unwrap();
                io.extend_from_slice(&frame.width.to_le_bytes());
                io.extend_from_slice(&frame.height.to_le_bytes());
                io.extend_from_slice(frame.background.as_bytes());
                len as i32
            } else {
                -1
            }
        })
    })
}

// Library entries are standalone. Links only acquire meaning in the target frame.
#[unsafe(no_mangle)]
pub extern "C" fn valid_asset() -> bool {
    IO.with_borrow(|bytes| {
        serde_json::from_slice::<super::Layer>(bytes).is_ok_and(|l| l.valid_asset())
    })
}

#[cfg(test)]
mod history_tests {
    use super::{IO, apply};
    use serde_json::{Value, json};

    fn send(command: Value, index: i32) -> Value {
        IO.with_borrow_mut(|io| *io = serde_json::to_vec(&command).unwrap());
        let len = apply(false, index);
        assert!(len > 0);
        IO.with_borrow(|io| serde_json::from_slice(&io[..len]).unwrap())
    }
    fn open_frame() {
        let rect = json!({"kind":"rect","x":10,"y":20,"w":24,"h":30,"color":"#123456"});
        let other = json!({"kind":"ellipse","x":70,"y":80,"w":24,"h":30,"color":"#BB0000"});
        send(
            json!({"open":{"version":1,"width":640,"height":480,"background":"#FFFFFF","layers":[rect,other]}}),
            -1,
        );
    }

    #[test]
    fn layer_search_matches_mixed_case_and_repeated_prefixes() {
        let text = "Aa".repeat(512);
        let mixed = "다이얼 🎛 / Stereo".repeat(40);
        for s in ["", "AaBb 🎛", &text, &mixed] {
            for needle in [
                "",
                "🎛",
                "Aa",
                "aab",
                "얼 🎛 / sTEREO",
                &"a".repeat(79),
                &("a".repeat(79) + "b"),
            ] {
                let folded = needle.to_ascii_lowercase();
                assert_eq!(
                    super::matches_layer_text(s, &folded),
                    s.to_ascii_lowercase().contains(&folded)
                );
            }
        }
    }

    #[test]
    fn find_pages_visible_names_and_text_into_a_small_buffer() {
        let mut layers: Vec<_>=(0..20).map(|i|json!({"kind":"rect","x":i,"y":0,"w":2,"h":3,"color":"#001122","name":format!("Dial / {i}")})).collect();
        layers[18]["hidden"] = json!(true);
        layers.push(json!({"kind":"text","x":1,"y":1,"w":10,"h":18,"color":"#123456","text":"다이얼 FM 🎛","name":"Panel"}));
        send(
            json!({"open":{"version":1,"width":500,"height":400,"background":"#ffffff","layers":layers}}),
            -1,
        );
        let find = |before, query: &str| {
            IO.with_borrow_mut(|v| *v = query.as_bytes().to_vec());
            let count = super::find_layers(before, query.len());
            IO.with_borrow(|v| {
                assert!((0..=9).contains(&count));
                assert_eq!(v.len(), count as usize * 4);
                v.as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| u32::from_le_bytes(*b))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(find(usize::MAX, ""), [20, 19, 17, 16, 15, 14, 13, 12, 11]);
        assert_eq!(find(21, "DIAL"), [19, 17, 16, 15, 14, 13, 12, 11, 10]);
        assert_eq!(find(11, "dial / 1"), [10, 1]);
        for q in ["Panel", "이얼 fm", "🎛"] {
            assert_eq!(find(21, q), [20]);
        }
        assert!(find(0, "").is_empty());
        assert!(find(100, "/ 18").is_empty());
        assert!(find(21, "none").is_empty());
        IO.with_borrow_mut(|v| *v = vec![255]);
        assert_eq!(super::find_layers(21, 1), -1);
        assert_eq!(super::find_layers(21, 2), -1);
        IO.with_borrow_mut(|v| *v = vec![b'a'; 321]);
        assert_eq!(super::find_layers(21, 321), -1);
        assert_eq!(find(21, "dial / 19"), [19]);
    }

    #[test]
    fn appearance_returns_only_changed_layers() {
        open_frame();
        let cmd = json!({"appearance":{"to":[0,1],"color":"#123456","stroke":0,"style":{}}});
        let next = send(cmd, -3);
        assert_eq!(next[0]["replace"].as_array().unwrap().len(), 1);
        assert_eq!(next[0]["replace"][0][0], 1);
        assert_eq!(next[0]["replace"][0][1]["color"], "#123456");
        assert_eq!(
            send(json!("undo"), -2)[0]["replace"][0][1]["color"],
            "#BB0000"
        );
        assert_eq!(send(json!("redo"), -2), next);
    }

    #[test]
    fn compact_history_moves_and_replaces_current_layers() {
        open_frame();
        send(json!({"move":[[0],12,-3]}), -1);
        let undo = send(json!("undo"), -2);
        assert_eq!(undo, json!([{"move":[[0],-12,3]},false,true,0,1]));
        assert_eq!(
            send(json!("redo"), -2),
            json!([{"move":[[0],12,-3]},true,false,0,1])
        );
        let current = send(json!({"visibility":1}), -1);
        let mut next = current[0]["layers"][0].clone();
        next["color"] = json!("#CC8276");
        send(json!({"set":[0,next]}), -1);
        assert_eq!(
            send(json!("undo"), -2)[0],
            json!({"replace":[[0,current[0]["layers"][0]]]})
        );
        assert_eq!(send(json!("redo"), -2)[0], json!({"replace":[[0,next]]}));
        let old = send(json!("undo"), -1);
        assert_eq!(old[0], current[0]);
        let shown = send(json!("undo"), -2);
        assert_eq!(shown[0]["replace"][0][1]["hidden"], false);
        let swap = send(json!({"swap":[1,0]}), -1);
        assert_eq!(
            send(json!("undo"), -2)[0]["replace"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        let both = send(json!("redo"), -2);
        for pair in both[0]["replace"].as_array().unwrap() {
            assert_eq!(
                pair[1],
                swap[0]["layers"][pair[0].as_u64().unwrap() as usize]
            );
        }
    }

    #[test]
    fn compact_history_falls_back_for_structural_changes_and_layout() {
        open_frame();
        send(json!({"group":[0,1]}), -1);
        assert_eq!(
            send(json!("undo"), -2)[0]["replace"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            send(json!("redo"), -2)[0]["replace"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        send(json!({"visibility":0}), -1);
        assert_eq!(send(json!("undo"), -2)[0]["layers"][1]["hidden"], false);
        send(json!({"delete":[0,1]}), -1);
        assert_eq!(
            send(json!("undo"), -2)[0]["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        send(
            json!({"layout":{"axis":"row","inner":"column","align":"center","gap":10,"padding":10}}),
            -1,
        );
        let result = send(json!({"swap":[0,1]}), -2);
        assert_eq!(result[0]["version"], 1);
        assert_eq!(
            send(json!("undo"), -2)[0]["layers"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(send(json!("redo"), -2), result);
    }

    #[test]
    fn sparse_edits_scale_with_the_document() {
        let layer = json!({"kind":"rect","x":2,"y":4,"w":22,"h":13,"color":"#91aaaa"});
        for (count, compact) in [(65, true), (66, false)] {
            let to: Vec<_> = (0..count).collect();
            let frame = json!({"version":1,"width":200,"height":200,"background":"#FFFFFF","layers":vec![layer.clone();130]});
            let paint = json!({"appearance":{"to":to,"color":"#ac3210","stroke":0,"style":{}}});
            send(json!({"open":frame}), -1);
            let result = send(paint, -3);
            let undone = send(json!("undo"), -2);
            let redone = send(json!("redo"), -2);
            assert_eq!(result, redone);
            for data in [&result, &undone] {
                assert_eq!(data[0]["replace"].is_array(), compact);
                let size = if compact { count } else { 130 };
                let key = if compact { "replace" } else { "layers" };
                assert_eq!(data[0][key].as_array().unwrap().len(), size);
            }
            assert_eq!(
                send(json!("undo"), -1)[0]["layers"]
                    .as_array()
                    .unwrap()
                    .len(),
                130
            );
        }
    }

    #[test]
    fn compact_replies_are_bounded_and_old_callers_still_work() {
        for count in [64, 65] {
            let l = json!({"kind":"rect","x":0,"y":0,"w":10,"h":10,"color":"#AABBCC","link":["style","tag"],"style":{"opacity":80}});
            let frame = json!({"version":1,"width":200,"height":100,"background":"#FFFFFF","layers":vec![l.clone();count]});
            send(json!({"open":frame}), -1);
            let mut next = l.clone();
            next["color"] = json!("#123456");
            send(json!({"set":[0,next]}), -1);
            let undone = send(json!("undo"), -2);
            if count == 64 {
                assert_eq!(undone[0]["replace"].as_array().unwrap().len(), 64);
                assert!(
                    undone[0]["replace"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|pair| pair[1]["color"] == "#AABBCC")
                );
            } else {
                assert_eq!(undone[0]["layers"].as_array().unwrap().len(), 65);
            }
            assert_eq!(send(json!("redo"), 3)["color"], "#123456");
            assert_eq!(send(json!("undo"), -1)[0]["layers"][3]["color"], "#AABBCC");
        }
    }

    #[test]
    fn history_remains_consistent_across_buffer_users_and_invalid_input() {
        open_frame();
        assert_eq!(super::buffer(50_000_010), 0);
        IO.with_borrow_mut(|io| *io = vec![255]);
        assert_eq!(apply(false, -2), 0);
        IO.with_borrow_mut(|io| *io = br#""undo""#.to_vec());
        assert_eq!(apply(false, -2), 0);
        IO.with_borrow_mut(|io| *io = br#"{"move":[[0],15,6]}"#.to_vec());
        assert_eq!(apply(true, -1), 1);
        assert_eq!(super::pick(26., 27.), 0);
        assert_eq!(super::destination(0, 26., 27.), -1);
        assert_ne!(super::buffer(2), 0);
        IO.with_borrow_mut(|io| io.copy_from_slice(&[1, 0]));
        super::prepare_snap();
        assert_ne!(super::snap(1, 1, 1.), 0);
        assert!(super::batch(0) > 0);
        assert_eq!(super::batch(1), -1);
        assert!(super::preview(0) > 0);
        assert_eq!(super::preview(1), 0);
        assert!(super::snapshot() > 0);
        let snapshot: Value = IO.with_borrow(|io| serde_json::from_slice(io).unwrap());
        assert_eq!(snapshot["frames"][0]["layers"][0]["x"], 25);
        assert_eq!(send(json!("undo"), -2)[0], json!({"move":[[0],-15,-6]}));
        assert_eq!(super::pick(11., 21.), 0);
    }
}
