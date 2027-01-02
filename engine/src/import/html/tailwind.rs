//! Tailwind class names as CSS declarations, without the Tailwind compiler.

use super::css;
use super::dom::Dom;
use super::palette::PALETTE;
pub use super::palette::SHADES;
use super::tailwind_names::utility;

pub type Decls = Vec<(String, String)>;

/// A declaration under this prefix is for every child but the last.
pub const CHILDREN: char = '>';

/// What a browser with Tailwind starts from, over its own rules.
pub const PREFLIGHT: &str = "*{box-sizing:border-box;margin:0;padding:0;border-width:0;border-style:solid;border-color:#e5e7eb;--tw-from:transparent;--tw-via:;--tw-to:transparent;--tw-ring:;--tw-ring-color:#3b82f680;--tw-shadow:0 0 #0000;--tw-translate-x:;--tw-translate-y:;--tw-rotate:;--tw-scale:}
h1,h2,h3,h4,h5,h6{font-size:inherit;font-weight:inherit} ol,ul,menu{list-style-type:none} img,svg,video,canvas{display:block} img,video{max-width:100%}
button,input,select,textarea{font-family:inherit;font-size:inherit;font-weight:inherit;line-height:inherit;color:inherit;background-color:transparent;border-width:0;padding:0;border-radius:0}
a{color:inherit;text-decoration:inherit} html,body{line-height:1.5}";

pub const BREAKPOINTS: [(&str, f32); 5] = [("sm", 640.0), ("md", 768.0), ("lg", 1024.0), ("xl", 1280.0), ("2xl", 1536.0)];

pub struct Utility {
    pub decls: Decls,
    /// Later wins: the breakpoint, then how narrow the property is.
    pub rank: (u8, u8),
    /// A structural pseudo class the element has to fit.
    pub only: Option<&'static str>,
}

/// The rank of the breakpoint and the condition on the element; nothing when it never applies.
fn variants(names: &[&str], width: f32) -> Option<(u8, Option<&'static str>)> {
    let (mut rank, mut only) = (0, None);
    for name in names {
        let (max, base) = name.strip_prefix("max-").map_or((false, *name), |b| (true, b));
        if let Some(at) = BREAKPOINTS.iter().position(|b| b.0 == base) {
            if (width >= BREAKPOINTS[at].1) == max {
                return None;
            }
            rank = at as u8 + 1;
        } else {
            only = Some(match *name {
                "first" => ":first-child",
                "last" => ":last-child",
                "odd" => ":nth-child(odd)",
                "even" => ":nth-child(even)",
                _ => return None,
            });
        }
    }
    Some((rank, only))
}

pub fn parse(class: &str, width: f32) -> Option<Utility> {
    if class.len() > 300 {
        return None;
    }
    let mut parts = css::split(class, |c| c == ':');
    let mut name = parts.pop()?;
    let (breakpoint, only) = variants(&parts, width)?;
    let important = name.starts_with('!') || name.ends_with('!');
    name = name.trim_start_matches('!').trim_end_matches('!');
    let mut decls = utility(name, width)?;
    let narrow = match decls.iter().find(|d| !d.0.starts_with("--")) {
        Some((k, _)) if decls.len() == 1 && matches!(k.as_str(), "padding" | "margin" | "inset" | "border-radius" | "border-width" | "border-color" | "gap" | "overflow") => 0,
        _ if decls.len() > 1 => 1,
        _ => 2,
    };
    if important {
        decls.iter_mut().for_each(|d| d.1.push_str(" !important"));
    }
    Some(Utility { decls, rank: (breakpoint, narrow), only })
}

/// The declarations one class stands for; `width` is that of the screen.
#[cfg_attr(not(test), allow(dead_code))]
pub fn declarations(class: &str, width: f32) -> Option<Decls> {
    parse(class, width).map(|u| u.decls)
}

pub fn palette(name: &str) -> Option<String> {
    let (hue, shade) = name.rsplit_once('-')?;
    let at = SHADES.iter().position(|s| *s == shade)?;
    let row = PALETTE.iter().find(|p| p.0 == hue)?.1;
    Some(format!("#{}", row.split(' ').nth(at)?))
}

/// Whether the page was written for Tailwind.
pub fn wanted(dom: &Dom, width: f32) -> bool {
    let directives = ["@tailwind", "@import \"tailwindcss", "@import 'tailwindcss"];
    if dom.tailwind || directives.iter().any(|d| dom.styles.contains(d)) {
        return true;
    }
    let mut classes: Vec<&str> = dom.nodes.iter().filter_map(|n| n.attr("class")).flat_map(str::split_whitespace).collect();
    classes.sort_unstable();
    classes.dedup();
    let defined: std::collections::HashSet<&str> = dom.styles.split('.').skip(1).map(|s| s.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_')).next().unwrap_or("")).collect();
    classes.retain(|c| !defined.contains(c));
    let known = classes.iter().filter(|c| parse(c, width).is_some()).count();
    known >= 8 && known * 2 > classes.len()
}
