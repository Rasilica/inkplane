//! Documents and exports on disk. An existing file is only replaced when that was asked for, and
//! only once the new one is complete.

use inkplane_engine::{
    api::{FOREIGN, Session, is_animation},
    fig::{self, Contents},
    text::Fonts,
};
use serde_json::{Map, Value, json};
use std::{
    fs::{self, File},
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

pub type Result<T> = std::result::Result<T, String>;

/// Largest text file, such as an SVG, that is read into memory.
const MOST_TEXT: u64 = 256 << 20;
/// Longest side of the picture kept in a document for file lists.
const THUMBNAIL: u32 = 400;

/// The fonts that come with Inkplane and the ones of this computer.
pub fn fonts() -> Fonts {
    let mut fonts = Fonts::new(true);
    for data in [
        &include_bytes!("../../assets/fonts/Inter.ttf")[..],
        include_bytes!("../../assets/fonts/NotoSansKR.ttf"),
        include_bytes!("../../assets/fonts/PretendardVariable.ttf"),
        include_bytes!("../../assets/fonts/JetBrainsMono.ttf"),
        include_bytes!("../../assets/fonts/NotoSansSC-spare.ttf"),
        include_bytes!("../../assets/fonts/NotoColorEmoji.ttf"),
    ] {
        fonts.add_static(data);
    }
    fonts
}

fn failed(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}

/// Open a .fig, .inkplane, .inkplane.json or .svg file by what is in it, and files of other
/// programs by their ending.
pub fn open(path: &Path) -> Result<Session> {
    if is_foreign(path) {
        return open_foreign(path);
    }
    let mut file = File::open(path).map_err(|e| failed(path, e))?;
    let mut head = [0; 256];
    let length = file.read(&mut head).map_err(|e| failed(path, e))?;
    let first = head[..length].iter().find(|b| !b.is_ascii_whitespace() && !matches!(b, 0xEF | 0xBB | 0xBF));
    match first {
        Some(b'{') => {
            let text = text(path)?;
            if is_animation(&text) {
                return open_foreign(path);
            }
            Session::from_design(&text, fonts())
        }
        Some(b'<') => {
            let mut session = Session::blank(fonts());
            session.call("import_svg", &json!({"svg": text(path)?, "name": stem(path), "x": 0, "y": 0}))?;
            session.ed.doc.forget();
            Ok(session)
        }
        Some(_) => fig::open(Arc::new(file)).map(|opened| Session::new(opened, fonts())),
        None => Err("the file is empty".into()),
    }
    .map_err(|e| failed(path, e))
}

fn is_foreign(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    FOREIGN.iter().any(|ending| name.strip_suffix(ending).is_some_and(|rest| rest.ends_with('.')))
}

fn open_foreign(path: &Path) -> Result<Session> {
    too_large(path)?;
    let bytes = fs::read(path).map_err(|e| failed(path, e))?;
    let (session, skipped) = Session::from_file(&bytes, &stem(path), fonts()).map_err(|e| failed(path, e))?;
    for (what, count) in skipped.as_object().into_iter().flatten() {
        eprintln!("{}: not kept: {what} ({count})", path.display());
    }
    Ok(session)
}

/// Open files to take components, styles and variables from. `NAME=FILE` gives a name other than
/// that of the file.
pub fn add_libraries(session: &mut Session, given: &[String]) -> Result<()> {
    for one in given {
        let named = one.split_once('=').filter(|_| !Path::new(one).exists());
        let (name, path) = named.map_or_else(|| (stem(Path::new(one)), Path::new(one)), |(name, path)| (name.to_owned(), Path::new(path)));
        session.ed.libraries.add(&name, open(path)?)?;
    }
    Ok(())
}

fn too_large(path: &Path) -> Result<()> {
    let is_large = fs::metadata(path).map_err(|e| failed(path, e))?.len() > MOST_TEXT;
    if is_large { Err(failed(path, "the file is too large")) } else { Ok(()) }
}

fn text(path: &Path) -> Result<String> {
    too_large(path)?;
    fs::read_to_string(path).map_err(|e| failed(path, e))
}

pub fn stem(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.strip_suffix(".inkplane.json").or_else(|| name.rsplit_once('.').map(|(stem, _)| stem)).unwrap_or(&name).to_owned()
}

pub fn extension(path: &Path) -> String {
    path.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

pub fn is_document(path: &Path) -> bool {
    matches!(extension(path).as_str(), "fig" | "inkplane")
}

/// Write layers as a picture, an SVG, a PDF, a presentation or code, by the ending of the path. `args` are those
/// of `export_image`.
pub fn export(session: &mut Session, mut args: Map<String, Value>, path: &Path, overwrite: bool) -> Result<Value> {
    let ending = extension(path);
    let is_named = |more: &str| ending == "jsx" && stem(path).to_ascii_lowercase().ends_with(more);
    let stories = is_named(".stories");
    if let Some(component) = args.get("component")
        && (!stories || !component.is_object())
    {
        return Err("component needs an object and a .stories.jsx output".into());
    }
    if args.contains_key("preview") && !stories {
        return Err("preview needs a .stories.jsx output".into());
    }
    let format = match ending.as_str() {
        "jsx" if stories => "STORYBOOK",
        "jsx" if is_named(".design") => "DESIGN_JSX",
        "json" => "LOTTIE",
        "lottie" => "DOTLOTTIE",
        other => other,
    };
    args.insert("format".into(), format.into());
    if matches!(ending.as_str(), "html" | "htm" | "jsx" | "tsx" | "vue") {
        args.insert("embed".into(), true.into());
        let made = session.code(&args.into())?;
        write(path, overwrite, |out| out.write_all(made.text.as_bytes()).map_err(|e| e.to_string()))?;
        return Ok(json!({"written": path, "bytes": made.text.len(), "notes": made.notes}));
    }
    if args.contains_key("styles") {
        return Err("styles needs HTML, React, Vue or Storybook output".into());
    }
    let made = session.export(&args.into())?;
    write(path, overwrite, |out| out.write_all(&made.bytes).map_err(|e| e.to_string()))?;
    Ok(json!({"written": path, "width": made.size[0], "height": made.size[1], "bytes": made.bytes.len()}))
}

/// Write the document as .fig or .inkplane, which have the same content.
pub fn save(session: &mut Session, path: &Path, overwrite: bool) -> Result<()> {
    if !is_document(path) {
        return Err(failed(path, "documents are saved as .inkplane or .fig"));
    }
    let picture = json!({"maxSize": THUMBNAIL, "background": "#FFFFFF"});
    // An empty page has no picture.
    let thumbnail = session.export(&picture).ok().map(|file| file.bytes);
    let ed = &mut session.ed;
    let origin = ed.origin.clone();
    write(path, overwrite, |out| origin.save(&mut ed.doc, thumbnail, Contents::Everything, out).map(|_| ()))
}

/// Write a file beside its place first, so that a failure leaves what was there.
pub fn write(path: &Path, overwrite: bool, fill: impl FnOnce(&mut BufWriter<File>) -> Result<()>) -> Result<()> {
    if !overwrite && path.exists() {
        return Err(failed(path, "the file exists already; ask to overwrite it"));
    }
    let mut name = path.file_name().ok_or_else(|| failed(path, "this is not a file name"))?.to_owned();
    name.push(format!(".{}.part", std::process::id()));
    let part: PathBuf = path.with_file_name(name);
    // Do not clean up a part that another writer owns.
    let mut options = File::options();
    options.create_new(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&part).map_err(|e| failed(&part, e))?;
    let done = (|| {
        let mut out = BufWriter::new(file);
        fill(&mut out)?;
        out.flush().and_then(|()| out.get_ref().sync_all()).map_err(|e| failed(&part, e))?;
        if overwrite {
            #[cfg(unix)]
            preserve_access(out.get_ref(), path).map_err(|e| failed(path, e))?;
            return fs::rename(&part, path).map_err(|e| failed(path, e));
        }
        // Linking publishes the entire file only if the destination is still free.
        fs::hard_link(&part, path).map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => failed(path, "the file exists already; ask to overwrite it"),
            _ => failed(path, e),
        })
    })();
    if (!overwrite || done.is_err()) && let Err(error) = fs::remove_file(&part) {
        eprintln!("inkplane: could not remove {}: {error}", part.display());
    }
    done
}

