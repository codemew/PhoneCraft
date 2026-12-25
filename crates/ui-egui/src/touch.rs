//! Fingers on a touch screen, turned into what the interface already understands.
//!
//! The interface is built for a mouse: a press on a slider moves it at once, and a context menu
//! opens on a real right click. A window toolkit's own touch emulation (finger down = button down)
//! then makes a phone unusable: a finger that wants to scroll the Edit panel lands on a slider and
//! changes the photo. So [`Gestures`] waits until it is clear what a finger does, and only then
//! says so:
//!
//! - a tap is a click, two quick taps are a double click;
//! - touch and hold is a right click, which opens the context menu of what is under the finger;
//! - a finger moving up or down scrolls, wherever it lands, with a glide after it lifts;
//! - a finger moving sideways drags what is under it (a slider, a splitter, a photo onto an album);
//! - on a [`canvas`] (the photo, the map, a curve) a finger drags in every direction;
//! - on a [`strip`] (the filmstrip) a finger moving sideways scrolls;
//! - two fingers pinch and pan ([`pinch`]): no button goes down, so neither finger paints or drags.
//!
//! The host turns this on by setting [`crate::LightcraftApp::touch`]; a desktop leaves it off and
//! nothing here runs. egui itself gets no [`egui::Event::Touch`]: having seen one, every
//! [`egui::ScrollArea`] takes the drags on it for scrolling, and no slider in it can be moved.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use crate::LightcraftApp;
use egui::{Context, Event, LayerId, Modifiers, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect, TouchPhase, Vec2, vec2};

/// How far a finger may wander and still be tapping or holding (Android's touch slop, in points).
const SLOP: f32 = 8.0;
/// Touch and hold takes this long unless the host knows the user's own setting.
pub const HOLD_SECS: f64 = 0.45;
/// The speed (points per second) a glide starts and ends at, and the fastest one.
const GLIDE_START: f32 = 60.0;
const GLIDE_END: f32 = 12.0;
const GLIDE_MAX: f32 = 6000.0;
/// The time in which a glide loses 63 % of its speed.
const GLIDE_TAU: f32 = 0.35;
/// The finger's speed as it lifts is measured over this much of its last movement.
const SPEED_WINDOW: f64 = 0.1;

/// What a finger does on a part of the screen that is not an ordinary panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// Dragged in every direction; touch and hold opens its menu.
    Canvas,
    /// A canvas a tool paints on: touch and hold presses instead of opening a menu.
    Paint,
    /// Scrolls sideways.
    Strip,
}

type Surfaces = Arc<Mutex<Vec<(LayerId, Rect, Surface)>>>;

fn surfaces_id() -> egui::Id {
    egui::Id::unique("touch-surfaces")
}

/// A finger this near (points) to a small button or a thin edge hits it, if nothing else is nearer.
const REACH: f32 = 14.0;

/// Forget the surfaces of the last pass, before this one draws its own.
pub(crate) fn begin_pass(ctx: &Context) {
    if ctx.global_style().interaction.interact_radius != REACH {
        ctx.all_styles_mut(|style| style.interaction.interact_radius = REACH);
    }
    ctx.data_mut(|d| d.insert_temp(surfaces_id(), Surfaces::default()));
}

fn record(ui: &egui::Ui, rect: Rect, surface: Surface) {
    // (absent without touch: nothing to record)
    if let Some(list) = ui.ctx().data(|d| d.get_temp::<Surfaces>(surfaces_id())) {
        let rect = rect.intersect(ui.clip_rect());
        list.lock().unwrap_or_else(|e| e.into_inner()).push((ui.layer_id(), rect, surface));
    }
}

/// `rect` is worked on directly: a finger there drags in every direction instead of scrolling.
pub(crate) fn canvas(ui: &egui::Ui, rect: Rect) {
    record(ui, rect, Surface::Canvas);
}

/// [`canvas`] while a tool paints on it: touch and hold presses there instead of opening a menu.
pub(crate) fn paint(ui: &egui::Ui, rect: Rect) {
    record(ui, rect, Surface::Paint);
}

/// `rect` scrolls sideways: a finger moving sideways there scrolls it instead of dragging.
pub(crate) fn strip(ui: &egui::Ui, rect: Rect) {
    record(ui, rect, Surface::Strip);
}

