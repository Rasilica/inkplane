//! Arguments of the command line.

use crate::files::Result;
use std::collections::BTreeMap;

/// Options that take a value.
const VALUED: &[&str] = &["out", "id", "page", "format", "scale", "width", "height", "max-size", "quality", "background", "folder", "limit", "port", "window", "library", "component", "preview", "styles"];
const SWITCHES: &[&str] = &["overwrite", "in-place", "json", "read-only", "all-tools", "animated", "watch", "help"];

#[derive(Debug, Default, PartialEq)]
pub struct Flags {
    pub words: Vec<String>,
    values: BTreeMap<String, String>,
    /// Files of libraries, in their order.
    pub libraries: Vec<String>,
    switches: Vec<String>,
}

impl Flags {
    pub fn read(args: &[String]) -> Result<Self> {
        let mut out = Self::default();
        let mut rest = args.iter();
        while let Some(arg) = rest.next() {
            let name = match arg.as_str() {
                "-o" => "out",
                "-h" => "help",
                long => match long.strip_prefix("--") {
                    Some(name) if !name.is_empty() => name,
                    _ => {
                        out.words.push(arg.clone());
                        continue;
                    }
                },
            };
            let (name, inline) = name.split_once('=').map_or((name, None), |(n, v)| (n, Some(v.to_owned())));
            if SWITCHES.contains(&name) && inline.is_none() {
                out.switches.push(name.to_owned());
            } else if VALUED.contains(&name) {
                let value = inline.or_else(|| rest.next().cloned()).ok_or_else(|| format!("--{name} needs a value"))?;
                if name == "library" {
                    out.libraries.push(value);
                } else {
                    out.values.insert(name.to_owned(), value);
                }
            } else {
                return Err(format!("there is no option {arg}"));
            }
        }
        Ok(out)
    }

    pub fn has(&self, name: &str) -> bool {
        self.switches.iter().any(|s| s == name)
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn number(&self, name: &str) -> Result<Option<f64>> {
        self.get(name).map(|v| v.parse().map_err(|_| format!("--{name} has to be a number"))).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Flags> {
        Flags::read(&line.split(' ').map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn options_stand_anywhere() {
        let flags = read("export a.fig -o b.png --scale=2 --overwrite 1:2").unwrap();
        assert_eq!(flags.words, ["export", "a.fig", "1:2"]);
        assert_eq!((flags.get("out"), flags.number("scale"), flags.has("overwrite")), (Some("b.png"), Ok(Some(2.0)), true));
    }

    #[test]
    fn several_libraries_can_be_named() {
        assert_eq!(read("run a.fig --library kit.fig b --library=icons.fig").unwrap().libraries, ["kit.fig", "icons.fig"]);
    }

    #[test]
    fn mistakes_are_named() {
        assert!(read("a --colour red").unwrap_err().contains("--colour"));
        assert!(read("a --scale").unwrap_err().contains("needs a value"));
        assert!(read("a --scale big").unwrap().number("scale").is_err());
    }
}
