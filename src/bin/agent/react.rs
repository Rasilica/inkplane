use super::*;

// Only the JSON literal is input. Never evaluate user-supplied JavaScript.
pub(super) fn parse(input: Value) -> Result<Brief> {
    let Some(source) = input.get("module") else {
        return starter::resolve(input);
    };
    if input
        .as_object()
        .unwrap()
        .keys()
        .any(|k| k != "module" && k != "edits")
    {
        return Err("send module with optional edits only");
    }
    let data = source
        .as_str()
        .and_then(|s| s.trim().strip_prefix("export default "))
        .and_then(|s| s.strip_suffix(';'))
        .ok_or("expected export default JSON;")?;
    let mut raw: Value = serde_json::from_str(data).map_err(|_| "invalid design module")?;
    if let Some(edits) = input.get("edits") {
        apply_edits(&mut raw, edits)?;
    }
    let b = starter::resolve(raw)?;
    Ok(Brief { react: true, ..b })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit<'a> {
    id: Option<&'a str>,
    component: Option<&'a str>,
    field: &'a str,
    from: &'a str,
    to: &'a str,
}

fn apply_edits(raw: &mut Value, edits: &Value) -> Result<()> {
    let edits = edits
        .as_array()
        .filter(|a| (1..=64).contains(&a.len()))
        .ok_or("expected 1-64 edits")?;
    let mut seen = std::collections::BTreeSet::new();
    let mut changes = Vec::new();
    for value in edits {
        let e = Edit::deserialize(value).map_err(|_| "invalid edit")?;
        if !seen.insert((e.id, e.component, e.field)) {
            return Err("duplicate edit target");
        }
        let (target, index) = match (e.id, e.component) {
            (Some(id), None) => {
                let (n, item) = raw["items"]
                    .as_array()
                    .and_then(|items| items.iter().enumerate().find(|(_, i)| i["id"] == id))
                    .ok_or("unknown edit target")?;
                (item, Some(n))
            }
            (None, Some(name)) => (&raw["components"][name], None),
            _ => return Err("choose id or component"),
        };
        let base = &raw["components"][target["use"].as_str().unwrap_or_default()];
        if e.field != "text"
            && (!matches!(e.field, "description" | "action")
                || target.get("role").unwrap_or(&base["role"]) != "card")
        {
            return Err("invalid edit field");
        }
        if target.get(e.field).unwrap_or(&base[e.field]) != e.from {
            return Err("original text does not match");
        }
        if !valid_text(e.to) {
            return Err("invalid single-line text");
        }
        changes.push((e, index));
    }
    for (e, index) in changes {
        let item = match index {
            Some(n) => &mut raw["items"][n],
            None => &mut raw["components"][e.component.unwrap()],
        };
        item[e.field] = json!(e.to);
    }
    raw["measurements"] = Value::Null;
    Ok(())
}

pub(super) fn export(b: &Brief, tokens: &[Tokens], frames: &[Value]) -> Result<Value> {
    let mut data = json!(b);
    data["variants"] = json!(tokens);
    for (&index, instance) in &b.instances {
        data["items"][index] = instance.clone();
    }
    let source = serde_json::to_string_pretty(&data).map_err(|_| "cannot serialize design")?;
    let mut jsx = String::from("import React from 'react';\nimport design from './design.js';\n");
    jsx.push_str("const {variants} = design;\nconst items = design.items.map(i => i.use ? {...design.components[i.use], ...i} : i);\nexport default function Screen({onAction}) {\n  return <div className=\"flex flex-wrap gap-[16px]\">\n");
    for (i, t) in tokens.iter().enumerate() {
        section(&mut jsx, b, t, i, &frames[i]["layers"]);
    }
    jsx.push_str("  </div>;\n}\n");
    Ok(json!({"Screen.jsx":jsx,"design.js":format!("export default {source};\n")}))
}