#[cfg(unix)]
fn preserve_access(file: &File, path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let previous = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let current = file.metadata()?;
    if previous.uid() == current.uid() && previous.gid() == current.gid() {
        file.set_permissions(fs::Permissions::from_mode(previous.mode() & 0o666))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_leaves_the_old_file() {
        let folder = std::env::temp_dir().join(format!("inkplane-files-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("a.txt");
        write(&path, false, |out| out.write_all(b"old").map_err(|e| e.to_string())).unwrap();
        assert!(write(&path, false, |_| Ok(())).unwrap_err().contains("exists already"));
        assert_eq!(write(&path, true, |out| out.write_all(b"ne").map_err(|e| e.to_string()).and(Err("stop".into()))), Err("stop".into()));
        assert_eq!(fs::read(&path).unwrap(), b"old");
        write(&path, true, |out| out.write_all(b"new").map_err(|e| e.to_string())).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_created_while_writing_is_not_replaced() {
        let folder = std::env::temp_dir().join(format!("inkplane-late-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("결과.fig");
        let result = write(&path, false, |out| {
            fs::write(&path, b"other writer").unwrap();
            out.write_all(b"ours").map_err(|e| e.to_string())
        });
        assert_eq!(fs::read(&path).unwrap(), b"other writer");
        assert!(result.unwrap_err().contains("exists already"));
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_busy_part_file_belongs_to_its_writer() {
        let folder = std::env::temp_dir().join(format!("inkplane-busy-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("out.fig");
        write(&path, false, |out| {
            out.write_all(b"first writer").unwrap();
            assert!(write(&path, false, |_| Ok(())).is_err());
            Ok(())
        }).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first writer");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn overwriting_a_private_document_never_widens_access() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("inkplane-private-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("draft.inkplane");
        fs::write(&path, b"old").unwrap();
        for mode in [0o600, 0o640] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            write(&path, true, |out| {
                assert_eq!(out.get_ref().metadata().unwrap().permissions().mode() & 0o077, 0);
                out.write_all(b"new").map_err(|e| e.to_string())
            }).unwrap();
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, mode);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_lose_their_ending() {
        for (name, want) in [("a.fig", "a"), ("a.b.inkplane", "a.b"), ("intro.inkplane.json", "intro"), ("plain", "plain")] {
            assert_eq!(stem(Path::new(name)), want);
        }
    }
}
