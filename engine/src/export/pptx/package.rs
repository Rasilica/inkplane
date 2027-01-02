//! The zip of parts with their content types and relationships (ECMA-376 part 2).

use super::{parts::{self, NS, Used}, xml::escape};
use crate::slides::About;
use std::io::{Cursor, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

pub struct Rel {
    pub kind: &'static str,
    pub target: String,
    pub external: bool,
}

pub struct Media {
    pub hash: [u8; 20],
    pub kind: &'static str,
    pub data: Vec<u8>,
}

pub struct Page {
    pub xml: String,
    pub rels: Vec<Rel>,
    pub about: About,
}

const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const KIND: &str = "application/vnd.openxmlformats-officedocument";

/// Parts in the order they are written, with the content type of each.
#[derive(Default)]
struct Package {
    files: Vec<(String, Vec<u8>)>,
    types: String,
}

impl Package {
    fn part(&mut self, name: String, kind: &str, xml: String) {
        self.types += &format!(r#"<Override PartName="/{name}" ContentType="{KIND}.{kind}+xml"/>"#);
        self.plain(name, xml);
    }

    fn plain(&mut self, name: String, xml: String) {
        let head = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
        self.files.push((name, format!("{head}{xml}").into_bytes()));
    }

    /// Relationships of a part, numbered from rId1.
    fn rels(&mut self, of: &str, list: &[(&str, String, bool)]) {
        let body: String = list
            .iter()
            .enumerate()
            .map(|(at, (kind, target, external))| {
                let mode = if *external { r#" TargetMode="External""# } else { "" };
                format!(r#"<Relationship Id="rId{}" Type="{OFFICE}/{kind}" Target="{target}"{mode}/>"#, at + 1)
            })
            .collect();
        let (folder, file) = of.rsplit_once('/').map_or((String::new(), of), |(a, b)| (format!("{a}/"), b));
        let xml = format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{body}</Relationships>"#);
        self.plain(format!("{folder}_rels/{file}.rels"), xml);
    }
}

pub fn zip(pages: &[Page], media: &[Media], used: &Used, size: [i64; 2], title: &str) -> Result<Vec<u8>, String> {
    let mut out = Package::default();
    let has_notes = pages.iter().any(|p| !p.about.notes.is_empty());
    properties(&mut out, title, pages.len());
    presentation(&mut out, pages.len(), size, has_notes);
    out.part("ppt/slideMasters/slideMaster1.xml".into(), "presentationml.slideMaster", parts::master());
    out.rels("ppt/slideMasters/slideMaster1.xml", &[("slideLayout", "../slideLayouts/slideLayout1.xml".into(), false), ("theme", "../theme/theme1.xml".into(), false)]);
    out.part("ppt/slideLayouts/slideLayout1.xml".into(), "presentationml.slideLayout", parts::layout());
    out.rels("ppt/slideLayouts/slideLayout1.xml", &[("slideMaster", "../slideMasters/slideMaster1.xml".into(), false)]);
    out.part("ppt/theme/theme1.xml".into(), "theme", parts::theme(used));
    if has_notes {
        out.part("ppt/notesMasters/notesMaster1.xml".into(), "presentationml.notesMaster", parts::notes_master());
        out.rels("ppt/notesMasters/notesMaster1.xml", &[("theme", "../theme/theme2.xml".into(), false)]);
        out.part("ppt/theme/theme2.xml".into(), "theme", parts::theme(used));
    }
    for (at, page) in pages.iter().enumerate() {
        let before = pages[..at].iter().rev().find(|p| !p.about.skipped);
        slide(&mut out, at + 1, page, before.and_then(|p| p.about.leaves.as_ref()));
    }
    for (at, m) in media.iter().enumerate() {
        out.files.push((format!("ppt/media/image{}.{}", at + 1, m.kind), m.data.clone()));
    }
    write(out)
}

fn slide(out: &mut Package, n: usize, page: &Page, arrives: Option<&(String, f64)>) {
    let name = format!("ppt/slides/slide{n}.xml");
    let hidden = if page.about.skipped { r#" show="0""# } else { "" };
    let turn = parts::transition(arrives, page.about.delay);
    let xml = format!(r#"<p:sld {NS}{hidden}>{}<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>{turn}</p:sld>"#, page.xml);
    out.part(name.clone(), "presentationml.slide", xml);
    let mut rels = vec![("slideLayout", "../slideLayouts/slideLayout1.xml".to_string(), false)];
    rels.extend(page.rels.iter().map(|r| (r.kind, r.target.clone(), r.external)));
    if !page.about.notes.is_empty() {
        rels.push(("notesSlide", format!("../notesSlides/notesSlide{n}.xml"), false));
        let notes = format!("ppt/notesSlides/notesSlide{n}.xml");
        out.part(notes.clone(), "presentationml.notesSlide", parts::notes(&page.about.notes));
        out.rels(&notes, &[("notesMaster", "../notesMasters/notesMaster1.xml".into(), false), ("slide", format!("../slides/slide{n}.xml"), false)]);
    }
    out.rels(&name, &rels);
}

fn presentation(out: &mut Package, slides: usize, size: [i64; 2], has_notes: bool) {
    let mut rels = vec![("slideMaster", "slideMasters/slideMaster1.xml".to_string(), false), ("theme", "theme/theme1.xml".into(), false)];
    let mut ids = String::new();
    for n in 1..=slides {
        rels.push(("slide", format!("slides/slide{n}.xml"), false));
        ids += &format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 255 + n, rels.len());
    }
    let mut notes = String::new();
    if has_notes {
        rels.push(("notesMaster", "notesMasters/notesMaster1.xml".into(), false));
        notes = format!(r#"<p:notesMasterIdLst><p:notesMasterId r:id="rId{}"/></p:notesMasterIdLst>"#, rels.len());
    }
    let xml = format!(
        r#"<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>{notes}<p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{}" cy="{}"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#,
        size[0], size[1]
    );
    out.part("ppt/presentation.xml".into(), "presentationml.presentation.main", xml);
    out.rels("ppt/presentation.xml", &rels);
}

fn properties(out: &mut Package, title: &str, slides: usize) {
    let date = "2000-01-01T00:00:00Z";
    let core = format!(
        r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>{}</dc:title><dcterms:created xsi:type="dcterms:W3CDTF">{date}</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">{date}</dcterms:modified></cp:coreProperties>"#,
        escape(title)
    );
    out.types += r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#;
    out.plain("docProps/core.xml".into(), core);
    let app = format!(r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Inkplane</Application><Slides>{slides}</Slides></Properties>"#);
    out.part("docProps/app.xml".into(), "extended-properties", app);
    // The package's own relationships name the core part with another namespace.
    let rels = format!(
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="ppt/presentation.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="{OFFICE}/extended-properties" Target="docProps/app.xml"/></Relationships>"#
    );
    out.plain("_rels/.rels".into(), rels);
}

fn write(package: Package) -> Result<Vec<u8>, String> {
    let types = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpeg" ContentType="image/jpeg"/>{}</Types>"#,
        package.types
    );
    let fail = |_| "the presentation could not be packed".to_string();
    let mut out = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    let first = ("[Content_Types].xml".to_string(), types.into_bytes());
    for (name, data) in std::iter::once(first).chain(package.files) {
        out.start_file(name, options).map_err(fail)?;
        out.write_all(&data).map_err(|_| "the presentation could not be packed".to_string())?;
    }
    Ok(out.finish().map_err(fail)?.into_inner())
}