fn section(jsx: &mut String, b: &Brief, t: &Tokens, i: usize, layers: &Value) {
    let (w, h) = (b.width, b.height);
    let v = format!("variants[{i}]");
    let grid = if let Some(sys) = b.system {
        let h = if sys.fit_height { 64 } else { h };
        let mut classes = String::from("grid grid-cols-1");
        for (n, min) in sys.breakpoints(w, t) {
            classes.push_str(&format!(" @min-[{min}px]:grid-cols-{n}"));
        }
        jsx.push_str(&format!("    <section className=\"relative flex-none @container box-border w-full max-w-[{w}px] min-h-[{h}px]\" style={{{{background:{v}.background,padding:{v}.padding}}}}>\n      <div className=\"{classes}\" style={{{{gap:{v}.gap}}}}>\n"));
        true
    } else {
        jsx.push_str(&format!("    <section className=\"relative flex-none w-[{w}px] h-[{h}px]\" style={{{{background:{v}.background}}}}>\n"));
        false
    };
    contents(jsx, b, &v, grid, layers);
    if grid {
        jsx.push_str("      </div>\n")
    }
    jsx.push_str("    </section>\n");
}

fn placement(base: &Value, grid: bool, card: bool, indent: u16) -> (&'static str, String) {
    if !grid {
        (
            "absolute whitespace-pre",
            format!(
                "left:{},top:{},width:{},height:{}",
                base["x"], base["y"], base["w"], base["h"]
            ),
        )
    } else if card {
        ("", "marginLeft:0".into())
    } else {
        ("col-span-full", format!("marginLeft:{indent}"))
    }
}

fn contents(jsx: &mut String, b: &Brief, v: &str, grid: bool, layers: &Value) {
    let mut k = 0;
    for (j, item) in b.items.iter().enumerate() {
        if item.role == "image" {
            jsx.push_str(&format!(r#"<img data-id="{}" alt={{items[{j}].text}} src={{items[{j}].src}} className="col-span-full w-full object-cover" style={{{{height:items[{j}].height}}}} />"#,item.id));
            k += 1;
            continue;
        }
        let card = item.role == "card";
        let indent = if b.repair { 0 } else { item.indent };
        if card {
            jsx.push_str(&format!("        <article data-id=\"{}\" className=\"flex min-w-0 flex-col\" style={{{{gap:{v}.gap,marginLeft:{indent}}}}}>\n",item.id));
        }
        let parts: &[(&str, &str)] = if card {
            &[
                ("heading", "text"),
                ("body", "description"),
                ("button", "action"),
            ]
        } else {
            &[(&item.role, "text")]
        };
        for &(role, field) in parts {
            let key = if card {
                format!("{}.{role}", item.id)
            } else {
                item.id.clone()
            };
            let tag = match role {
                "heading" if card => "h2",
                "heading" => "h1",
                "body" | "eyebrow" => "p",
                _ => "button",
            };
            let base = &layers[k];
            k += usize::from(role == "button");
            let paint = if role == "button" {
                format!(
                    "background:{v}.accent,color:'{}',padding:'0 16px'",
                    layers[k]["color"].as_str().unwrap()
                )
            } else {
                format!("color:{v}.ink")
            };
            let (position, geometry) = placement(base, grid, card, indent);
            let sys = b.system.unwrap_or_default();
            let font = sys.family();
            let align = if role == "button" && sys.center_buttons {
                "center"
            } else {
                "left"
            };
            let icon = if role == "button" && !item.icon.is_empty() {
                format!("  {{items[{j}].icon}}")
            } else {
                String::new()
            };
            let weight = if role == "body" { 400 } else { 700 };
            let margin = if card && role == "body" {
                "marginTop:'auto',"
            } else {
                ""
            };
            let kind = if role == "button" {
                &format!(" type=\"button\" onClick={{() => onAction?.(items[{j}].id)}}")
            } else {
                ""
            };
            jsx.push_str(&format!("          <{tag}{kind} data-id=\"{key}\" className=\"m-0 box-border min-w-0 border-0 text-{align} [overflow-wrap:anywhere] {position}\" style={{{{{geometry},{margin}{paint},font:'{weight} {}px/{}px {font}'}}}}>{{items[{j}].{field}}}{icon}</{tag}>\n",layers[k]["h"],base["h"]));
            k += 1;
        }
        if card {
            jsx.push_str("        </article>\n")
        }
    }
}
