//! Slides one after the other, and the layers that come and go on each of them.

use super::play::{Hop, Player};
use crate::{
    api::Named,
    doc::Result,
    ease,
    edit::Editor,
    id::Id,
    node::{Easing, Matrix, Node, Reaction, Transition},
    slides::{self, About},
};
use kurbo::{Affine, Vec2};
use serde_json::{Value, json};

/// Seconds a layer takes to appear when it does not say.
const APPEARS: f32 = 0.5;

/// A layer that comes onto its slide, or leaves it.
struct Build {
    layer: Id,
    leaves: bool,
    /// The side it comes from, or none when it fades.
    side: Option<Vec2>,
    duration: f32,
    easing: Easing,
}

/// What one click shows: layers that move one after the other.
struct Step {
    builds: Vec<Build>,
    /// Plays without a click.
    by_itself: bool,
}

pub(super) struct Deck {
    slides: Vec<Id>,
    at: usize,
    steps: Vec<Step>,
    /// Steps of the slide that were shown.
    done: usize,
    /// The last of them still moves.
    moving: bool,
}

fn steps_of(ed: &mut Editor, slide: Id) -> Vec<Step> {
    // Layers hidden a moment ago are part of it.
    for id in ed.scene.posed() {
        ed.scene.pose(&ed.doc, id, None);
    }
    let mut found = Vec::new();
    let mut stack = vec![slide];
    while let Some(id) = stack.pop() {
        let Some(node) = ed.scene.node(&ed.doc, id).filter(|n| n.visible) else { continue };
        if let Some(own) = node.own("appears").filter(|_| id != slide) {
            found.push((own["order"].as_f64().unwrap_or(0.0), id, own));
        }
        stack.extend(ed.scene.children(&ed.doc, id).into_iter().rev());
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut steps: Vec<Step> = Vec::new();
    for (_, layer, own) in found {
        let follows = own["trigger"] == "AFTER_PREVIOUS";
        let side = own["style"].as_str().and_then(|s| s.strip_prefix("SLIDE_FROM_")).map(|side| match side {
            "LEFT" => Vec2::new(-1.0, 0.0),
            "RIGHT" => Vec2::new(1.0, 0.0),
            "TOP" => Vec2::new(0.0, -1.0),
            _ => Vec2::new(0.0, 1.0),
        });
        let build = Build {
            layer,
            leaves: own["phase"] == "OUT",
            side,
            duration: own["duration"].as_f64().map_or(APPEARS, |v| v as f32),
            easing: Named::read(&own["easing"], "easing").unwrap_or_default(),
        };
        match steps.last_mut().filter(|_| follows) {
            Some(last) => last.builds.push(build),
            None => steps.push(Step { builds: vec![build], by_itself: follows }),
        }
    }
    steps
}

impl Step {
    fn duration(&self) -> f32 {
        self.builds.iter().map(|b| b.duration).sum()
    }
}

impl Player {
    /// Show these slides one after the other, from the one that is shown.
    pub fn present(&mut self, slides: Vec<Id>) {
        let at = slides.iter().position(|id| *id == self.screen()).unwrap_or(0);
        self.deck = Some(Deck { slides, at, steps: Vec::new(), done: 0, moving: false });
        self.arrive(false);
    }

    /// Get the shown slide ready: nothing of its build yet, or all of it when coming back.
    fn arrive(&mut self, is_back: bool) {
        let screen = self.screen();
        let steps = steps_of(self.editor(), screen);
        if let Some(deck) = &mut self.deck {
            deck.done = if is_back { steps.len() } else { 0 };
            deck.steps = steps;
            deck.moving = false;
        }
        self.pose_scrolls();
    }

    /// Go on: the next step of this slide, or the next slide.
    pub fn next(&mut self) -> Result<()> {
        let Some(deck) = &mut self.deck else { return Ok(()) };
        if let Some(step) = deck.steps.get(deck.done) {
            let duration = step.duration();
            deck.done += 1;
            deck.moving = true;
            self.hop(Hop::Step, &Reaction { transition: Transition::Dissolve, easing: Easing::Linear, duration, ..Reaction::default() })?;
            return Ok(());
        }
        if deck.at + 1 >= deck.slides.len() {
            return self.hop(Hop::End, &Reaction::default());
        }
        let from = deck.slides[deck.at];
        deck.at += 1;
        let to = deck.slides[deck.at];
        let look = self.editor().doc.get(from).and_then(|n| n.own("slide")).unwrap_or_default();
        let transition = Named::read(&look["transition"], "transition").unwrap_or(Transition::Instant);
        let duration = look["duration"].as_f64().map_or(0.3, |v| v as f32);
        let easing = Named::read(&look["easing"], "easing").unwrap_or_default();
        self.hop(Hop::Slide(to), &Reaction { transition, duration, easing, ..Reaction::default() })
    }

    /// Go back one step, or to the slide before as it was left.
    pub fn previous(&mut self) -> Result<()> {
        let Some(deck) = &mut self.deck else { return Ok(()) };
        deck.moving = false;
        if deck.done > 0 {
            deck.done -= 1;
            self.pose_scrolls();
            self.hop(Hop::Step, &Reaction::default())?;
        } else if deck.at > 0 {
            deck.at -= 1;
            let to = deck.slides[deck.at];
            self.hop(Hop::Slide(to), &Reaction::default())?;
            self.arrive(true);
        }
        Ok(())
    }

    /// Another slide is on the screen.
    pub(super) fn slide_shown(&mut self) {
        let screen = self.screen();
        let Some(deck) = &mut self.deck else { return };
        deck.at = deck.slides.iter().position(|id| *id == screen).unwrap_or(deck.at);
        self.arrive(false);
    }

    /// Seconds until the show goes on without a click.
    pub(super) fn waits(&mut self) -> Option<f32> {
        let deck = self.deck.as_ref()?;
        match deck.steps.get(deck.done) {
            Some(step) => step.by_itself.then_some(0.0),
            None if deck.at + 1 < deck.slides.len() => {
                let own = self.doc().get(deck.slides[deck.at])?.own("slide")?;
                own["delay"].as_f64().map(|v| v as f32)
            }
            None => None,
        }
    }

    pub(super) fn deck_state(&mut self) -> Value {
        let Some(deck) = &self.deck else { return Value::Null };
        let (at, count, done, steps) = (deck.at, deck.slides.len(), deck.done, deck.steps.len());
        let after = deck.slides.get(at + 1).map(|id| id.to_string());
        let screen = self.screen();
        let About { notes, .. } = slides::about(self.doc(), screen);
        json!({"index": at, "count": count, "step": done, "steps": steps, "notes": notes, "next": after})
    }

    pub(super) fn is_building(&self) -> bool {
        self.deck.as_ref().is_some_and(|d| d.moving)
    }

    pub(super) fn built(&mut self) {
        if let Some(deck) = &mut self.deck {
            deck.moving = false;
        }
    }

    /// Put the layers that come and go where they are after the share `t` of the last step.
    pub(super) fn pose_builds(&mut self, t: f64) {
        let Some(deck) = self.deck.take() else { return };
        let ed = self.editor();
        let slide = ed.scene.node(&ed.doc, deck.slides[deck.at]).map_or([1.0; 2], |n| n.size).map(f64::from);
        for (index, step) in deck.steps.iter().enumerate() {
            let is_last = index + 1 == deck.done && deck.moving;
            let mut time = if is_last { t * f64::from(step.duration()) } else { 0.0 };
            for build in &step.builds {
                let part = if is_last {
                    let part = (time / f64::from(build.duration).max(1e-6)).clamp(0.0, 1.0);
                    time -= f64::from(build.duration);
                    ease::at(build.easing, part)
                } else {
                    f64::from(u8::from(index < deck.done))
                };
                let shown = if build.leaves { 1.0 - part } else { part };
                pose(ed, build, shown, slide);
            }
        }
        self.deck = Some(deck);
    }
}

/// A layer that is there by the share `shown`.
fn pose(ed: &mut Editor, build: &Build, shown: f64, slide: [f64; 2]) {
    if shown == 1.0 {
        return;
    }
    let Some(node) = ed.scene.node(&ed.doc, build.layer) else { return };
    let mut out = Node::clone(&node);
    out.visible = shown > 0.0 || build.side.is_some() && shown != 0.0;
    match build.side {
        None => out.opacity *= shown.clamp(0.0, 1.0) as f32,
        Some(side) => {
            // As far as the slide is long, so that the layer starts outside of it.
            let by = Vec2::new(side.x * slide[0], side.y * slide[1]) * (1.0 - shown);
            out.transform = Matrix::from_affine(Affine::translate(by) * node.transform.affine());
        }
    }
    ed.scene.pose(&ed.doc, build.layer, Some(out.into()));
}
