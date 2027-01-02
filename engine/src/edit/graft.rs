//! Adding whole trees of layers that come from somewhere else.

use super::Tx;
use crate::{
    doc::Result,
    id::Id,
    node::{Node, Profile},
    recolor::Recolor,
};

/// A layer that is not in a document yet, with what is inside it from back to front.
#[derive(Debug, Clone, Default)]
pub struct Branch {
    pub node: Node,
    pub inside: Vec<Branch>,
}

impl Branch {
    pub fn count(&self) -> usize {
        1 + self.inside.iter().map(Self::count).sum::<usize>()
    }
}

impl From<Node> for Branch {
    fn from(node: Node) -> Self {
        Self { node, inside: Vec::new() }
    }
}

impl Tx<'_> {
    /// Insert trees under `parent`, starting at `index` or on top. Their colors are sRGB, as
    /// those of other formats are.
    pub fn graft(&mut self, parent: Id, index: Option<usize>, list: Vec<Branch>) -> Result<Vec<Id>> {
        let turn = Recolor::new(Profile::Srgb, self.doc.profile());
        let mut out = Vec::with_capacity(list.len());
        for (offset, Branch { mut node, inside }) in list.into_iter().enumerate() {
            if let Some(turn) = turn {
                node = turn.node(&node);
            }
            node.parent = parent;
            if let Some(index) = index {
                node.order = self.doc.order_at(parent, index + offset, None);
            }
            let id = self.insert(node)?;
            self.graft(id, None, inside)?;
            out.push(id);
        }
        Ok(out)
    }
}