/// The surface drawn at `pos` in the last pass, unless something (a menu, a dialog) covers it.
pub(crate) fn surface_at(ctx: &Context, pos: Pos2) -> Option<Surface> {
    let list = ctx.data(|d| d.get_temp::<Surfaces>(surfaces_id()))?;
    let layer = ctx.layer_id_at(pos);
    let list = list.lock().unwrap_or_else(|e| e.into_inner());
    // the last one drawn there is on top (a handle inside a canvas)
    list.iter().rev().find(|(l, r, _)| layer.is_none_or(|top| top == *l) && r.contains(pos)).map(|(_, _, s)| *s)
}

/// What two or more fingers did since the last frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Pinch {
    /// The middle of the fingers.
    pub center: Pos2,
    /// How much further apart they are than before.
    pub zoom: f32,
    /// How far their middle moved.
    pub pan: Vec2,
}

fn pinch_id() -> egui::Id {
    egui::Id::unique("touch-pinch")
}

/// This frame's pinch, until [`take_pinch`].
pub(crate) fn pinch(ctx: &Context) -> Option<Pinch> {
    ctx.data(|d| d.get_temp(pinch_id()))
}

/// The pinch was used: a second pass of this frame must not use it again.
pub(crate) fn take_pinch(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<Pinch>(pinch_id()));
}

type FingerId = (egui::TouchDeviceId, egui::TouchId);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle,
    /// One finger is down and it isn't clear yet what it does.
    Undecided {
        finger: FingerId,
        start: Pos2,
        since: f64,
        /// It landed on a glide and stopped it: lifting it is not a tap.
        stopped_glide: bool,
    },
    /// The primary button is down under the finger.
    Drag {
        finger: FingerId,
        at: Pos2,
    },
    Scroll {
        finger: FingerId,
        sideways: bool,
        last: Pos2,
    },
    /// Touch and hold did its right click; the rest of this touch does nothing, or drags when
    /// nothing opened.
    Held {
        finger: FingerId,
        start: Pos2,
    },
    /// Two or more fingers, until all of them are up.
    Pinch,
}

/// A scroll going on after the finger lifted.
#[derive(Clone, Copy, Debug)]
struct Glide {
    speed: Vec2,
    last: f64,
}

/// One frame's worth of pointer events. A press and its release never share a frame: widgets see
/// the button go down before it comes up.
#[derive(Debug, Default)]
struct Step {
    events: Vec<Event>,
    /// Later events go into a frame of their own.
    sealed: bool,
}

/// Turns the fingers of one screen into pointer and wheel events (see the module).
pub struct Gestures {
    /// How long a finger rests before it is a touch and hold.
    pub hold_secs: f64,
    /// Told when a touch and hold is recognised, for a short buzz.
    pub on_hold: Option<Box<dyn FnMut()>>,
    phase: Phase,
    fingers: Vec<(FingerId, Pos2)>,
    /// How many fingers pinched in the last frame, their middle and how far they were from it.
    pinched: Option<(usize, Pos2, f32)>,
    /// Where the scrolling finger was, for its speed as it lifts.
    trail: VecDeque<(f64, Pos2)>,
    glide: Option<Glide>,
    steps: VecDeque<Step>,
}

impl Default for Gestures {
    fn default() -> Self {
        Gestures {
            hold_secs: HOLD_SECS,
            on_hold: None,
            phase: Phase::Idle,
            fingers: Vec::new(),
            pinched: None,
            trail: VecDeque::new(),
            glide: None,
            steps: VecDeque::new(),
        }
    }
}

impl Gestures {
    /// Fingers that hold for `hold_secs` seconds to touch and hold, which `on_hold` is told of.
    pub fn new(hold_secs: f64, on_hold: impl FnMut() + 'static) -> Gestures {
        Gestures { hold_secs, on_hold: Some(Box::new(on_hold)), ..Default::default() }
    }

