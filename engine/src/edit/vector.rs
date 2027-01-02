//! Turning shapes, text and borders into editable vector networks.

use super::Tx;
use crate::{
    doc::Result,
    geometry::{self, network},
    id::Id,
    node::*,
};
use kurbo::{BezPath, Shape as _};
use std::sync::Arc;

impl Tx<'_> {
    /// Merge layers into one vector that can be edited point by point.
    pub fn flatten(&mut self, ids: &[Id]) -> Result<Id> {
        let ids = self.tops(ids)?;
        let top = *ids.last().ok_or("nothing is selected")?;
        ids.iter().try_for_each(|id| self.real(*id))?;
        let model = self.node(top)?;
        let parent = model.parent;
        let place = self.world(parent).inverse();
        let mut path = BezPath::new();
        if let ([id], Shape::Vector(_)) = (&ids[..], &model.shape) {
            // Already a network; flattening again would lose its open lines.
            return Ok(*id);
        }
        for id in &ids {
            let world = place * self.world(*id);
            path.extend((world * self.scene.flat(self.doc, *id)).iter());
        }
        if path.is_empty() {
            return Err("the selection has no outline".into());
        }
        let fills = if ids.len() == 1 { self.fills_of(top)? } else { self.fills_of(ids[0])? };
        let index = self.doc.children(parent).iter().position(|c| *c == top).unwrap_or(0) + 1;
        let node = Node {
            fills,
            effects: model.effects.clone(),
            opacity: model.opacity,
            blend: model.blend,
            order: self.doc.order_at(parent, index, None),
            parent,
            item: model.item.clone(),
            constraints: model.constraints,
            ..Node::new(Kind::Vector, if ids.len() == 1 { &model.name } else { "Vector" })
        };
        let made = self.insert(shaped(node, &path, false)?)?;
        for id in ids {
            self.remove(id)?;
        }
        Ok(made)
    }

    /// The paints of a layer, or of the first painted layer inside it.
    fn fills_of(&mut self, id: Id) -> Result<Paints> {
        let node = self.node(id)?;
        let style = node.text().and_then(|t| t.style.fills.clone());
        if let Some(fills) = style {
            return Ok(fills);
        }
        if !node.fills.is_empty() {
            return Ok(node.fills.clone());
        }
        for child in self.children(id) {
            let fills = self.fills_of(child)?;
            if !fills.is_empty() {
                return Ok(fills);
            }
        }
        Ok(if node.strokes.is_empty() { node.fills.clone() } else { node.strokes.clone() })
    }

    /// Replace a border by a filled shape above the layer.
    pub fn outline_stroke(&mut self, id: Id) -> Result<Id> {
        self.real(id)?;
        let node = self.node(id)?;
        if !node.strokes.iter().any(|p| p.visible) {
            return Err("the layer has no border".into());
        }
        let areas = self.scene.areas(self.doc, id);
        let edges = geometry::edges(&node, &areas);
        let bands = geometry::bands(&node, &areas, &edges);
        let path = node.transform.affine() * geometry::stroke::outline(&bands)?;
        let index = self.doc.children(node.parent).iter().position(|c| *c == id).unwrap_or(0) + 1;
        let made = Node {
            fills: node.strokes.clone(),
            opacity: node.opacity,
            blend: node.blend,
            parent: node.parent,
            order: self.doc.order_at(node.parent, index, None),
            ..Node::new(Kind::Vector, &node.name)
        };
        let made = self.insert(shaped(made, &path, false)?)?;
        if node.fills.iter().any(|p| p.visible) {
            self.update(id, |n| n.strokes = Arc::from([]))?;
        } else {
            self.remove(id)?;
        }
        Ok(made)
    }

    /// Replace the network of a vector, given in the layer's own coordinates.
    pub fn set_network(&mut self, id: Id, mut net: Network) -> Result<()> {
        let node = self.node(id)?;
        if !matches!(node.shape, Shape::Vector(_)) && node.kind != Kind::Vector {
            return Err("only a vector layer has points; flatten the layer first".into());
        }
        let count = net.vertices.len() as u32;
        if net.segments.iter().any(|s| s.start >= count || s.end >= count) {
            return Err("a segment refers to a point that does not exist".into());
        }
        let points = net.vertices.iter().map(|v| v.at).chain(net.segments.iter().flat_map(|s| [s.start_handle, s.end_handle]));
        if points.into_iter().any(|p| !p.is_finite()) {
            return Err("a point has to have finite coordinates".into());
        }
        network::rebuild_regions(&mut net);
        let shift = network::normalize(&mut net);
        self.update(id, |n| {
            let place = n.transform.affine() * kurbo::Affine::translate(shift);
            n.transform = Matrix::from_affine(place);
            n.size = [net.size.width as f32, net.size.height as f32];
            n.shape = Shape::Vector(Arc::new(net));
            let extra = n.extra_mut();
            (extra.fill_outline, extra.stroke_outline) = (None, None);
        })
    }
}

/// Give `node` the outline `path`, which is in its parent's coordinates.
pub fn shaped(mut node: Node, path: &BezPath, even_odd: bool) -> Result<Node> {
    let bounds = path.bounding_box();
    if !bounds.is_finite() {
        return Err("the outline is not finite".into());
    }
    let mut net = network::from_path(path, even_odd);
    network::normalize(&mut net);
    node.transform = Matrix::at(bounds.x0, bounds.y0);
    node.size = [net.size.width as f32, net.size.height as f32];
    node.shape = Shape::Vector(Arc::new(net));
    Ok(node)
}
