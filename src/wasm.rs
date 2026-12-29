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
            io.clear();
            let editor = project.current();
            if let Some(layer) = editor.doc.layers.get(layer_index as usize) {
                return match serde_json::to_writer(&mut *io, layer) {
                    Ok(()) => io.len(),
                    Err(_) => 0,
                };
            }
            let state = (
                &editor.doc,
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
        serde_json::from_slice::<super::Layer>(bytes)
            .is_ok_and(|l| l.valid() && l.group.is_none() && l.link.is_none() && l.image.is_none())
    })
}