    /// Replace `raw`'s touches, and the pointer events the window toolkit made from them, with the
    /// gestures they are part of. `menu_open`: a menu or popup is up. `surface`: what is drawn at a
    /// point ([`surface_at`]).
    pub fn translate(&mut self, ctx: &Context, raw: &mut RawInput, menu_open: bool, surface: impl Fn(Pos2) -> Option<Surface>) {
        let now = raw.time.unwrap_or_else(|| ctx.input(|i| i.time));
        let modifiers = ctx.input(|i| i.modifiers);
        let touches: Vec<(FingerId, TouchPhase, Pos2)> = raw
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Touch { device_id, id, phase, pos, .. } => Some(((*device_id, *id), *phase, *pos)),
                _ => None,
            })
            .collect();
        // the toolkit's own emulation comes with the touches it is made from; a mouse beside the screen is left alone
        if !touches.is_empty() || !self.fingers.is_empty() {
            raw.events.retain(|e| {
                !matches!(e, Event::Touch { .. } | Event::PointerMoved(_) | Event::PointerGone | Event::MouseMoved(_) | Event::PointerButton { .. })
            });
        }
        for (finger, phase, pos) in touches {
            match phase {
                TouchPhase::Start => self.down(finger, pos, now, modifiers),
                TouchPhase::Move => self.moved(finger, pos, now, modifiers, menu_open, &surface),
                TouchPhase::End => {
                    // (a quick flick may lift far from where it landed with no move in between)
                    if matches!(self.phase, Phase::Undecided { .. } | Phase::Scroll { .. }) {
                        self.moved(finger, pos, now, modifiers, menu_open, &surface);
                    }
                    self.up(finger, pos, now, modifiers, false);
                }
                TouchPhase::Cancel => self.up(finger, pos, now, modifiers, true),
            }
        }
        if let Phase::Undecided { finger, start, since, stopped_glide } = self.phase {
            let left = self.hold_secs - (now - since);
            if left > 0.0 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            } else if surface(start) == Some(Surface::Paint) {
                self.press(finger, start, start, modifiers);
            } else if stopped_glide {
                // resting on a list that was gliding only holds it still
                self.phase = Phase::Held { finger, start };
            } else {
                if let Some(buzz) = self.on_hold.as_mut() {
                    buzz();
                }
                self.step(vec![Event::PointerMoved(start), button(start, PointerButton::Secondary, true, modifiers)]);
                self.step(vec![button(start, PointerButton::Secondary, false, modifiers)]);
                self.phase = Phase::Held { finger, start };
            }
        }
        self.pinch_on(ctx);
        self.glide_on(now);
        if let Some(step) = self.steps.pop_front() {
            raw.events.extend(step.events);
        }
        if !self.steps.is_empty() || self.glide.is_some() {
            ctx.request_repaint();
        }
    }

    /// A frame's worth of events of their own.
    fn step(&mut self, events: Vec<Event>) {
        self.steps.push_back(Step { events, sealed: true });
    }

    /// An event that may share its frame with others like it.
    fn say(&mut self, event: Event) {
        match self.steps.back_mut() {
            Some(step) if !step.sealed => step.events.push(event),
            _ => self.steps.push_back(Step { events: vec![event], sealed: false }),
        }
    }

    /// The end of a scroll, in a frame after its last movement: egui forgets how far a frame scrolled when the
    /// scroll ends in it.
    fn end_scroll(&mut self, source: MouseWheelSource) {
        if let Some(step) = self.steps.back_mut() {
            step.sealed = true;
        }
        self.say(wheel(TouchPhase::End, Vec2::ZERO, source));
    }

    /// Tell what the pinching fingers did since the last frame.
    fn pinch_on(&mut self, ctx: &Context) {
        let count = self.fingers.len();
        let now = self.center().filter(|_| self.phase == Phase::Pinch && count > 1).map(|center| {
            let apart = self.fingers.iter().map(|(_, p)| p.distance(center)).sum::<f32>() / count as f32;
            (count, center, apart)
        });
        let pinch = match (self.pinched, now) {
            // (a finger more or less moves the middle, not the photo)
            (Some((was, from, before)), Some((_, center, apart))) if was == count => {
                Some(Pinch { center, zoom: if before > 1.0 && apart > 1.0 { apart / before } else { 1.0 }, pan: center - from })
            }
            _ => None,
        };
        self.pinched = now;
        match pinch {
            Some(pinch) => {
                ctx.data_mut(|d| d.insert_temp(pinch_id(), pinch));
            }
            None => take_pinch(ctx),
        }
    }

    fn press(&mut self, finger: FingerId, start: Pos2, at: Pos2, modifiers: Modifiers) {
        self.step(vec![Event::PointerMoved(start), button(start, PointerButton::Primary, true, modifiers)]);
        if at != start {
            self.say(Event::PointerMoved(at));
        }
        self.phase = Phase::Drag { finger, at };
    }

    fn down(&mut self, finger: FingerId, pos: Pos2, now: f64, modifiers: Modifiers) {
        self.fingers.retain(|(f, _)| *f != finger);
        self.fingers.push((finger, pos));
        if self.fingers.len() == 1 {
            let stopped_glide = self.glide.take().is_some();
            self.phase = Phase::Undecided { finger, start: pos, since: now, stopped_glide };
            self.say(Event::PointerMoved(pos));
            return;
        }
        match self.phase {
            Phase::Undecided { .. } => self.phase = Phase::Pinch,
            Phase::Drag { at, .. } => {
                self.step(vec![button(at, PointerButton::Primary, false, modifiers)]);
                self.phase = Phase::Pinch;
            }
            // (a second finger doesn't end a scroll, nor does it act after a touch and hold)
            Phase::Idle | Phase::Scroll { .. } | Phase::Held { .. } | Phase::Pinch => {}
        }
        if self.phase == Phase::Pinch {
            self.say(Event::PointerMoved(self.center().unwrap_or(pos)));
        }
    }

    fn moved(&mut self, finger: FingerId, pos: Pos2, now: f64, modifiers: Modifiers, menu_open: bool, surface: &impl Fn(Pos2) -> Option<Surface>) {
        let Some(known) = self.fingers.iter_mut().find(|(f, _)| *f == finger) else { return };
        known.1 = pos;
        match self.phase {
            Phase::Undecided { finger: f, start, since, .. } if f == finger => {
                let way = pos - start;
                if way.length() <= SLOP {
                    return;
                }
                let sideways = way.x.abs() > way.y.abs();
                let scrolls = match surface(start) {
                    Some(Surface::Canvas | Surface::Paint) => false,
                    Some(Surface::Strip) => sideways,
                    None => !sideways,
                };
                if scrolls {
                    // the content follows from here, not with a jump over what it took to decide
                    let last = start + way.normalized() * SLOP;
                    self.trail.clear();
                    self.trail.push_back((since, last));
                    self.phase = Phase::Scroll { finger, sideways, last };
                    self.say(wheel(TouchPhase::Start, Vec2::ZERO, MouseWheelSource::Trackpad));
                    self.scroll_to(pos, now);
                } else {
                    self.press(finger, start, pos, modifiers);
                }
            }
            Phase::Drag { finger: f, .. } if f == finger => {
                self.phase = Phase::Drag { finger, at: pos };
                self.say(Event::PointerMoved(pos));
            }
            Phase::Scroll { finger: f, .. } if f == finger => self.scroll_to(pos, now),
            Phase::Held { finger: f, start } if f == finger => {
                // nothing opened under the finger: it holds the thing, and now moves it
                if !menu_open && self.steps.is_empty() && (pos - start).length() > SLOP {
                    self.press(finger, start, pos, modifiers);
                }
            }
            Phase::Pinch => {
                if let Some(center) = self.center() {
                    self.say(Event::PointerMoved(center));
                }
            }
            _ => {}
        }
    }

    fn scroll_to(&mut self, pos: Pos2, now: f64) {
        let Phase::Scroll { finger, sideways, last } = self.phase else { return };
        let way = pos - last;
        let delta = if sideways { vec2(way.x, 0.0) } else { vec2(0.0, way.y) };
        self.phase = Phase::Scroll { finger, sideways, last: pos };
        self.trail.push_back((now, pos));
        while self.trail.front().is_some_and(|(t, _)| now - t > SPEED_WINDOW) {
            self.trail.pop_front();
        }
        if delta != Vec2::ZERO {
            self.say(wheel(TouchPhase::Move, delta, MouseWheelSource::Trackpad));
        }
    }

    fn up(&mut self, finger: FingerId, pos: Pos2, now: f64, modifiers: Modifiers, cancelled: bool) {
        self.fingers.retain(|(f, _)| *f != finger);
        match self.phase {
            Phase::Undecided { finger: f, start, stopped_glide, .. } if f == finger => {
                if !cancelled && !stopped_glide {
                    self.step(vec![Event::PointerMoved(start), button(start, PointerButton::Primary, true, modifiers)]);
                    self.step(vec![button(start, PointerButton::Primary, false, modifiers)]);
                }
                self.lifted();
            }
            Phase::Drag { finger: f, at } if f == finger => {
                let at = if cancelled { at } else { pos };
                self.step(vec![Event::PointerMoved(at), button(at, PointerButton::Primary, false, modifiers)]);
                self.lifted();
            }
            Phase::Scroll { finger: f, sideways, .. } if f == finger => {
                let speed = if cancelled { Vec2::ZERO } else { self.speed(now, sideways) };
                self.end_scroll(MouseWheelSource::Trackpad);
                self.trail.clear();
                if speed.length() >= GLIDE_START {
                    self.say(wheel(TouchPhase::Start, Vec2::ZERO, MouseWheelSource::Momentum));
                    self.glide = Some(Glide { speed, last: now });
                    // the pointer stays over what glides until it stops
                    self.phase = Phase::Idle;
                } else {
                    self.lifted();
                }
            }
            Phase::Held { finger: f, .. } if f == finger => self.lifted(),
            Phase::Pinch if self.fingers.is_empty() => self.lifted(),
            _ => {}
        }
        if self.fingers.is_empty() && self.glide.is_none() {
            self.phase = Phase::Idle;
        }
    }

    /// The finger is gone, and with it every hover effect.
    fn lifted(&mut self) {
        self.step(vec![Event::PointerGone]);
        self.phase = if self.fingers.is_empty() { Phase::Idle } else { Phase::Pinch };
    }

    fn center(&self) -> Option<Pos2> {
        let n = self.fingers.len();
        (n > 0).then(|| (self.fingers.iter().fold(Vec2::ZERO, |sum, (_, p)| sum + p.to_vec2()) / n as f32).to_pos2())
    }

    /// How fast the scrolling finger moved just before `now`.
    fn speed(&self, now: f64, sideways: bool) -> Vec2 {
        let (Some((t0, first)), Some((t1, last))) = (self.trail.front(), self.trail.back()) else { return Vec2::ZERO };
        // a finger that rested before it lifted leaves the list where it is
        if t1 - t0 < 0.005 || now - t1 > SPEED_WINDOW {
            return Vec2::ZERO;
        }
        let speed = (*last - *first) / (t1 - t0) as f32;
        let speed = if sideways { vec2(speed.x, 0.0) } else { vec2(0.0, speed.y) };
        speed.clamp(Vec2::splat(-GLIDE_MAX), Vec2::splat(GLIDE_MAX))
    }

    fn glide_on(&mut self, now: f64) {
        let Some(glide) = self.glide.as_mut() else { return };
        // a frame that came late moves no further than a slow one
        let dt = ((now - glide.last) as f32).clamp(0.0, 0.05);
        glide.last = now;
        let before = glide.speed;
        glide.speed *= (-dt / GLIDE_TAU).exp();
        let delta = (before - glide.speed) * GLIDE_TAU;
        let ends = glide.speed.length() < GLIDE_END;
        if delta != Vec2::ZERO {
            self.say(wheel(TouchPhase::Move, delta, MouseWheelSource::Momentum));
        }
        if ends {
            self.glide = None;
            self.end_scroll(MouseWheelSource::Momentum);
            self.lifted();
        }
    }
}

