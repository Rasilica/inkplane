//! Playing a prototype: what a click does, which screen and overlays are shown, how far frames
//! are scrolled. It works on a copy, so nothing done here changes the document.

use super::{Desk, controls::Controls, numbers, present::Deck, tween::Tween};
use crate::{
    api::{Args, Named, show_color},
    doc::Result,
    edit::{Editor, set_of},
    id::Id,
    motion::Reel,
    node::*,
    render::{Pixmap, Renderer, Shot},
    slides,
};
use kurbo::{Affine, Point, Rect, Vec2};
use rustc_hash::FxHashMap;
use serde_json::{Value, json};

/// Screens remembered for going back.
const HISTORY: usize = 200;
/// Distance the pointer moves before a press counts as a drag.
const DRAG: f64 = 8.0;
/// Commands a layer is searched for at most, so that a loop in the file cannot hang.
const DEEPEST: usize = 256;

pub(super) struct Overlay {
    pub frame: Id,
    pub at: Vec2,
    pub look: OverlayLook,
}

/// What ends when the pointer leaves a layer or lets go of it.
enum Undo {
    Swap { instance: Id, main: Id },
    Overlay(Id),
}

struct Held {
    layer: Id,
    undo: Option<Undo>,
    reaction: Reaction,
}

pub struct Player {
    pub(super) ed: Editor,
    renderer: Renderer,
    pub(super) screen: Id,
    pub(super) overlays: Vec<Overlay>,
    back: Vec<Id>,
    scrolls: FxHashMap<Id, Vec2>,
    hover: Option<Held>,
    press: Option<Held>,
    down: Option<Point>,
    pub(super) tween: Option<(usize, Tween)>,
    /// What the last action did, for the window.
    pub(super) change: Value,
    /// The slides that are shown one after the other.
    pub(super) deck: Option<Deck>,
    pub(super) controls: Controls,
    /// What moves in a frame, by the version of the document it was read from.
    pub(super) reels: FxHashMap<Id, (u64, Reel)>,
    /// Seconds since the shown frames began to move.
    pub(super) clock: FxHashMap<Id, f64>,
}

/// Where a presentation goes.
pub(super) enum Hop {
    Slide(Id),
    Step,
    End,
}

type Wants = fn(Trigger) -> bool;

impl Player {
    pub fn new(mut ed: Editor, start: Id) -> Result<Self> {
        let screen = ed.scene.node(&ed.doc, start).map(|n| n.id).ok_or("the screen is missing")?;
        let mut player = Self {
            ed,
            renderer: Renderer::default(),
            screen,
            overlays: Vec::new(),
            back: Vec::new(),
            scrolls: FxHashMap::default(),
            hover: None,
            press: None,
            down: None,
            tween: None,
            change: Value::Null,
            deck: None,
            controls: Controls::default(),
            reels: FxHashMap::default(),
            clock: FxHashMap::default(),
        };
        player.prepare()?;
        Ok(player)
    }

    pub(super) fn screen(&self) -> Id {
        self.screen
    }

    pub(super) fn editor(&mut self) -> &mut Editor {
        &mut self.ed
    }

    pub(super) fn doc(&self) -> &crate::doc::Document {
        &self.ed.doc
    }

    pub(super) fn hop(&mut self, to: Hop, look: &Reaction) -> Result<()> {
        match to {
            Hop::Slide(id) => return self.show(id, look, false),
            Hop::Step => self.told("STEP", look, None),
            Hop::End => self.told("END", look, None),
        }
        Ok(())
    }

    pub(super) fn node(&mut self, id: Id) -> Option<std::sync::Arc<Node>> {
        self.ed.scene.node(&self.ed.doc, id)
    }

    pub(super) fn size(&mut self, id: Id) -> [f32; 2] {
        self.node(id).map_or([1.0; 2], |n| n.size)
    }

