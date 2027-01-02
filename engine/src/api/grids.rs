//! Layout guides as JSON, in the words of Figma's plugins.

use super::value::*;
use crate::{doc::Result, node::*};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn show(grids: &[LayoutGrid]) -> Value {
    grids.iter().map(one).collect()
}

fn one(grid: &LayoutGrid) -> Value {
    let mut out = json!({"pattern": grid.kind.public(), "sectionSize": round(grid.size), "color": show_color(grid.color)});
    if grid.kind != GuideKind::Grid {
        out["alignment"] = grid.align.public().into();
        out["count"] = grid.count.map_or("AUTO".into(), Value::from);
        out["gutterSize"] = round(grid.gutter);
        if grid.align == GuideAlign::Stretch {
            // Worked out from the frame.
            out.as_object_mut().and_then(|o| o.shift_remove("sectionSize"));
        }
    }
    if grid.offset != 0.0 {
        out["offset"] = round(grid.offset);
    }
    if !grid.visible {
        out["visible"] = false.into();
    }
    if let Some(at) = grid.origin.number() {
        out["origin"] = at.into();
    }
    out
}

pub fn read(value: &Value) -> Result<Arc<[LayoutGrid]>> {
    list(value, "layoutGrids")?.iter().map(parse).collect()
}

fn parse(value: &Value) -> Result<LayoutGrid> {
    let mut grid = LayoutGrid::default();
    for (key, value) in object(value, "a layout guide")? {
        match key.as_str() {
            "pattern" => grid.kind = Named::read(value, key)?,
            "alignment" => grid.align = Named::read(value, key)?,
            "sectionSize" => grid.size = positive(value, key)?,
            "gutterSize" => grid.gutter = positive(value, key)?,
            "offset" => grid.offset = number(value, key)?,
            "color" => grid.color = color(value, key)?,
            "visible" => grid.visible = flag(value, key)?,
            "count" if value.is_null() || value == "AUTO" => grid.count = None,
            "count" => {
                let count = number(value, key)?;
                if !(1.0..=1000.0).contains(&count) {
                    return Err("count has to be from 1 to 1000, or AUTO".into());
                }
                grid.count = Some(count as u32);
            }
            "origin" => grid.origin = value.as_u64().map_or(Slot::NONE, |at| Slot::new(at as usize, false)),
            other => return Err(format!("a layout guide has no {other}; use pattern, alignment, count, sectionSize, gutterSize, offset, color or visible")),
        }
    }
    Ok(grid)
}

#[cfg(test)]
mod tests {
    use crate::api::session_for_tests as session;
    use serde_json::json;

    #[test]
    fn guides_are_kept_in_the_file_and_followed_by_instances() {
        let mut s = session();
        let grids = json!([
            {"pattern": "COLUMNS", "alignment": "STRETCH", "count": 12, "gutterSize": 24, "offset": 80, "color": "#0088FF1A"},
            {"pattern": "ROWS", "alignment": "MIN", "count": "AUTO", "sectionSize": 48, "gutterSize": 0, "color": "#FF00001A"},
            {"pattern": "GRID", "sectionSize": 8, "color": "#0000001A", "visible": false},
        ]);
        let made = s.call("create_node", &json!({"type": "COMPONENT", "name": "Page", "width": 1440, "height": 900, "layoutGrids": grids})).unwrap();
        let instance = s.call("create_instance", &json!({"component": made["id"]})).unwrap();
        let mut again = crate::api::tests_round::reopened(&mut s);
        for id in [&made["id"], &instance["id"]] {
            let mut read = again.call("get_node", &json!({"id": id})).unwrap()["layoutGrids"].clone();
            for grid in read.as_array_mut().unwrap() {
                grid.as_object_mut().unwrap().shift_remove("origin");
            }
            assert_eq!(read, grids);
        }
        again.call("update_node", &json!({"id": made["id"], "set": {"layoutGrids": []}})).unwrap();
        assert!(again.call("get_node", &json!({"id": instance["id"]})).unwrap().get("layoutGrids").is_none());
        for (wrong, says) in [(json!([{"count": 0}]), "from 1"), (json!([{"pattern": "DOTS"}]), "COLUMNS"), (json!([{"width": 3}]), "sectionSize")] {
            let error = again.call("update_node", &json!({"id": made["id"], "set": {"layoutGrids": wrong}})).unwrap_err();
            assert!(error.contains(says), "{error}");
        }
    }

    #[test]
    fn a_style_gives_its_guides_until_they_are_changed() {
        let mut s = session();
        let grid = json!([{"pattern": "GRID", "sectionSize": 8, "color": "#FF00001A"}]);
        let style = s.call("create_style", &json!({"type": "GRID", "name": "8pt", "layoutGrids": grid})).unwrap()["id"].clone();
        let frame = s.call("create_node", &json!({"type": "FRAME", "width": 100, "height": 100, "gridStyle": style})).unwrap()["id"].clone();
        let read = |s: &mut crate::api::Session| s.call("get_node", &json!({"id": frame})).unwrap();
        assert_eq!(read(&mut s)["layoutGrids"][0]["sectionSize"], 8);
        s.call("update_node", &json!({"id": style, "set": {"layoutGrids": [{"pattern": "GRID", "sectionSize": 4}]}})).unwrap();
        assert_eq!(read(&mut s)["layoutGrids"][0]["sectionSize"], 4);
        s.call("update_node", &json!({"id": frame, "set": {"layoutGrids": [{"pattern": "GRID", "sectionSize": 5}]}})).unwrap();
        let after = read(&mut s);
        assert!(after.get("gridStyle").is_none());
        assert_eq!(after["layoutGrids"][0]["sectionSize"], 5);
    }
}