fn button(pos: Pos2, button: PointerButton, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button, pressed, modifiers }
}

/// (Without the keyboard's modifiers: a wheel with one zooms or edits, a finger only ever scrolls.)
fn wheel(phase: TouchPhase, delta: Vec2, source: MouseWheelSource) -> Event {
    Event::MouseWheel { unit: MouseWheelUnit::Point, delta, phase, source, modifiers: Modifiers::NONE }
}

/// A phone's Back (its button, or the swipe from the edge of the screen): closes what is open, as Escape
/// does, and otherwise goes from any view to the photo grid. `false` when there is nothing left to go
/// back to: the host then leaves the app.
pub fn back(app: &mut LightcraftApp, ctx: &Context, raw: &mut RawInput) -> bool {
    use crate::state::{LightsOut, ViewMode};
    let browsing = crate::file_browser::is_open(app);
    // the blocking library window has no way back: only its own buttons, or leaving
    if !browsing && app.library_problem.as_ref().is_some_and(|p| !p.dismissed && p.chooser.is_none()) {
        return false;
    }
    let ui = &app.ui;
    let closes = browsing
        || crate::shortcuts::popup_open(app, ctx)
        || app.dock_flyout.is_some()
        || app.library_problem.as_ref().is_some_and(|p| !p.dismissed)
        || ui.dialog.is_some()
        || ui.fullscreen
        || ui.lights_out != LightsOut::On
        || ui.keyword_painter.is_some()
        || app.select_several
        || !ui.tool.is_empty()
        || (ui.view == ViewMode::People && ui.person_page.is_some())
        || matches!(ui.view, ViewMode::Detail | ViewMode::Compare | ViewMode::Survey | ViewMode::Reference);
    if closes {
        let escape = |pressed| Event::Key { key: egui::Key::Escape, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        raw.events.extend([escape(true), escape(false)]);
        return true;
    }
    if ui.view.is_grid() {
        return false;
    }
    app.ui.view = app.ui.grid();
    ctx.request_repaint();
    true
}

#[cfg(test)]
mod tests;