    /// What the window has to show, and what the last action did.
    pub fn state(&mut self) -> Value {
        let screen = self.screen;
        let [width, height] = self.size(screen);
        let name = self.node(screen).map_or_else(String::new, |n| n.name.to_string());
        let mut overlays = Vec::new();
        for i in 0..self.overlays.len() {
            let (frame, at, look) = { let o = &self.overlays[i]; (o.frame, o.at, o.look) };
            let [w, h] = self.size(frame);
            let dim = look.dim.map(show_color);
            overlays.push(json!({"id": frame.to_string(), "x": at.x, "y": at.y, "width": w, "height": h, "dim": dim}));
        }
        let delay = self.waits().or_else(|| self.delayed().map(|(_, r)| r.delay));
        let deck = self.deck_state();
        let motions = self.motions();
        json!({
            "screen": {"id": screen.to_string(), "name": name, "width": width, "height": height},
            "overlays": overlays,
            "change": std::mem::take(&mut self.change),
            "delay": delay,
            "canBack": !self.back.is_empty(),
            "deck": deck,
            "controls": self.controls_state(),
            "motions": motions,
        })
    }

    // ── Finding reactions ────────────────────────────────────────────────

    /// Reactions of a layer. An instance has those of its component unless it has its own.
    fn reactions(&mut self, id: Id) -> Vec<Reaction> {
        let Some(node) = self.node(id) else { return Vec::new() };
        if !node.extra.reactions.is_empty() {
            return node.extra.reactions.to_vec();
        }
        let main = node.instance().and_then(|i| self.ed.doc.get(i.main));
        main.map_or_else(Vec::new, |m| m.extra.reactions.to_vec())
    }

    /// The frontmost layer under a point of `id` for which `test` finds something.
    pub(super) fn under<T>(&mut self, id: Id, at: Point, depth: usize, test: &mut dyn FnMut(&mut Self, Id) -> Option<T>) -> Option<(Id, T)> {
        let node = self.node(id).filter(|n| n.visible && depth < DEEPEST)?;
        // What a control opened is in front, wherever it is among the layers.
        for content in if depth == 0 { self.lifted(id) } else { Vec::new() }.into_iter().rev() {
            let to = self.ed.scene.world(&self.ed.doc, id).inverse() * self.ed.scene.world(&self.ed.doc, content);
            if to.determinant().abs() > 1e-12
                && let Some(found) = self.under(content, to.inverse() * at, 1, test)
            {
                return Some(found);
            }
        }
        let inside = node.rect().contains(at);
        if node.clips && !inside {
            return None;
        }
        for child in self.ed.scene.children(&self.ed.doc, id).into_iter().rev() {
            let Some(affine) = self.node(child).map(|n| n.transform.affine()) else { continue };
            if affine.determinant().abs() < 1e-12 {
                continue;
            }
            if let Some(found) = self.under(child, affine.inverse() * at, depth + 1, test) {
                return Some(found);
            }
        }
        if !inside {
            return None;
        }
        test(self, id).map(|found| (id, found))
    }

    /// The frontmost layer that reacts to one of the wanted triggers.
    fn reacting(&mut self, id: Id, at: Point, wants: Wants) -> Option<(Id, Reaction)> {
        self.under(id, at, 0, &mut |p, id| p.reactions(id).into_iter().find(|r| wants(r.trigger) && r.connection != Connection::None))
    }

    /// The shown frame under a point: its place among the layers and the point inside it.
    pub(super) fn frame_under(&mut self, at: Point) -> (usize, Id, Point) {
        for i in (0..self.overlays.len()).rev() {
            let (frame, place) = (self.overlays[i].frame, self.overlays[i].at);
            let [w, h] = self.size(frame);
            let local = at - place;
            if Rect::new(0.0, 0.0, w.into(), h.into()).contains(local) {
                return (i + 1, frame, local);
            }
        }
        (0, self.screen, at)
    }

