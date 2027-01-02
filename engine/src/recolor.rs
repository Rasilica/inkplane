//! Moving everything a layer is colored with to another color space.

use crate::{
    color::within,
    doc::{Document, Result},
    id::Id,
    kiwi,
    node::*,
};
use std::sync::Arc;

/// Colors keep their look when the space they go to has them.
#[derive(Debug, Clone, Copy)]
pub struct Recolor {
    pub from: Profile,
    pub to: Profile,
}

impl Recolor {
    /// Nothing when the numbers stay the same.
    pub fn new(from: Profile, to: Profile) -> Option<Self> {
        (from.is_wide() != to.is_wide()).then_some(Self { from, to })
    }

    fn turn(self, color: Rgba) -> Rgba {
        within(color, self.from, self.to)
    }

    pub fn node(self, node: &Node) -> Node {
        let mut out = node.clone();
        out.fills = self.paints(&node.fills);
        out.strokes = self.paints(&node.strokes);
        if !node.effects.is_empty() {
            let grain = |g: &Grain| Grain { second: self.turn(g.second), ..*g };
            out.effects = node.effects.iter().map(|e| Effect { color: self.turn(e.color), grain: grain(&e.grain), ..e.clone() }).collect();
        }
        if let Shape::Vector(network) = &node.shape
            && network.styles.iter().any(|s| s.fills.is_some())
        {
            let mut network = Network::clone(network);
            for style in &mut network.styles {
                style.fills = style.fills.as_ref().map(|f| self.paints(f));
            }
            out.shape = Shape::Vector(Arc::new(network));
        }
        let extra = self.extra(&node.extra);
        if extra != *node.extra {
            out.extra = Arc::new(extra);
        }
        out
    }

    fn paints(self, paints: &Paints) -> Paints {
        let stops = |list: &Arc<[Stop]>| list.iter().map(|s| Stop { color: self.turn(s.color), ..s.clone() }).collect();
        paints.iter().map(|p| Paint { color: self.turn(p.color), stops: stops(&p.stops), ..p.clone() }).collect()
    }

    fn extra(self, extra: &Extra) -> Extra {
        let mut out = extra.clone();
        out.text = extra.text.as_ref().map(|t| Arc::new(self.text(t)));
        out.grids = extra.grids.iter().map(|g| LayoutGrid { color: self.turn(g.color), ..g.clone() }).collect();
        out.page = extra.page.as_ref().map(|p| Arc::new(PageInfo { background: self.turn(p.background), ..PageInfo::clone(p) }));
        out.overlay.dim = extra.overlay.dim.map(|c| self.turn(c));
        out.variable = extra.variable.as_ref().map(|v| {
            let values = v.values.iter().map(|(mode, value)| (*mode, self.value(value))).collect();
            Arc::new(Variable { values, ..Variable::clone(v) })
        });
        out.instance = extra.instance.as_ref().map(|i| {
            let overrides = i.overrides.iter().map(|o| Override { fields: self.fields(&o.fields), ..o.clone() }).collect();
            Arc::new(Instance { overrides, ..Instance::clone(i) })
        });
        out
    }

    fn text(self, block: &TextBlock) -> TextBlock {
        let style = |s: &Arc<Style>| match &s.fills {
            Some(fills) => Arc::new(Style { fills: Some(self.paints(fills)), ..Style::clone(s) }),
            None => s.clone(),
        };
        let runs = block.runs.iter().map(|r| Run { style: style(&r.style), ..r.clone() }).collect();
        TextBlock { style: style(&block.style), runs, ..block.clone() }
    }

    fn value(self, value: &VarValue) -> VarValue {
        match value {
            VarValue::Color(color) => VarValue::Color(self.turn(*color)),
            VarValue::Made(data) => {
                let mut data = kiwi::Value::clone(data);
                self.data(&mut data);
                VarValue::Made(Arc::new(data))
            }
            other => other.clone(),
        }
    }

    fn fields(self, fields: &Arc<kiwi::Fields>) -> Arc<kiwi::Fields> {
        let mut data = kiwi::Value::Object(kiwi::Fields::clone(fields));
        match (self.data(&mut data), data) {
            (true, kiwi::Value::Object(done)) => Arc::new(done),
            _ => fields.clone(),
        }
    }

    /// Colors as the format writes them, wherever they are.
    fn data(self, value: &mut kiwi::Value) -> bool {
        match value {
            kiwi::Value::Array(list) => list.iter_mut().fold(false, |any, v| self.data(v) | any),
            kiwi::Value::Object(fields) => {
                let part = |key: &str| if let Some(kiwi::Value::Float(v)) = fields.get(key) { Some(*v) } else { None };
                let Some([r, g, b]) = part("r").zip(part("g")).zip(part("b")).map(|((r, g), b)| [r, g, b]) else {
                    return fields.iter_mut().fold(false, |any, (_, v)| self.data(v) | any);
                };
                let Rgba([r, g, b, _]) = self.turn(Rgba([r, g, b, 1.0]));
                for (key, v) in [("r", r), ("g", g), ("b", b)] {
                    fields.insert(key, kiwi::Value::Float(v));
                }
                true
            }
            _ => false,
        }
    }
}

/// Bring a document that is not shown, such as the clipboard, to another space.
pub fn document(doc: &mut Document, to: Profile) -> Result<()> {
    let Some(turn) = Recolor::new(doc.profile(), to) else { return Ok(()) };
    let ids: Vec<Id> = doc.nodes().map(|n| n.id).collect();
    for id in ids {
        doc.update(id, |n| *n = turn.node(n))?;
    }
    doc.update(Id::ROOT, |n| n.extra_mut().profile = to)
}
