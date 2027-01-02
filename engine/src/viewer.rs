//! The read-only browser entry points. No command interpreter, file output or network transport.
use crate::{
    api::{Session, show_box},
    browser_file::HostFile,
    desk::Desk,
    doc::Document,
    fig,
    node::Node,
    text::Fonts,
};
use serde_json::json;
use std::{cell::RefCell, sync::Arc};

thread_local! {
    static VIEW: RefCell<Option<Desk>> = const { RefCell::new(None) };
    static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn present(f: impl FnOnce(&mut Option<Desk>) -> Option<Vec<u8>>) -> i32 {
    let bytes = VIEW.with_borrow_mut(f);
    let ok = bytes.is_some();
    OUTPUT.replace(bytes.unwrap_or_default());
    i32::from(ok)
}

fn pages(doc: &Document) -> impl Iterator<Item = &Arc<Node>> {
    doc.pages().filter(|p| !p.extra.page.as_ref().is_some_and(|p| p.internal))
}

/// Commit the new file only after decoding and finding a visible page.
#[unsafe(no_mangle)]
pub extern "C" fn open(size: f64) -> i32 {
    present(|current| {
        if !(1.0..=9_007_199_254_740_991.0).contains(&size) || size.fract() != 0.0 {
            return None;
        }
        let opened = fig::open(Arc::new(HostFile { file: 0, size: size as u64 })).ok()?;
        let mut fonts = Fonts::new(false);
        fonts.add_static(include_bytes!("../assets/fonts/Inter.ttf"));
        fonts.add_static(include_bytes!("../assets/fonts/NotoSansKR.ttf"));
        fonts.add_static(include_bytes!("../assets/fonts/PretendardVariable.ttf"));
        fonts.add_static(include_bytes!("../assets/fonts/NotoSansSC-spare.ttf"));
        fonts.add_static(include_bytes!("../assets/fonts/NotoColorEmoji.ttf"));
        let session = Session::new(opened, fonts);
        let doc = &session.ed.doc;
        let names: Vec<_> = pages(doc).map(|p| &*p.name).collect();
        if names.is_empty() {
            return None;
        }
        let info = json!({"pages": names, "wide": doc.profile().is_wide()});
        *current = Some(Desk::new(session));
        Some(info.to_string().into_bytes())
    })
}

/// Switch pages and return the box to fit in the viewport.
#[unsafe(no_mangle)]
pub extern "C" fn page(index: u32) -> i32 {
    present(|current| {
        let session = &mut current.as_mut()?.session;
        let ed = &mut session.ed;
        let id = pages(&ed.doc).nth(index as usize)?.id;
        session.page = id;
        Some(show_box(ed.scene.extent(&ed.doc, id).ink).to_string().into_bytes())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn draw(zoom: f64, x: f64, y: f64, width: u32, height: u32) -> i32 {
    present(|current| {
        if !(1e-6..=1024.0).contains(&zoom) || !x.is_finite() || !y.is_finite()
            || !(1..=4096).contains(&width) || !(1..=4096).contains(&height) || width * height > 4_194_304
        {
            return None;
        }
        let image = current.as_mut()?.picture(zoom, x, y, width as u16, height as u16);
        Some(image.data_as_u8_slice().to_vec())
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn out() -> *const u8 {
    OUTPUT.with_borrow(|bytes| bytes.as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn out_len() -> usize {
    OUTPUT.with_borrow(Vec::len)
}