    fn delayed(&mut self) -> Option<(Id, Reaction)> {
        let mut stack: Vec<Id> = std::iter::once(self.screen).chain(self.overlays.iter().map(|o| o.frame)).collect();
        let mut soonest: Option<(Id, Reaction)> = None;
        while let Some(id) = stack.pop() {
            if self.node(id).is_none_or(|n| !n.visible) {
                continue;
            }
            // shortcut: one timer runs at a time, the soonest; screens with several restart the others.
            for reaction in self.reactions(id).into_iter().filter(|r| r.trigger == Trigger::Delay) {
                if soonest.as_ref().is_none_or(|(_, r)| reaction.delay < r.delay) {
                    soonest = Some((id, reaction));
                }
            }
            stack.extend(self.ed.scene.children(&self.ed.doc, id));
        }
        soonest
    }

    // ── Events ───────────────────────────────────────────────────────────

    /// The pointer moved, was pressed or let go at a point of the screen.
    pub fn pointer(&mut self, kind: &str, at: Point) -> Result<()> {
        match kind {
            "MOVE" => self.moved(at),
            "LEAVE" => {
                self.control_left()?;
                self.leave_hover()?;
                self.let_go()
            }
            "DOWN" => {
                self.down = Some(at);
                self.control_pressed(at)?;
                let (_, frame, local) = self.frame_under(at);
                if let Some((layer, reaction)) = self.reacting(frame, local, |t| matches!(t, Trigger::Press | Trigger::Down)) {
                    let undo = self.act(layer, &reaction)?;
                    self.press = Some(Held { layer, undo: undo.filter(|_| reaction.trigger == Trigger::Press), reaction });
                }
                Ok(())
            }
            "UP" => self.released(at),
            other => Err(format!("the pointer cannot `{other}`")),
        }
    }

    fn moved(&mut self, at: Point) -> Result<()> {
        self.control_moved(at)?;
        let (_, frame, local) = self.frame_under(at);
        let found = self.reacting(frame, local, |t| matches!(t, Trigger::Hover | Trigger::Enter | Trigger::Leave));
        let layer = found.as_ref().map(|(id, _)| *id);
        if self.hover.as_ref().map(|h| h.layer) == layer {
            return Ok(());
        }
        // Something shown while hovering stays while the pointer is on it.
        if let Some(Held { undo: Some(Undo::Overlay(shown)), .. }) = &self.hover
            && *shown == frame
        {
            return Ok(());
        }
        self.leave_hover()?;
        let Some((layer, reaction)) = found else { return Ok(()) };
        let undo = if reaction.trigger == Trigger::Leave { None } else { self.act(layer, &reaction)? };
        self.hover = Some(Held { layer, undo: undo.filter(|_| reaction.trigger == Trigger::Hover), reaction });
        Ok(())
    }

    fn leave_hover(&mut self) -> Result<()> {
        let Some(held) = self.hover.take() else { return Ok(()) };
        self.revert(held.undo, &held.reaction)?;
        let leave = self.reactions(held.layer).into_iter().find(|r| r.trigger == Trigger::Leave);
        if let Some(leave) = leave {
            self.act(held.layer, &leave)?;
        }
        Ok(())
    }

    fn let_go(&mut self) -> Result<()> {
        self.down = None;
        let Some(held) = self.press.take() else { return Ok(()) };
        self.revert(held.undo, &held.reaction)
    }

    fn released(&mut self, at: Point) -> Result<()> {
        let down = self.down;
        self.let_go()?;
        let Some(down) = down else { return Ok(()) };
        let is_taken = self.control_released(at, down.distance(at) <= DRAG)?;
        let wants: Wants = if down.distance(at) > DRAG { |t| t == Trigger::Drag } else { |t| matches!(t, Trigger::Click | Trigger::Up) };
        let (layer, frame, local) = self.frame_under(down);
        if let Some((id, reaction)) = self.reacting(frame, local, wants) {
            self.act(id, &reaction)?;
        } else if is_taken {
        } else if layer < self.overlays.len() && self.overlays.last().is_some_and(|o| o.look.closes_outside) {
            self.close_overlay(&Reaction::default());
        } else if self.deck.is_some() && down.distance(at) <= DRAG {
            self.next()?;
        }
        Ok(())
    }

