//! The AppKit owner retains one opaque ticket per user selection.
//! All calls are on the main actor. Only the native panels supply paths.
mod document;
mod helper;

#[cfg(test)]
mod helper_tests;
#[cfg(test)]
mod tests;

use document::Target;
use helper::{Kind, Request, Work};
use std::{
    ffi::{CStr, CString, OsStr, c_char},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
};

#[unsafe(no_mangle)]
unsafe extern "C" fn ink_select(path: *const c_char) -> *mut Target {
    // SAFETY: the caller borrows a null-terminated file system representation for this call.
    let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
    Target::select(Path::new(OsStr::from_bytes(bytes)))
        .map_or(ptr::null_mut(), |target| Box::into_raw(Box::new(target)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ink_release(ticket: *mut Target) {
    // SAFETY: called once by the owner of the non-null pointer returned by ink_select.
    drop(unsafe { Box::from_raw(ticket) });
}

#[unsafe(no_mangle)]
extern "C" fn ink_info(ticket: &Target, size: &mut u64, millis: &mut i64) -> bool {
    let Ok((length, time)) = ticket.status() else { return false };
    *size = length;
    *millis = time;
    true
}

#[unsafe(no_mangle)]
extern "C" fn ink_same(a: &Target, b: &Target) -> bool {
    a.same(b)
}

#[unsafe(no_mangle)]
extern "C" fn ink_begin(ticket: &mut Target, length: u64) -> bool {
    ticket.begin(length).is_ok()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ink_push(ticket: &mut Target, bytes: *const u8, count: usize) -> bool {
    if bytes.is_null() || count > document::CHUNK {
        ticket.abort();
        return false;
    }
    // SAFETY: Data.withUnsafeBytes keeps this range alive until the call returns.
    ticket.push(unsafe { std::slice::from_raw_parts(bytes, count) }).is_ok()
}

#[unsafe(no_mangle)]
extern "C" fn ink_finish(ticket: &mut Target) -> bool {
    ticket.finish().is_ok()
}

#[unsafe(no_mangle)]
extern "C" fn ink_abort(ticket: &mut Target) {
    ticket.abort();
}

/// A text for Swift, which gives it back to `ink_free`.
fn given(text: String) -> *mut c_char {
    CString::new(text.replace('\0', "")).map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ink_free(text: *mut c_char) {
    // SAFETY: called once with a non-null pointer that `given` has made.
    drop(unsafe { CString::from_raw(text) });
}

/// Each program with its state and version on a line. Takes seconds, so never on the main thread.
#[unsafe(no_mangle)]
extern "C" fn ink_helpers() -> *mut c_char {
    let path = helper::search_path();
    let of = |kind: Kind| {
        let (state, version) = helper::state(kind, &path);
        format!("{} {state} {version}", kind.name())
    };
    given(Kind::ALL.map(of).join("\n"))
}

/// Where a program is, or null.
#[unsafe(no_mangle)]
unsafe extern "C" fn ink_helper_place(kind: *const c_char) -> *mut c_char {
    // SAFETY: the caller lends a null-terminated text for this call.
    let kind = unsafe { CStr::from_ptr(kind) }.to_str().ok().and_then(Kind::named);
    let program = kind.and_then(|kind| helper::find(kind, &helper::search_path()));
    program.map_or(ptr::null_mut(), |program| given(program.to_string_lossy().into_owned()))
}

/// Ask a program, or null when it cannot be started. Takes a second, so never on the main thread.
#[unsafe(no_mangle)]
unsafe extern "C" fn ink_ask(
    kind: *const c_char,
    model: *const c_char,
    system: *const c_char,
    input: *const c_char,
    folder: *const c_char,
    relay: *const c_char,
) -> *mut Work {
    // SAFETY: the caller lends null-terminated texts for this call.
    let [kind, model, system, input, folder, relay] =
        [kind, model, system, input, folder, relay].map(|text| unsafe { CStr::from_ptr(text) }.to_str().unwrap_or_default());
    let Some(kind) = Kind::named(kind) else { return ptr::null_mut() };
    let request = Request { kind, model, system, input };
    Work::start(&request, Path::new(folder), Path::new(relay), &helper::search_path())
        .map_or(ptr::null_mut(), |work| Box::into_raw(Box::new(work)))
}

/// Waits for what happens next. Other threads may call the two functions below meanwhile.
#[unsafe(no_mangle)]
extern "C" fn ink_next(work: &Work) -> *mut c_char {
    given(work.next())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ink_tell(work: &Work, caller: usize, line: *const c_char) -> bool {
    // SAFETY: the caller lends a null-terminated text for this call.
    unsafe { CStr::from_ptr(line) }.to_str().is_ok_and(|line| work.tell(caller, line))
}

#[unsafe(no_mangle)]
extern "C" fn ink_stop(work: &Work) {
    work.stop();
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ink_dismiss(work: *mut Work) {
    // SAFETY: called once by the owner of the non-null pointer returned by ink_ask, after every other call.
    drop(unsafe { Box::from_raw(work) });
}

/// The other job of the app: it joins a program to the tools of an app that is open already.
#[unsafe(no_mangle)]
unsafe extern "C" fn ink_relay(socket: *const c_char) -> bool {
    // SAFETY: the caller lends a null-terminated text for this call.
    let socket = unsafe { CStr::from_ptr(socket) }.to_bytes();
    helper::relay(Path::new(OsStr::from_bytes(socket))).is_ok()
}
