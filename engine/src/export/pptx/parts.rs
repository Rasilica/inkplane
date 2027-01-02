//! The parts every presentation needs: master, layout, theme and notes.

use super::xml::escape;
use std::collections::BTreeMap;

pub const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
/// What every tree of shapes begins with.
pub const TREE_HEAD: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
const MAP: &str = r#"bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink""#;

/// Colors and fonts, counted for the theme.
#[derive(Default)]
pub struct Used {
    colors: BTreeMap<String, u32>,
    fonts: BTreeMap<String, u32>,
}

impl Used {
    pub fn color(&mut self, hex: String) {
        *self.colors.entry(hex).or_default() += 1;
    }

    pub fn font(&mut self, family: &str) {
        *self.fonts.entry(family.to_string()).or_default() += 1;
    }
}

fn most(counts: &BTreeMap<String, u32>) -> Vec<&str> {
    let mut list: Vec<_> = counts.iter().collect();
    list.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    list.into_iter().map(|(name, _)| name.as_str()).collect()
}

pub fn master() -> String {
    format!(
        r#"<p:sldMaster {NS}><p:cSld><p:spTree>{TREE_HEAD}</p:spTree></p:cSld><p:clrMap {MAP}/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#
    )
}

pub fn layout() -> String {
    format!(r#"<p:sldLayout {NS} type="blank" preserve="1"><p:cSld name="Blank"><p:spTree>{TREE_HEAD}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#)
}

pub fn notes_master() -> String {
    format!(r#"<p:notesMaster {NS}><p:cSld><p:spTree>{TREE_HEAD}</p:spTree></p:cSld><p:clrMap {MAP}/></p:notesMaster>"#)
}

pub fn notes(text: &str) -> String {
    let paragraphs: String = text.split('\n').map(|line| format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape(line.trim_end_matches('\r')))).collect();
    format!(
        r#"<p:notes {NS}><p:cSld><p:spTree>{TREE_HEAD}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Notes"/><p:cNvSpPr/><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{paragraphs}</p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#
    )
}

pub fn theme(used: &Used) -> String {
    let colors = most(&used.colors);
    let defaults = ["4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5", "70AD47"];
    let mut scheme = String::new();
    for (name, value) in [("dk1", "000000"), ("lt1", "FFFFFF"), ("dk2", "44546A"), ("lt2", "E7E6E6")] {
        scheme += &format!(r#"<a:{name}><a:srgbClr val="{value}"/></a:{name}>"#);
    }
    for (i, default) in defaults.iter().enumerate() {
        let value = colors.get(i).unwrap_or(default);
        scheme += &format!(r#"<a:accent{n}><a:srgbClr val="{value}"/></a:accent{n}>"#, n = i + 1);
    }
    scheme += r#"<a:hlink><a:srgbClr val="0563C1"/></a:hlink><a:folHlink><a:srgbClr val="954F72"/></a:folHlink>"#;
    let font = escape(most(&used.fonts).first().copied().unwrap_or("Inter"));
    let face = format!(r#"<a:latin typeface="{font}"/><a:ea typeface="{font}"/><a:cs typeface="{font}"/>"#);
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#.repeat(3);
    let ln = r#"<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#.repeat(3);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Inkplane"><a:themeElements><a:clrScheme name="Inkplane">{scheme}</a:clrScheme><a:fontScheme name="Inkplane"><a:majorFont>{face}</a:majorFont><a:minorFont>{face}</a:minorFont></a:fontScheme><a:fmtScheme name="Inkplane"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{ln}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#
    )
}

/// How a slide comes in. PowerPoint keeps with the new slide what is kept here with the one before it.
pub fn transition(arrives: Option<&(String, f64)>, delay: Option<f64>) -> String {
    if arrives.is_none() && delay.is_none() {
        return String::new();
    }
    let advance = delay.map_or(String::new(), |s| format!(r#" advTm="{}""#, (s * 1000.0).round() as u64));
    let Some((name, seconds)) = arrives else { return format!("<p:transition{advance}/>") };
    let speed = if *seconds <= 0.5 { "fast" } else if *seconds <= 0.8 { "med" } else { "slow" };
    // The direction is the one things move in.
    let toward = |from: bool| match (name.rsplit('_').next(), from) {
        (Some("RIGHT"), true) | (Some("LEFT"), false) => "l",
        (Some("LEFT"), true) | (Some("RIGHT"), false) => "r",
        (Some("BOTTOM"), true) | (Some("TOP"), false) => "u",
        _ => "d",
    };
    let effect = if name.starts_with("PUSH_") {
        format!(r#"<p:push dir="{}"/>"#, toward(true))
    } else if name.starts_with("MOVE_OUT_") {
        format!(r#"<p:pull dir="{}"/>"#, toward(false))
    } else if name.starts_with("MOVE_") || name.starts_with("SLIDE_") {
        format!(r#"<p:cover dir="{}"/>"#, toward(true))
    } else {
        "<p:fade/>".to_string()
    };
    format!(r#"<p:transition spd="{speed}"{advance}>{effect}</p:transition>"#)
}