    /// The time of the soonest delayed reaction has come.
    pub fn delay_over(&mut self) -> Result<()> {
        if self.waits().is_some() {
            return self.next();
        }
        let Some((id, reaction)) = self.delayed() else { return Ok(()) };
        self.act(id, &reaction).map(|_| ())
    }

    pub fn go_back(&mut self) -> Result<()> {
        self.act_back(&Reaction::default())
    }

    // ── Actions ──────────────────────────────────────────────────────────

    fn act(&mut self, source: Id, reaction: &Reaction) -> Result<Option<Undo>> {
        match reaction.connection {
            Connection::None => Ok(None),
            Connection::Url => {
                self.change = json!({"what": "URL", "url": &*reaction.url});
                Ok(None)
            }
            Connection::Back => {
                self.act_back(reaction)?;
                Ok(None)
            }
            Connection::Close => {
                self.close_overlay(reaction);
                Ok(None)
            }
            Connection::Node => self.navigate(source, reaction),
        }
    }

    fn act_back(&mut self, reaction: &Reaction) -> Result<()> {
        self.back.pop().map_or(Ok(()), |last| self.show(last, reaction, true))
    }

    fn close_overlay(&mut self, reaction: &Reaction) {
        if self.overlays.pop().is_some() {
            self.sync_open();
            self.told("CLOSE", reaction, None);
        }
    }

    fn navigate(&mut self, source: Id, reaction: &Reaction) -> Result<Option<Undo>> {
        let Some(target) = reaction.target.filter(|t| self.ed.doc.get(*t).is_some()) else { return Ok(None) };
        match reaction.navigation {
            Navigation::Navigate => {
                if target != self.screen || !self.overlays.is_empty() {
                    self.back.push(self.screen);
                    self.back.drain(..self.back.len().saturating_sub(HISTORY));
                    self.show(target, reaction, false)?;
                }
                Ok(None)
            }
            Navigation::Swap if self.overlays.is_empty() => {
                self.show(target, reaction, false)?;
                Ok(None)
            }
            Navigation::Swap => {
                self.overlays.pop();
                self.open(source, target, reaction)?;
                Ok(None)
            }
            Navigation::Overlay => {
                if self.overlays.iter().any(|o| o.frame == target) {
                    return Ok(None);
                }
                self.open(source, target, reaction)?;
                Ok(Some(Undo::Overlay(target)))
            }
            Navigation::ScrollTo => {
                self.scroll_to(target, reaction);
                Ok(None)
            }
            Navigation::ChangeTo => self.change_to(source, target, reaction),
        }
    }

    fn show(&mut self, screen: Id, reaction: &Reaction, is_back: bool) -> Result<()> {
        self.close_controls()?;
        let before = self.before(reaction).map(|ed| (ed, self.screen));
        self.screen = screen;
        self.overlays.clear();
        self.scrolls.clear();
        self.clock.clear();
        (self.hover, self.press) = (None, None);
        self.pose_scrolls();
        self.prepare()?;
        self.slide_shown();
        self.tween = before.map(|(ed, from)| (0, Tween::new(ed, from, &mut self.ed, screen)));
        self.told("SCREEN", reaction, Some(is_back));
        Ok(())
    }

