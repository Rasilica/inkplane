use super::document::Target;
use std::{
    fs,
    os::unix::fs::{MetadataExt, symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "inkplane app {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn count(&self) -> usize {
        fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}

fn choose(path: &Path) -> Target {
    Target::select(path).unwrap()
}

const VALID: &[u8] = b"PK\x03\x04example design file";

#[test]
fn saves_in_pieces_and_updates_the_same_document() {
    let dir = Folder::new();
    let path = dir.file("첫 화면.INKPLANE");
    let mut target = choose(&path);
    assert_eq!(target.status().unwrap(), (0, 0));
    target.begin(VALID.len() as u64).unwrap();
    assert!(target.begin(99).is_err());
    for chunk in VALID.chunks(3) {
        target.push(chunk).unwrap();
    }
    assert!(!path.exists());
    target.finish().unwrap();
    assert_eq!(fs::read(&path).unwrap(), VALID);
    assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    assert_eq!(target.status().unwrap().0, VALID.len() as u64);
    target.begin(VALID.len() as u64 + 1).unwrap();
    target.push(VALID).unwrap();
    target.push(b"2").unwrap();
    assert_eq!(fs::read(&path).unwrap(), VALID);
    target.finish().unwrap();
    assert_eq!(fs::read(path).unwrap(), [VALID, b"2"].concat());
    assert_eq!(dir.count(), 1);
}

#[test]
fn an_interrupted_or_invalid_write_never_replaces_the_original() {
    let dir = Folder::new();
    let path = dir.file("keep.inkplane");
    fs::write(&path, b"original").unwrap();
    let mut target = choose(&path);
    assert!(target.begin(0).is_err());
    assert!(target.push(b"no task").is_err());
    assert!(target.finish().is_err());
    target.begin(100).unwrap();
    target.push(VALID).unwrap();
    assert!(target.finish().is_err());
    target.begin(VALID.len() as u64).unwrap();
    target.push(VALID).unwrap();
    assert!(target.push(b"overflow").is_err());
    assert!(target.finish().is_err());
    target.begin(5).unwrap();
    assert!(target.push(b"wrong").is_err());
    target.abort();
    target.begin(100).unwrap();
    target.push(VALID).unwrap();
    target.abort();
    assert_eq!(dir.count(), 1);
    target.begin(100).unwrap();
    drop(target);
    assert_eq!(dir.count(), 1);
    assert_eq!(fs::read(path).unwrap(), b"original");
}

#[test]
fn a_date_or_tag_from_finder_is_not_a_change_of_the_document() {
    let dir = Folder::new();
    let path = dir.file("opened.inkplane");
    fs::write(&path, b"original").unwrap();
    let mut target = choose(&path);
    // Like the attribute macOS adds on opening, this moves only the time of the last status change.
    let before = fs::metadata(&path).unwrap();
    while fs::metadata(&path).unwrap().ctime_nsec() == before.ctime_nsec() {
        fs::set_permissions(&path, before.permissions()).unwrap();
    }
    target.begin(VALID.len() as u64).unwrap();
    target.push(VALID).unwrap();
    target.finish().unwrap();
    assert_eq!(fs::read(path).unwrap(), VALID);
}

#[test]
fn refuses_a_late_creator_or_change_even_with_the_same_byte_count() {
    let dir = Folder::new();
    let path = dir.file("design.inkplane");
    let mut first = choose(&path);
    first.begin(VALID.len() as u64).unwrap();
    first.push(VALID).unwrap();
    fs::write(&path, b"other").unwrap();
    assert!(first.finish().is_err());
    assert!(first.begin(20).is_err());
    let mut second = choose(&path);
    second.begin(VALID.len() as u64).unwrap();
    second.push(VALID).unwrap();
    let other = dir.file("other");
    fs::write(&other, b"their").unwrap();
    fs::rename(other, &path).unwrap();
    assert!(second.finish().is_err());
    assert_eq!(fs::read(path).unwrap(), b"their");
    assert_eq!(dir.count(), 1);
}

#[test]
fn refuses_imports_symlinks_and_hard_link_aliases() {
    let dir = Folder::new();
    let path = dir.file("source.fig");
    fs::write(&path, VALID).unwrap();
    let mut source = choose(&path);
    assert!(source.begin(100).is_err());
    let link = dir.file("link.inkplane");
    symlink(&path, &link).unwrap();
    assert!(Target::select(&link).is_err());
    fs::remove_file(&link).unwrap();
    fs::hard_link(&path, &link).unwrap();
    let mut alias = choose(&link);
    assert!(source.same(&alias));
    assert!(alias.begin(100).is_err());
    assert!(Target::select(&dir.0).is_err());
    assert!(Target::select(Path::new("relative.inkplane")).is_err());
    assert_eq!(fs::read(&path).unwrap(), VALID);
}

#[test]
fn two_writers_cannot_silently_replace_one_another() {
    let dir = Folder::new();
    let path = dir.file("shared.inkplane");
    fs::write(&path, b"previous").unwrap();
    let (mut a, mut b) = (choose(&path), choose(&path));
    assert!(a.same(&b));
    for target in [&mut a, &mut b] {
        target.begin(VALID.len() as u64).unwrap();
        target.push(VALID).unwrap();
    }
    a.finish().unwrap();
    assert!(b.finish().is_err());
    assert_eq!(fs::read(path).unwrap(), VALID);
    assert_eq!(dir.count(), 1);
}

#[test]
fn replacing_the_staging_name_does_not_publish_or_delete_somebody_elses_file() {
    let dir = Folder::new();
    let path = dir.file("new.inkplane");
    let mut target = choose(&path);
    target.begin(VALID.len() as u64).unwrap();
    target.push(VALID).unwrap();
    let part = fs::read_dir(&dir.0).unwrap().next().unwrap().unwrap().path();
    fs::remove_file(&part).unwrap();
    fs::write(&part, b"unrelated").unwrap();
    assert!(target.finish().is_err());
    assert!(!path.exists());
    assert_eq!(fs::read(part).unwrap(), b"unrelated");
}

#[test]
fn native_tickets_save_and_cancel_without_a_path_from_the_page() {
    use super::*;
    let dir = Folder::new();
    let path = dir.file("앱 시안.inkplane");
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: the test owns both tickets and holds their input bytes for each call.
    unsafe {
        let ticket = ink_select(name.as_ptr());
        let other = ink_select(name.as_ptr());
        assert!(!ticket.is_null() && !other.is_null());
        assert!(ink_same(&*ticket, &*other));
        assert!(ink_begin(&mut *ticket, 90));
        assert!(!ink_push(&mut *ticket, ptr::null(), 0));
        assert!(!ink_finish(&mut *ticket));
        assert!(ink_begin(&mut *ticket, 90));
        ink_abort(&mut *ticket);
        assert!(ink_begin(&mut *ticket, VALID.len() as u64));
        assert!(ink_push(&mut *ticket, VALID.as_ptr(), VALID.len()));
        assert!(ink_finish(&mut *ticket));
        let (mut size, mut ms) = (0u64, 0i64);
        assert!(ink_info(&*ticket, &mut size, &mut ms));
        assert_eq!(size, VALID.len() as u64);
        assert!(ms > 0);
        assert!(!ink_begin(&mut *other, 90));
        ink_release(ticket);
        ink_release(other);
    }
    assert_eq!(fs::read(path).unwrap(), VALID);
}

#[test]
fn respects_a_read_only_document() {
    use std::os::unix::fs::PermissionsExt;
    let dir = Folder::new();
    let locked = dir.file("locked.inkplane");
    fs::write(&locked, VALID).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o400)).unwrap();
    let mut source = choose(&locked);
    assert!(source.begin(100).is_err());
    assert_eq!(fs::read(&locked).unwrap(), VALID);
}

#[test]
fn refuses_to_publish_in_a_replaced_directory() {
    let dir = Folder::new();
    let folder = dir.file("Team");
    fs::create_dir(&folder).unwrap();
    let mut blank = choose(&folder.join("draft.inkplane"));
    fs::rename(&folder, dir.file("Previous Team")).unwrap();
    fs::create_dir(&folder).unwrap();
    assert!(blank.begin(100).is_err());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
}

#[test]
fn the_picked_file_cannot_be_replaced_by_a_link_while_saving() {
    let dir = Folder::new();
    let path = dir.file("한글.inkplane");
    let other = dir.file("other");
    fs::write(&other, b"external").unwrap();
    let mut document = choose(&path);
    document.begin(VALID.len() as u64).unwrap();
    document.push(VALID).unwrap();
    symlink(&other, &path).unwrap();
    assert!(document.finish().is_err());
    assert!(path.is_symlink());
    assert_eq!(fs::read(&other).unwrap(), b"external");
    assert_eq!(dir.count(), 2);
}
