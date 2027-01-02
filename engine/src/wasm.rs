//! The engine for a browser. The page writes into `input`, calls a function and reads `out`.
//! Everything runs in a worker, so one thread owns the state.

use crate::{
    api::Session,
    browser_file::HostFile,
    desk::Desk,
    doc::Result,
    fig::{self, Contents, Opened, Source},
    text::Fonts,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::{self, Write},
    sync::Arc,
};

#[link(wasm_import_module = "host")]
unsafe extern "C" {
    fn dispatch(index: usize, level: u8, wide: bool, at: *const u8, len: usize) -> bool;
    /// Take the next bytes of a file being saved.
    fn write(at: *const u8, len: usize);
    /// Take the reason of a crash.
    fn crashed(at: *const u8, len: usize);
}

struct HostOut;

impl Write for HostOut {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // SAFETY: the host copies the bytes before it returns.
        unsafe { write(buf.as_ptr(), buf.len()) };
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Host {
    desk: Desk,
    /// Documents of other tabs.
    parked: BTreeMap<u32, Desk>,
    input: Vec<u8>,
    out: Vec<u8>,
    /// Prefix unique to this run of the window's engine.
    token: String,
}

impl Host {
    /// Continue with another document. Libraries stay open.
    fn show(&mut self, session: Session) {
        let mut desk = Desk::new(session);
        desk.follow(&mut self.desk);
        // A new document can reuse every layer id of the one this window had before.
        desk.session.token = format!("{}-{}", self.token, desk.session.ed.doc.version());
        self.desk = desk;
    }

    /// Put the document in sight away as tab `from` and show the one of tab `to`, or an empty one.
    fn switch(&mut self, from: u32, to: u32) {
        let place = Desk::new(Session::blank(self.desk.fonts()));
        let mut before = std::mem::replace(&mut self.desk, place);
        match self.parked.remove(&to) {
            Some(mut desk) => {
                desk.follow(&mut before);
                self.desk = desk;
            }
            None => {
                self.desk.follow(&mut before);
                self.desk.session.token = format!("{}-{}", self.token, self.desk.session.ed.doc.version());
            }
        }
        self.parked.insert(from, before);
    }
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::new(Host { desk: Desk::new(Session::blank(Fonts::new(false))), parked: BTreeMap::new(), input: Vec::new(), out: Vec::new(), token: String::new() });
}

/// Run `f` with what the page wrote. Returns 1 when `out` holds a result, 0 for an error text.
fn run(f: impl FnOnce(&mut Desk, Vec<u8>) -> Result<Vec<u8>>) -> i32 {
    run_host(|host, input| f(&mut host.desk, input))
}

fn run_host(f: impl FnOnce(&mut Host, Vec<u8>) -> Result<Vec<u8>>) -> i32 {
    HOST.with_borrow_mut(|host| {
        let input = std::mem::take(&mut host.input);
        let done = f(host, input);
        let is_ok = done.is_ok();
        host.out = done.unwrap_or_else(String::into_bytes);
        i32::from(is_ok)
    })
}

fn words(input: &[u8]) -> Result<&str> {
    std::str::from_utf8(input).map_err(|_| "the text is not UTF-8".into())
}

fn shown(value: &Value) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|e| e.to_string())
}

/// Has to be called first, with a text unique to this window in `input`.
#[unsafe(no_mangle)]
pub extern "C" fn start() -> i32 {
    std::panic::set_hook(Box::new(|info| {
        let text = info.to_string();
        // SAFETY: the host copies the text before it returns.
        unsafe { crashed(text.as_ptr(), text.len()) };
    }));
    run_host(|host, token| {
        host.token = words(&token)?.to_owned();
        host.desk.session.token.clone_from(&host.token);
        Ok(Vec::new())
    })
}