    pub(super) fn open(&mut self, source: Id, frame: Id, reaction: &Reaction) -> Result<()> {
        let look = self.node(frame).map_or_else(OverlayLook::default, |n| n.extra.overlay);
        let ([sw, sh], [w, h]) = (self.size(self.screen).map(f64::from), self.size(frame).map(f64::from));
        let (left, middle, right) = (0.0, (sw - w) / 2.0, sw - w);
        let at = match look.place {
            OverlayPlace::Center => Vec2::new(middle, (sh - h) / 2.0),
            OverlayPlace::TopLeft => Vec2::new(left, 0.0),
            OverlayPlace::TopCenter => Vec2::new(middle, 0.0),
            OverlayPlace::TopRight => Vec2::new(right, 0.0),
            OverlayPlace::BottomLeft => Vec2::new(left, sh - h),
            OverlayPlace::BottomCenter => Vec2::new(middle, sh - h),
            OverlayPlace::BottomRight => Vec2::new(right, sh - h),
            // Below the layer that opened it.
            OverlayPlace::Manual => {
                let area = self.within_screen(source);
                Vec2::new(area.x0, area.y1)
            }
        };
        self.clock.remove(&frame);
        self.overlays.push(Overlay { frame, at, look });
        self.prepare()?;
        self.told("OVERLAY", reaction, None);
        Ok(())
    }

    /// The box of a layer on the shown screen or overlay.
    pub(super) fn within_screen(&mut self, id: Id) -> Rect {
        let rect = self.node(id).map_or(Rect::ZERO, |n| n.rect());
        self.place_on_screen(id).transform_rect_bbox(rect)
    }

    /// From the coordinates of a layer to those of the screen.
    pub(super) fn place_on_screen(&mut self, id: Id) -> Affine {
        let mut root = id;
        let shown = |p: &Self, id: Id| id == p.screen || p.overlays.iter().any(|o| o.frame == id);
        while !shown(self, root)
            && let Some(parent) = self.ed.scene.parent(&self.ed.doc, root)
        {
            root = parent;
        }
        let base = self.overlays.iter().find(|o| o.frame == root).map_or(Vec2::ZERO, |o| o.at);
        Affine::translate(base) * self.ed.scene.world(&self.ed.doc, root).inverse() * self.ed.scene.world(&self.ed.doc, id)
    }

    fn change_to(&mut self, source: Id, target: Id, reaction: &Reaction) -> Result<Option<Undo>> {
        let set = set_of(&self.ed.doc, target);
        let mut at = Some(source);
        while let Some(id) = at {
            let main = self.node(id).and_then(|n| n.instance().map(|i| i.main));
            if let Some(main) = main.filter(|m| *m == target || (set.is_some() && set_of(&self.ed.doc, *m) == set)) {
                // A control turns by itself, and a reaction would turn it back.
                if self.spec(id).is_some() {
                    return Ok(None);
                }
                self.swap(id, target, reaction)?;
                return Ok(Some(Undo::Swap { instance: id, main }));
            }
            at = self.ed.scene.parent(&self.ed.doc, id);
        }
        Ok(None)
    }

    fn swap(&mut self, instance: Id, main: Id, reaction: &Reaction) -> Result<()> {
        let before = self.before(reaction);
        let index = self.layer_of(instance);
        self.ed.edit("state", |tx| tx.swap(instance, main))?;
        self.pose_scrolls();
        let frame = if index == 0 { self.screen } else { self.overlays[index - 1].frame };
        self.tween = before.map(|ed| (index, Tween::new(ed, frame, &mut self.ed, frame)));
        self.told("STATE", reaction, None);
        self.change["layer"] = index.into();
        Ok(())
    }

    pub(super) fn layer_of(&mut self, id: Id) -> usize {
        let mut at = Some(id);
        while let Some(id) = at {
            if let Some(i) = self.overlays.iter().position(|o| o.frame == id) {
                return i + 1;
            }
            at = self.ed.scene.parent(&self.ed.doc, id);
        }
        0
    }

