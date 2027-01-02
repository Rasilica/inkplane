//! The layer tree as the rows a list shows. Only open layers are walked, so a page with a
//! hundred thousand layers costs what is unfolded.

use super::Desk;
use crate::{api::{Args, Named}, doc::Result, id::Id};
use serde_json::{Value, json};

/// Rows one answer describes at most.
const MOST: usize = 500;

#[derive(Default)]
pub struct Rows {
    list: Vec<(Id, u16)>,
    /// Version, page and number of open layers the list was made for.
    made_for: Option<(u64, Id, u64)>,
    /// Counts openings and closings.
    turns: u64,
}

impl Desk {
    fn walk(&mut self) {
        let key = (self.session.ed.doc.version(), self.session.page, self.rows.turns);
        if self.rows.made_for == Some(key) {
            return;
        }
        let ed = &mut self.session.ed;
        let mut list = std::mem::take(&mut self.rows.list);
        list.clear();
        let mut stack: Vec<(Id, u16)> = ed.scene.children(&ed.doc, self.session.page).into_iter().map(|id| (id, 0)).collect();
        // The frontmost layer comes first.
        while let Some((id, depth)) = stack.pop() {
            list.push((id, depth));
            if self.open.contains(&id) {
                stack.extend(ed.scene.children(&ed.doc, id).into_iter().map(|id| (id, depth.saturating_add(1))));
            }
        }
        self.rows.list = list;
        self.rows.made_for = Some(key);
    }

    /// `count` rows from `start`.
    pub(super) fn list(&mut self, args: Args) -> Result<Value> {
        self.walk();
        let start = args.count("start")?.unwrap_or(0);
        let count = args.count("count")?.unwrap_or(MOST).min(MOST);
        let shown: Vec<_> = self.rows.list.iter().skip(start).take(count).copied().collect();
        let rows: Vec<Value> = shown.into_iter().filter_map(|(id, depth)| self.row(id, depth)).collect();
        Ok(json!({"total": self.rows.list.len(), "start": start, "rows": rows}))
    }

    fn row(&mut self, id: Id, depth: u16) -> Option<Value> {
        let ed = &mut self.session.ed;
        let node = ed.scene.node(&ed.doc, id)?;
        let has_children = !ed.scene.children(&ed.doc, id).is_empty();
        let mut out = json!({"id": self.show(id), "name": &*node.name, "type": crate::api::type_name(&node), "depth": depth});
        let mut put = |key: &str, on: bool| {
            if on {
                out[key] = true.into();
            }
        };
        put("parent", has_children);
        put("open", self.open.contains(&id));
        put("hidden", !node.visible);
        put("locked", node.locked);
        put("mask", node.mask.is_some());
        put("webPage", node.has_own("webPage"));
        put("inside", id.is_virtual());
        put("selected", self.session.selection.contains(&id));
        if let Some(kind) = crate::board::kind_of(&node) {
            out["board"] = kind.into();
        }
        if let Some(stack) = &node.stack {
            out["flow"] = stack.axis.public().into();
        }
        Some(out)
    }

    /// Fold or unfold layers. `all` does it for everything inside too.
    pub(super) fn fold(&mut self, args: Args) -> Result<Value> {
        let open = args.flag("open")?;
        if args.get("id").is_none() {
            // Without a layer, everything is folded.
            self.open.clear();
        } else {
            let id = self.id(args, "id")?;
            let mut reached = vec![id];
            if args.flag("all")? {
                let mut at = 0;
                while let Some(id) = reached.get(at).copied().filter(|_| at < MOST) {
                    let ed = &mut self.session.ed;
                    reached.extend(ed.scene.children(&ed.doc, id));
                    at += 1;
                }
            }
            for id in reached {
                if open { self.open.insert(id) } else { self.open.remove(&id) };
            }
        }
        self.rows.turns += 1;
        Ok(Value::Null)
    }

    /// Unfold everything around a layer and say in which row it is.
    pub(super) fn reveal(&mut self, args: Args) -> Result<Value> {
        let id = self.id(args, "id")?;
        let mut at = id;
        let ed = &mut self.session.ed;
        while let Some(parent) = ed.scene.parent(&ed.doc, at) {
            self.rows.turns += u64::from(self.open.insert(parent));
            at = parent;
        }
        self.walk();
        Ok(json!({"row": self.rows.list.iter().position(|(row, _)| *row == id)}))
    }
}