/// Make room for `len` bytes and say where to write them.
#[unsafe(no_mangle)]
pub extern "C" fn input(len: usize) -> *mut u8 {
    HOST.with_borrow_mut(|host| {
        host.input = vec![0; len];
        host.input.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn out() -> *const u8 {
    HOST.with_borrow(|host| host.out.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn out_len() -> usize {
    HOST.with_borrow(|host| host.out.len())
}

#[unsafe(no_mangle)]
pub extern "C" fn font() -> i32 {
    run(|desk, data| {
        desk.add_font(data)?;
        Ok(Vec::new())
    })
}

/// 1 when something shown since the last font was added has a character that no font has.
#[unsafe(no_mangle)]
pub extern "C" fn lacks() -> i32 {
    HOST.with_borrow(|host| i32::from(host.desk.lacks_letters()))
}

#[unsafe(no_mangle)]
pub extern "C" fn switch_tab(from: u32, to: u32) -> i32 {
    run_host(|host, _| {
        host.switch(from, to);
        Ok(Vec::new())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn close_tab(key: u32) -> i32 {
    run_host(|host, _| {
        host.parked.remove(&key);
        Ok(Vec::new())
    })
}

/// Start an empty document.
#[unsafe(no_mangle)]
pub extern "C" fn blank() -> i32 {
    run_host(|host, _| {
        host.show(Session::blank(host.desk.fonts()));
        Ok(Vec::new())
    })
}

/// Open the host's file 0 of `size` bytes. With `base`, that file holds only what changed since
/// the host's file 1 of `base` bytes.
#[unsafe(no_mangle)]
pub extern "C" fn open(size: f64, base: f64) -> i32 {
    run_host(|host, _| {
        let opened = host_file(size, base)?;
        host.show(Session::new(opened, host.desk.fonts()));
        Ok(Vec::new())
    })
}

fn host_file(size: f64, base: f64) -> Result<Opened> {
    host_files(0, size, base)
}

fn host_files(file: u32, size: f64, base: f64) -> Result<Opened> {
    let source = Arc::new(HostFile { file, size: size as u64 });
    match base > 0.0 {
        true => fig::open_over(source, Arc::new(HostFile { file: file + 1, size: base as u64 })),
        false => fig::open(source),
    }
}

/// Open a library whose name is in `input`. Its files are the host's `file` and, with `base`, the
/// one after it, as for [`open`]. Without a size, a design of the first Inkplane follows the name.
#[unsafe(no_mangle)]
pub extern "C" fn open_library(file: u32, size: f64, base: f64) -> i32 {
    run_host(|host, input| {
        let input = words(&input)?;
        let (name, session) = match input.split_once('\n') {
            Some((name, design)) => (name, Session::from_design(design, host.desk.fonts())?),
            None => (input, Session::new(host_files(file, size, base)?, host.desk.fonts())),
        };
        host.desk.session.ed.libraries.add(name, session)?;
        Ok(Vec::new())
    })
}

/// Close the library named in `input`.
#[unsafe(no_mangle)]
pub extern "C" fn close_library() -> i32 {
    run(|desk, input| {
        desk.session.ed.libraries.remove(words(&input)?);
        Ok(Vec::new())
    })
}

/// One step of sharing the document, given as `name\ndata`. The answer is a note and messages,
/// each after its length.
#[unsafe(no_mangle)]
pub extern "C" fn share() -> i32 {
    run(|desk, input| {
        let cut = input.iter().position(|b| *b == b'\n').ok_or("the step has no data")?;
        let step = words(&input[..cut])?;
        Ok(desk.as_drawn("share", |desk| desk.share_step(step, &input[cut + 1..]))?.pack())
    })
}

/// One step of running a script on a copy of the document, given as `name\ndata`.
#[unsafe(no_mangle)]
pub extern "C" fn script() -> i32 {
    run(|desk, input| {
        let cut = input.iter().position(|b| *b == b'\n').ok_or("the step has no data")?;
        let step = words(&input[..cut])?;
        desk.as_drawn("script", |desk| desk.script_step(step, &input[cut + 1..]))
    })
}

/// Load the shared document again from the files of [`open`], which hold it as it was at `seq`.
#[unsafe(no_mangle)]
pub extern "C" fn share_load(size: f64, base: f64, seq: f64) -> i32 {
    run(|desk, _| Ok(desk.as_drawn("share", |desk| desk.share_load(host_file(size, base)?, seq as u64))?.pack()))
}

/// Send the shared document to the host as the room has it, like [`save`].
#[unsafe(no_mangle)]
pub extern "C" fn save_shared(light: i32) -> i32 {
    run(|desk, _| desk.save_shared(if light == 0 { Contents::Everything } else { Contents::Changes }, HostOut).map(|_| Vec::new()))
}

/// Open file 0 as an editable SVG. Keep the current document until the import succeeds.
#[unsafe(no_mangle)]
pub extern "C" fn open_svg(size: f64) -> i32 {
    run_host(|host, input| {
        crate::import::svg::check_size(size as usize)?;
        let mut bytes = vec![0; size as usize];
        let source = HostFile { file: 0, size: size as u64 };
        source.read_at(0, &mut bytes).map_err(|e| format!("the SVG cannot be read: {e}"))?;
        let mut args = json!({"name": words(&input)?});
        args["svg"] = Value::String(String::from_utf8(bytes).map_err(|_| "the text is not UTF-8")?);
        let mut session = Session::blank(host.desk.fonts());
        session.call("import_svg", &args)?;
        host.show(session);
        Ok(Vec::new())
    })
}

/// Open file 0 of another program as a document whose name is in `input`. The answer is what
/// could not be kept.
#[unsafe(no_mangle)]
pub extern "C" fn open_drawing(size: f64) -> i32 {
    run_host(|host, input| {
        if size > crate::import::drawing::LARGEST as f64 {
            return Err("the file is too large".into());
        }
        let mut bytes = vec![0; size as usize];
        let source = HostFile { file: 0, size: size as u64 };
        source.read_at(0, &mut bytes).map_err(|e| format!("the file cannot be read: {e}"))?;
        let (session, skipped) = Session::from_file(&bytes, words(&input)?, host.desk.fonts())?;
        host.show(session);
        shown(&skipped)
    })
}

/// Open the document of the first Inkplane in `input`.
#[unsafe(no_mangle)]
pub extern "C" fn open_design() -> i32 {
    run_host(|host, input| {
        host.show(Session::from_design(words(&input)?, host.desk.fonts())?);
        Ok(Vec::new())
    })
}

/// Send the document to the host as a file. A picture for file lists may be in `input`.
/// `light` leaves out the pictures the opened file already had.
#[unsafe(no_mangle)]
pub extern "C" fn save(light: i32) -> i32 {
    run(|desk, thumbnail| {
        let contents = if light == 0 { Contents::Everything } else { Contents::Changes };
        let ed = &mut desk.session.ed;
        let origin = ed.origin.clone();
        origin.save(&mut ed.doc, Some(thumbnail).filter(|t| !t.is_empty()), contents, HostOut).map(|_| Vec::new())
    })
}

/// Answer `name\n{arguments}`.
#[unsafe(no_mangle)]
pub extern "C" fn ask() -> i32 {
    run(|desk, input| {
        let (name, args) = words(&input)?.split_once('\n').ok_or("the question has no arguments")?;
        let args = if args.is_empty() { Value::Null } else { serde_json::from_str(args).map_err(|e| e.to_string())? };
        shown(&desk.ask(name, &args)?)
    })
}

/// Draw a part of the page. The pixels are opaque.
#[unsafe(no_mangle)]
pub extern "C" fn draw(zoom: f64, x: f64, y: f64, width: u32, height: u32) -> i32 {
    run(|desk, _| {
        let picture = desk.picture(zoom, x, y, width.min(4096) as u16, height.min(4096) as u16);
        Ok(picture.take_rgba8(vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied))
    })
}

/// A first pass over text and shapes without opening embedded pictures.
#[unsafe(no_mangle)]
pub extern "C" fn draw_draft(zoom: f64, x: f64, y: f64, width: u32, height: u32) -> i32 {
    run(|desk, _| {
        let picture = desk.page_pixels(zoom, x, y, width.min(4096) as u16, height.min(4096) as u16, true);
        Ok(picture.take_rgba8(vello_cpu::peniko::ImageAlphaType::AlphaPremultiplied))
    })
}

/// Collect only visible cache misses, without decoding them on this pass.
#[unsafe(no_mangle)]
pub extern "C" fn plan_images(zoom: f64, x: f64, y: f64, width: u32, height: u32, stream: u32) -> usize {
    HOST.with_borrow_mut(|host| {
        let desk = &mut host.desk;
        let cache = desk.session.renderer.image_cache();
        cache.begin_jobs();
        if stream != 0 {
            // SAFETY: the worker copies the image before returning to Rust.
            cache.dispatch = Some(|i, level, wide, data| unsafe {
                dispatch(i, level, wide, data.as_ptr(), data.len())
            });
        }
        desk.picture(zoom, x, y, width.min(4096) as u16, height.min(4096) as u16);
        desk.session.renderer.image_cache().end_jobs()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn image_job(i: usize) -> i32 {
    run(|desk, _| {
        let s = &mut desk.session;
        Ok(s.renderer.image_cache().job(i, &*s.ed.origin).unwrap_or_default())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn local_job(i: usize) -> i32 {
    run(|desk, _| {
        let s = &mut desk.session;
        s.renderer.image_cache().local_job(i, &*s.ed.origin);
        Ok(Vec::new())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn decode_stream() -> i32 {
    run(|_, input| Ok(crate::render::ImageCache::decode_limited(&input, 4_000_000).unwrap_or_default()))
}

#[unsafe(no_mangle)]
pub extern "C" fn decode_job() -> i32 {
    run(|_, input| Ok(crate::render::ImageCache::decode_job(&input).unwrap_or_default()))
}

#[unsafe(no_mangle)]
pub extern "C" fn accept_job(i: usize) -> i32 {
    run(|desk, data| {
        desk.session.renderer.image_cache().accept(i, data);
        Ok(Vec::new())
    })
}

/// Pixels around a part of the page that have to be drawn along with it.
#[unsafe(no_mangle)]
pub extern "C" fn margin(zoom: f64, x: f64, y: f64, width: u32, height: u32) -> f64 {
    HOST.with_borrow_mut(|host| host.desk.margin(zoom, x, y, width.min(4096) as u16, height.min(4096) as u16))
}

/// Draw a screen or overlay of the playing prototype at `t` of its change, and when it moves,
/// `seconds` after it began, or as it is drawn when they are less than zero. The pixels are
/// premultiplied and come after their width and height.
#[unsafe(no_mangle)]
pub extern "C" fn play_picture(layer: usize, zoom: f64, t: f64, seconds: f64) -> i32 {
    run(|desk, _| {
        let picture = desk.play_picture(layer, zoom, t, (seconds >= 0.0).then_some(seconds))?;
        let size = [picture.width(), picture.height()].map(u32::from).map(u32::to_le_bytes);
        Ok([size.as_flattened(), picture.data_as_u8_slice()].concat())
    })
}

/// A PNG of the layer named in `input`, which can be followed by the library it is in.
#[unsafe(no_mangle)]
pub extern "C" fn thumbnail(side: u32) -> i32 {
    run(|desk, input| {
        let input = words(&input)?;
        let (id, library) = input.split_once('\n').map_or((input, None), |(id, library)| (id, Some(library)));
        desk.as_drawn("thumbnail", |desk| desk.thumbnail(library, id, side.clamp(1, 2048) as u16))?.into_png().map_err(|e| e.to_string())
    })
}

/// A PNG of the design in `input`, which does not become part of the document.
#[unsafe(no_mangle)]
pub extern "C" fn preview(side: u32) -> i32 {
    run(|desk, input| desk.preview(words(&input)?, side.clamp(1, 2048) as u16)?.into_png().map_err(|e| e.to_string()))
}

/// The file of a picture in the document.
#[unsafe(no_mangle)]
pub extern "C" fn image() -> i32 {
    run(|desk, input| Ok(desk.session.ed.origin.image(words(&input)?).ok_or("the picture is missing")?.to_vec()))
}

/// Keep a picture for fills.
#[unsafe(no_mangle)]
pub extern "C" fn take_image() -> i32 {
    run(|desk, input| {
        let (hash, size) = desk.session.take_image(&input)?;
        shown(&json!({"image": hash, "size": size}))
    })
}

/// Layers as a file, with the arguments of `export_image`.
#[unsafe(no_mangle)]
pub extern "C" fn export() -> i32 {
    run(|desk, input| {
        let args = serde_json::from_slice(&input).map_err(|e| e.to_string())?;
        Ok(desk.as_drawn("export", |desk| desk.session.export(&args))?.bytes)
    })
}