    fn revert(&mut self, undo: Option<Undo>, reaction: &Reaction) -> Result<()> {
        match undo {
            Some(Undo::Swap { instance, main }) if self.node(instance).is_some() => self.swap(instance, main, reaction),
            Some(Undo::Overlay(frame)) => {
                if self.overlays.iter().any(|o| o.frame == frame) {
                    self.overlays.retain(|o| o.frame != frame);
                    self.told("CLOSE", reaction, None);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The document before a change that will be animated layer by layer.
    pub(super) fn before(&mut self, reaction: &Reaction) -> Option<Editor> {
        (reaction.transition == Transition::SmartAnimate).then(|| {
            let mut ed = self.ed.fork();
            // Layers inside instances have other ids there.
            let real = self.scrolls.iter().filter(|(id, _)| !id.is_virtual()).map(|(id, by)| (*id, *by)).collect();
            pose_scrolls(&mut ed, &real);
            ed
        })
    }

    pub(super) fn told(&mut self, what: &str, reaction: &Reaction, is_back: Option<bool>) {
        self.change = json!({
            "what": what,
            "transition": reaction.transition.public(),
            "easing": reaction.easing.public(),
            "duration": reaction.duration,
            "back": is_back.unwrap_or(false),
            "smart": self.tween.is_some() || self.is_building(),
        });
    }

    // ── Scrolling ────────────────────────────────────────────────────────

    /// How far the content of a frame reaches beyond it.
    fn reach(&mut self, frame: Id) -> Vec2 {
        let Some(node) = self.node(frame) else { return Vec2::ZERO };
        let mut end = Point::ZERO;
        for child in self.ed.scene.children(&self.ed.doc, frame) {
            let Some(child) = self.ed.scene.node(&self.ed.doc, child).filter(|n| n.visible && !n.extra.fixed) else { continue };
            let area = child.transform.affine().transform_rect_bbox(child.rect());
            end = Point::new(end.x.max(area.x1), end.y.max(area.y1));
        }
        let shift = self.scrolls.get(&frame).copied().unwrap_or(Vec2::ZERO);
        let padding = node.stack.as_ref().map_or([0.0; 4], |s| s.padding);
        let end = end + shift + Vec2::new(padding[1].into(), padding[2].into());
        let allowed = node.extra.scroll;
        let more = [end.x - f64::from(node.size[0]), end.y - f64::from(node.size[1])];
        Vec2::new(if allowed[0] { more[0].max(0.0) } else { 0.0 }, if allowed[1] { more[1].max(0.0) } else { 0.0 })
    }

    /// Scroll the innermost frame under a point that can. Returns whether one did.
    pub fn scroll(&mut self, at: Point, by: Vec2) -> bool {
        let (_, frame, local) = self.frame_under(at);
        let mut chain = Vec::new();
        self.scrolling(frame, local, &mut chain, 0);
        for id in chain.into_iter().rev() {
            let most = self.reach(id);
            let old = self.scrolls.get(&id).copied().unwrap_or(Vec2::ZERO);
            let new = Vec2::new((old.x + by.x).clamp(0.0, most.x), (old.y + by.y).clamp(0.0, most.y));
            if new != old {
                self.scrolls.insert(id, new);
                self.pose_scrolls();
                return true;
            }
        }
        false
    }

    fn scrolling(&mut self, id: Id, at: Point, chain: &mut Vec<Id>, depth: usize) {
        let Some(node) = self.node(id).filter(|n| n.visible && depth < DEEPEST && n.rect().contains(at)) else { return };
        if node.extra.scroll != [false; 2] {
            chain.push(id);
        }
        for child in self.ed.scene.children(&self.ed.doc, id).into_iter().rev() {
            let Some(affine) = self.node(child).map(|n| n.transform.affine()).filter(|a| a.determinant().abs() > 1e-12) else { continue };
            let known = chain.len();
            self.scrolling(child, affine.inverse() * at, chain, depth + 1);
            if chain.len() > known {
                return;
            }
        }
    }

    fn scroll_to(&mut self, target: Id, reaction: &Reaction) {
        let mut at = self.ed.scene.parent(&self.ed.doc, target);
        while let Some(id) = at {
            if self.node(id).is_some_and(|n| n.extra.scroll != [false; 2]) {
                let place = self.ed.scene.world(&self.ed.doc, id).inverse() * self.ed.scene.world(&self.ed.doc, target);
                let most = self.reach(id);
                let old = self.scrolls.get(&id).copied().unwrap_or(Vec2::ZERO);
                let new = place.translation() + old;
                self.scrolls.insert(id, Vec2::new(new.x.clamp(0.0, most.x), new.y.clamp(0.0, most.y)));
                self.pose_scrolls();
                self.told("SCROLL", reaction, None);
                return;
            }
            at = self.ed.scene.parent(&self.ed.doc, id);
        }
        // The window scrolls a screen that is taller than it.
        let area = self.within_screen(target);
        self.told("SCROLL", reaction, None);
        self.change["to"] = json!([area.x0, area.y0]);
    }

    pub(super) fn pose_scrolls(&mut self) {
        self.pose_all(1.0);
    }

    fn pose_all(&mut self, t: f64) {
        pose_scrolls(&mut self.ed, &self.scrolls);
        self.pose_builds(t);
        self.pose_motions();
    }

    // ── Pictures ─────────────────────────────────────────────────────────

    /// The screen (0) or an overlay. While it turns into something else, as it is at `t`, and
    /// when it moves, `seconds` after it began.
    pub fn picture(&mut self, layer: usize, zoom: f64, t: f64, seconds: Option<f64>) -> Result<Pixmap> {
        let frame = if layer == 0 { self.screen } else { self.overlays.get(layer - 1).ok_or("the overlay was closed")?.frame };
        let lifted = self.lifted(frame);
        let mut leftovers = None;
        if self.tween.as_ref().is_none_or(|(at, _)| *at != layer) && self.tick(frame, seconds) {
            self.pose_scrolls();
        }
        if let Some((_, mut tween)) = self.tween.take_if(|(at, _)| *at == layer) {
            if t < 1.0 {
                tween.pose(&mut self.ed, t as f32);
                if tween.has_leftovers() {
                    let from = tween.from;
                    leftovers = Some(draw(&mut self.renderer, &mut tween.before, from, &[], zoom));
                }
                self.tween = Some((layer, tween));
            } else {
                self.tick(frame, seconds);
                self.pose_scrolls();
            }
        }
        if layer == 0 && self.is_building() {
            self.pose_all(t);
            if t >= 1.0 {
                self.built();
            }
        }
        let mut out = draw(&mut self.renderer, &mut self.ed, frame, &lifted, zoom);
        if let Some(over) = leftovers {
            lay_over(&mut out, &over);
        }
        Ok(out)
    }
}

/// Show the frames in `scrolls` moved, and everything else as it is.
fn pose_scrolls(ed: &mut Editor, scrolls: &FxHashMap<Id, Vec2>) {
    for id in ed.scene.posed() {
        ed.scene.pose(&ed.doc, id, None);
    }
    for (frame, by) in scrolls {
        for child in ed.scene.children(&ed.doc, *frame) {
            let Some(node) = ed.scene.node(&ed.doc, child).filter(|n| !n.extra.fixed) else { continue };
            let transform = Matrix::from_affine(Affine::translate(-*by) * node.transform.affine());
            ed.scene.pose(&ed.doc, child, Some(Node { transform, ..Node::clone(&node) }.into()));
        }
    }
}

fn draw(renderer: &mut Renderer, ed: &mut Editor, frame: Id, lifted: &[Id], zoom: f64) -> Pixmap {
    let [w, h] = ed.scene.node(&ed.doc, frame).map_or([1.0; 2], |n| n.size.map(f64::from));
    let zoom = zoom.min(8192.0 / w.max(h).max(1.0)).max(1e-3);
    let [width, height] = [w, h].map(|v| (v * zoom).round().max(1.0) as u16);
    // Fill the picture to its last pixel, so that nothing behind it shines through at the edge.
    let view = Affine::scale_non_uniform(f64::from(width) / w.max(1e-3), f64::from(height) / h.max(1e-3)) * ed.scene.world(&ed.doc, frame).inverse();
    renderer.render_lifted(&ed.doc, &mut ed.scene, &*ed.origin, frame, lifted, Shot { view, width, height, background: None })
}

/// Compose a picture over another one of the same size. Both have premultiplied colors.
fn lay_over(base: &mut Pixmap, over: &Pixmap) {
    if (base.width(), base.height()) != (over.width(), over.height()) {
        return;
    }
    for (under, top) in base.data_as_u8_slice_mut().as_chunks_mut::<4>().0.iter_mut().zip(over.data_as_u8_slice().as_chunks::<4>().0) {
        let rest = 255 - u32::from(top[3]);
        for (a, b) in under.iter_mut().zip(top) {
            *a = (u32::from(*b) + (u32::from(*a) * rest + 127) / 255).min(255) as u8;
        }
    }
}

impl Desk {
    /// Start a prototype at a frame, at the frame around the selection, or at the first start.
    pub(super) fn play(&mut self, args: Args) -> Result<Value> {
        let wanted = if args.get("id").is_some() { Some(self.id(args, "id")?) } else { self.session.selection.first().copied() };
        let page = self.session.page;
        let ed = &mut self.session.ed;
        let frames: Vec<Id> = ed.doc.subtree(page).into_iter().filter(|id| ed.doc.get(*id).is_some_and(|n| is_screen(&ed.doc, n))).collect();
        let around = wanted.and_then(|id| {
            let mut at = Some(id);
            while let Some(id) = at {
                if frames.contains(&id) {
                    return Some(id);
                }
                at = ed.scene.parent(&ed.doc, id);
            }
            None
        });
        let start = frames.iter().find(|id| ed.doc.get(**id).is_some_and(|n| n.extra.is_start)).copied();
        let slides = if args.flag("slides")? { slides::of_page(&ed.doc, &mut ed.scene, page) } else { Vec::new() };
        let shown = slides.iter().find(|id| !slides::about(&ed.doc, **id).skipped).copied();
        let first = around.or(shown).or(start).or(frames.first().copied()).ok_or("the page has no frame to play")?;
        let slides: Vec<Id> = slides.into_iter().filter(|id| *id == first || !slides::about(&ed.doc, *id).skipped).collect();
        let player = self.player.insert(Player::new(ed.fork(), first)?);
        if !slides.is_empty() {
            player.present(slides);
        }
        Ok(player.state())
    }

    pub(super) fn play_step(&mut self, name: &str, args: Args) -> Result<Value> {
        let player = self.player.as_mut().ok_or("no prototype is playing")?;
        let at = |key: &str| numbers::<2>(args, key).map(|[x, y]| Point::new(x, y));
        match name {
            "play_pointer" => player.pointer(args.text("kind")?, at("at")?)?,
            "play_scroll" => {
                let scrolled = player.scroll(at("at")?, at("by")?.to_vec2());
                let mut out = player.state();
                out["scrolled"] = scrolled.into();
                return Ok(out);
            }
            "play_delay" => player.delay_over()?,
            "play_next" => player.next()?,
            "play_previous" => player.previous()?,
            "play_type" => player.typed(args)?,
            "play_key" => {
                let handled = player.key(args.text("key")?, args.flag("back")?)?;
                let mut out = player.state();
                out["handled"] = handled.into();
                return Ok(out);
            }
            _ => player.go_back()?,
        }
        Ok(player.state())
    }

    /// See [`Player::picture`].
    pub fn play_picture(&mut self, layer: usize, zoom: f64, t: f64, seconds: Option<f64>) -> Result<Pixmap> {
        self.player.as_mut().ok_or("no prototype is playing")?.picture(layer, zoom, t, seconds)
    }
}

/// Frames directly on the page or in a section are the screens.
fn is_screen(doc: &crate::doc::Document, node: &Node) -> bool {
    matches!(node.kind, Kind::Frame | Kind::Component | Kind::Instance) && node.visible && doc.get(node.parent).is_some_and(|p| matches!(p.kind, Kind::Page | Kind::Section))
}
