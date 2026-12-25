use super::*;
use crate::Services;
use crate::headless::Headless;
use crate::state::ViewMode;
use std::cell::Cell;
use std::rc::Rc;

const DEVICE: egui::TouchDeviceId = egui::TouchDeviceId(1);

fn touch(finger: u64, phase: TouchPhase, pos: Pos2) -> Event {
    Event::Touch { device_id: DEVICE, id: egui::TouchId(finger), phase, pos, force: None }
}

/// One screen and its [`Gestures`], a frame of 1/60 s at a time.
struct Screen {
    ctx: Context,
    gestures: Gestures,
    now: f64,
    surface: Option<Surface>,
    menu_open: bool,
}

impl Screen {
    fn new(surface: Option<Surface>) -> Screen {
        Screen { ctx: Context::default(), gestures: Gestures::default(), now: 1.0, surface, menu_open: false }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Event> {
        self.now += 1.0 / 60.0;
        let mut raw = RawInput { time: Some(self.now), events, ..Default::default() };
        let surface = self.surface;
        self.gestures.translate(&self.ctx, &mut raw, self.menu_open, |_| surface);
        raw.events.retain(|e| !matches!(e, Event::Touch { .. }));
        raw.events
    }

    /// Frames without a finger moving, for `secs`.
    fn rest(&mut self, secs: f64) -> Vec<Event> {
        let until = self.now + secs;
        let mut seen = Vec::new();
        while self.now < until {
            seen.extend(self.frame(vec![]));
        }
        seen
    }

    /// One finger put down at `from`, moved to `to` over 10 frames and lifted.
    fn swipe(&mut self, from: Pos2, to: Pos2) -> Vec<Event> {
        let mut seen = self.frame(vec![touch(0, TouchPhase::Start, from)]);
        for i in 1..=10 {
            seen.extend(self.frame(vec![touch(0, TouchPhase::Move, from.lerp(to, i as f32 / 10.0))]));
        }
        seen.extend(self.frame(vec![touch(0, TouchPhase::End, to)]));
        seen
    }
}

/// The presses (`true`) and releases among `events`.
fn buttons(events: &[Event]) -> Vec<(PointerButton, bool)> {
    events.iter().filter_map(|e| if let Event::PointerButton { button, pressed, .. } = e { Some((*button, *pressed)) } else { None }).collect()
}

fn scrolled(events: &[Event]) -> Vec2 {
    events.iter().fold(Vec2::ZERO, |all, e| if let Event::MouseWheel { delta, .. } = e { all + *delta } else { all })
}

const AT: Pos2 = egui::pos2(200.0, 300.0);
use PointerButton::{Primary, Secondary};

/// The toolkit presses the button as the finger lands; here it waits for what the finger does, and
/// the press and the release come in frames of their own.
#[test]
fn a_tap_is_a_click_when_the_finger_lifts() {
    let mut s = Screen::new(None);
    let emulated = Event::PointerButton { pos: AT, button: Primary, pressed: true, modifiers: Modifiers::NONE };
    let landed = s.frame(vec![touch(0, TouchPhase::Start, AT), emulated]);
    assert_eq!(buttons(&landed), [], "nothing is pressed yet");
    let lifted = s.frame(vec![touch(0, TouchPhase::End, AT)]);
    assert_eq!(buttons(&lifted), [(Primary, true)]);
    let after = s.rest(0.2);
    assert_eq!(buttons(&after), [(Primary, false)]);
    assert!(after.contains(&Event::PointerGone), "nothing stays hovered: {after:?}");
}

#[test]
fn touch_and_hold_is_a_right_click_and_lifting_adds_no_click() {
    let mut s = Screen::new(None);
    let buzzed = Rc::new(Cell::new(0));
    s.gestures.on_hold = Some(Box::new({
        let buzzed = buzzed.clone();
        move || buzzed.set(buzzed.get() + 1)
    }));
    s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    // a finger is never quite still
    s.frame(vec![touch(0, TouchPhase::Move, AT + vec2(2.0, -3.0))]);
    let mut seen = s.rest(HOLD_SECS * 0.5);
    assert_eq!(buttons(&seen), [], "too early");
    seen = s.rest(HOLD_SECS);
    assert_eq!(buttons(&seen), [(Secondary, true), (Secondary, false)]);
    assert_eq!(buzzed.get(), 1);
    let mut lifted = s.frame(vec![touch(0, TouchPhase::End, AT)]);
    lifted.extend(s.rest(0.2));
    assert_eq!(buttons(&lifted), []);
}

/// A finger that wants to scroll the Edit panel lands on a slider: the slider must not move.
#[test]
fn a_finger_moving_up_scrolls_and_presses_nothing() {
    let mut s = Screen::new(None);
    let seen = s.swipe(AT, AT - vec2(10.0, 200.0));
    assert_eq!(buttons(&seen), []);
    let moved = scrolled(&seen);
    assert!(moved.y < -150.0 && moved.x == 0.0, "{moved}");
}

#[test]
fn a_finger_moving_sideways_drags_from_where_it_landed() {
    let mut s = Screen::new(None);
    let mut seen = s.swipe(AT, AT + vec2(100.0, 10.0));
    seen.extend(s.rest(0.2));
    assert_eq!(buttons(&seen), [(Primary, true), (Primary, false)]);
    assert_eq!(scrolled(&seen), Vec2::ZERO);
    let pressed = seen.iter().find_map(|e| if let Event::PointerButton { pos, pressed: true, .. } = e { Some(*pos) } else { None });
    assert_eq!(pressed, Some(AT), "the slider under the first touch, not the one the finger has reached");
}

#[test]
fn the_photo_is_dragged_in_every_direction_and_the_filmstrip_scrolls_sideways() {
    let mut photo = Screen::new(Some(Surface::Canvas));
    let seen = photo.swipe(AT, AT + vec2(5.0, 120.0));
    assert_eq!((buttons(&seen).first(), scrolled(&seen)), (Some(&(Primary, true)), Vec2::ZERO));
    let mut film = Screen::new(Some(Surface::Strip));
    let seen = film.swipe(AT, AT + vec2(-120.0, 5.0));
    assert_eq!(buttons(&seen), []);
    assert!(scrolled(&seen).x < -90.0);
}

/// A brush paints where the finger rests; a menu there would end every stroke that starts slowly.
#[test]
fn holding_a_tool_on_the_photo_presses_it() {
    let mut s = Screen::new(Some(Surface::Paint));
    s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    assert_eq!(buttons(&s.rest(HOLD_SECS * 1.5)), [(Primary, true)]);
    s.frame(vec![touch(0, TouchPhase::End, AT)]);
    assert_eq!(buttons(&s.rest(0.2)), []);
}

#[test]
fn two_fingers_pinch_without_pressing_anything() {
    let mut s = Screen::new(Some(Surface::Canvas));
    let other = AT + vec2(80.0, 0.0);
    let mut seen = s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    seen.extend(s.frame(vec![touch(1, TouchPhase::Start, other)]));
    for i in 1..=10 {
        let apart = vec2(i as f32 * 6.0, 0.0);
        seen.extend(s.frame(vec![touch(0, TouchPhase::Move, AT - apart), touch(1, TouchPhase::Move, other + apart)]));
    }
    // the fingers never lift in the same instant: the one left behind does nothing either
    seen.extend(s.frame(vec![touch(0, TouchPhase::End, AT)]));
    seen.extend(s.frame(vec![touch(1, TouchPhase::Move, other + vec2(0.0, 90.0))]));
    seen.extend(s.frame(vec![touch(1, TouchPhase::End, other)]));
    seen.extend(s.rest(HOLD_SECS * 2.0));
    assert_eq!((buttons(&seen), scrolled(&seen)), (vec![], Vec2::ZERO));
}

/// A second finger that lands during a stroke ends the stroke: no button stays down.
#[test]
fn a_second_finger_ends_a_drag() {
    let mut s = Screen::new(Some(Surface::Canvas));
    let mut seen = s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    seen.extend(s.frame(vec![touch(0, TouchPhase::Move, AT + vec2(40.0, 0.0))]));
    seen.extend(s.frame(vec![touch(1, TouchPhase::Start, AT + vec2(90.0, 0.0))]));
    seen.extend(s.rest(0.2));
    assert_eq!(buttons(&seen), [(Primary, true), (Primary, false)]);
}

#[test]
fn a_flick_glides_to_a_stop_and_a_finger_stops_it_without_a_click() {
    let mut s = Screen::new(None);
    s.swipe(AT, AT - vec2(0.0, 200.0));
    let glide = scrolled(&s.rest(4.0)).y;
    assert!(glide < -100.0, "{glide}");
    assert_eq!(scrolled(&s.rest(1.0)), Vec2::ZERO, "it has stopped");

    s.swipe(AT, AT - vec2(0.0, 200.0));
    s.rest(0.1);
    let mut seen = s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    seen.extend(s.frame(vec![touch(0, TouchPhase::End, AT)]));
    seen.extend(s.rest(0.3));
    assert_eq!((buttons(&seen), scrolled(&seen)), (vec![], Vec2::ZERO));
}

/// On a busy phone a whole flick fits between two frames.
#[test]
fn a_flick_too_quick_to_be_seen_moving_scrolls_and_clicks_nothing() {
    let mut s = Screen::new(None);
    s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    let to = AT - vec2(0.0, 200.0);
    let mut seen = s.frame(vec![touch(0, TouchPhase::End, to)]);
    let at_once = scrolled(&seen).y;
    seen = s.rest(4.0);
    assert_eq!(buttons(&seen), []);
    assert!(at_once < -150.0 && scrolled(&seen).y < -100.0, "{at_once}, then {}", scrolled(&seen));

    seen = s.frame(vec![touch(0, TouchPhase::Start, AT), touch(0, TouchPhase::End, to)]);
    seen.extend(s.rest(0.3));
    assert_eq!(buttons(&seen), []);
    assert!(scrolled(&seen).y < -150.0, "{}", scrolled(&seen));
}

/// Android takes a touch over for its own gesture (Back from the edge, the notification shade).
#[test]
fn a_touch_the_system_takes_over_leaves_nothing_pressed() {
    let mut s = Screen::new(None);
    let mut seen = s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    seen.extend(s.frame(vec![touch(0, TouchPhase::Cancel, AT)]));
    seen.extend(s.rest(0.2));
    assert_eq!(buttons(&seen), [], "no tap");
    seen = s.frame(vec![touch(0, TouchPhase::Start, AT)]);
    seen.extend(s.frame(vec![touch(0, TouchPhase::Move, AT + vec2(60.0, 0.0))]));
    seen.extend(s.frame(vec![touch(0, TouchPhase::Cancel, AT + vec2(60.0, 0.0))]));
    seen.extend(s.rest(0.2));
    assert_eq!(buttons(&seen), [(Primary, true), (Primary, false)], "a drag is let go");
}

/// The demo library on a phone's screen.
fn phone(size: [f32; 2]) -> Headless {
    let mut app = LightcraftApp::new(lightcraft_engine::Session::with_demo(), Services { png: None, ..Default::default() });
    app.touch = Some(Gestures::default());
    app.ui.settings.gpu = false;
    app.ui.left_panel = false;
    let mut h = Headless::new(app, size, 1.0);
    for _ in 0..8 {
        h.step();
    }
    h
}

const UNFOLDED: [f32; 2] = [932.0, 704.0];
const FOLDED: [f32; 2] = [416.0, 657.0];

fn finger(h: &mut Headless, phase: TouchPhase, pos: Pos2) {
    h.events.push(touch(0, phase, pos));
    h.step();
}

fn tap(h: &mut Headless, pos: Pos2) {
    finger(h, TouchPhase::Start, pos);
    finger(h, TouchPhase::End, pos);
    for _ in 0..6 {
        h.step();
    }
}

fn widget(h: &Headless, id: &str) -> Option<Rect> {
    h.app.widgets.iter().find(|(w, _)| w == id).map(|(_, r)| *r)
}

fn shows(h: &Headless, id: &str) -> Rect {
    widget(h, id).unwrap_or_else(|| panic!("no {id}"))
}

fn grid(h: &mut Headless) -> Rect {
    h.app.ui.view = ViewMode::PhotoGrid;
    h.app.ui.right = crate::state::RightPanel::None;
    for _ in 0..8 {
        h.step();
    }
    let first = h.app.session.visible_cloned()[0].0;
    shows(h, &format!("thumb:{first}"))
}

#[test]
fn holding_a_photo_in_the_grid_opens_its_menu_and_back_closes_it() {
    let mut h = phone(UNFOLDED);
    let photo = grid(&mut h).center();
    finger(&mut h, TouchPhase::Start, photo);
    for _ in 0..40 {
        h.step();
    }
    finger(&mut h, TouchPhase::End, photo);
    for _ in 0..4 {
        h.step();
    }
    let ctx = h.view.ctx.clone();
    assert!(crate::shortcuts::popup_open(&h.app, &ctx), "the photo's context menu");
    let mut raw = RawInput::default();
    assert!(back(&mut h.app, &ctx, &mut raw), "Back is the menu's");
    h.events.extend(raw.events);
    for _ in 0..4 {
        h.step();
    }
    assert!(!crate::shortcuts::popup_open(&h.app, &ctx));
    assert_eq!(h.app.ui.view, ViewMode::PhotoGrid);
    assert!(!back(&mut h.app, &ctx, &mut RawInput::default()), "nothing left to close: the app is left");
}

#[test]
fn two_quick_taps_open_a_photo() {
    let mut h = phone(UNFOLDED);
    let photo = grid(&mut h).center();
    for phase in [TouchPhase::Start, TouchPhase::End, TouchPhase::Start, TouchPhase::End] {
        finger(&mut h, phase, photo);
    }
    for _ in 0..8 {
        h.step();
    }
    assert_eq!(h.app.ui.view, ViewMode::Detail);
}

/// Select Several stands in for a held Command key, which a phone doesn't have.
#[test]
fn select_several_adds_photos_with_one_tap_each() {
    let mut h = phone(UNFOLDED);
    grid(&mut h);
    h.app.run("view.selectSeveral", serde_json::json!({"on": true})).unwrap();
    h.app.run("library.select", serde_json::json!({"ids": []})).unwrap();
    let ids: Vec<u64> = h.app.session.visible_cloned().iter().take(2).map(|id| id.0).collect();
    for id in &ids {
        let at = shows(&h, &format!("thumb:{id}")).center();
        tap(&mut h, at);
    }
    let selected: Vec<u64> = h.app.session.selection.ids.iter().map(|id| id.0).collect();
    assert_eq!(selected.len(), 2, "{selected:?}");
}

#[test]
fn a_pinch_resizes_the_grids_thumbnails_and_selects_nothing() {
    let mut h = phone(UNFOLDED);
    let at = grid(&mut h).center();
    let (size, selected) = (h.app.ui.thumb_size, h.app.session.selection.clone());
    h.events.extend([touch(0, TouchPhase::Start, at), touch(1, TouchPhase::Start, at + vec2(60.0, 0.0))]);
    h.step();
    for i in 1..=6 {
        h.events.push(touch(1, TouchPhase::Move, at + vec2(60.0 + i as f32 * 10.0, 0.0)));
        h.step();
    }
    h.events.extend([touch(0, TouchPhase::End, at), touch(1, TouchPhase::End, at + vec2(120.0, 0.0))]);
    for _ in 0..4 {
        h.step();
    }
    assert!(h.app.ui.thumb_size > size, "{} from {size}", h.app.ui.thumb_size);
    assert_eq!(h.app.session.selection, selected);
}

/// Folded, the photo and a panel don't fit side by side: they share the height, and both stay usable.
#[test]
fn a_folded_phone_shows_the_photo_above_the_tools() {
    let mut h = phone(FOLDED);
    h.app.ui.view = ViewMode::Detail;
    h.app.ui.right = crate::state::RightPanel::Edit;
    for _ in 0..8 {
        h.step();
    }
    let window = Rect::from_min_size(Pos2::ZERO, FOLDED.into());
    let (photo, tools) = (h.app.canvas_rect.unwrap(), shows(&h, "panel:right_panel"));
    assert!(photo.bottom() <= tools.top(), "photo {photo}, tools {tools}");
    assert!(window.contains_rect(photo) && window.contains_rect(tools), "photo {photo}, tools {tools}");
    assert!(tools.width() >= crate::state::RIGHT_WIDTH.min && photo.width() >= crate::state::RIGHT_WIDTH.min);
    assert!(photo.height() > 120.0 && tools.height() > 200.0, "photo {photo}, tools {tools}");

    // closing the panel gives the photo the height, and unfolding puts them side by side
    h.app.ui.right = crate::state::RightPanel::None;
    for _ in 0..8 {
        h.step();
    }
    assert!(h.app.canvas_rect.unwrap().height() > photo.height());
    h.app.ui.right = crate::state::RightPanel::Edit;
    for _ in 0..8 {
        h.step();
    }
    let saved = h.app.ui.docking.clone();
    h.size = UNFOLDED.into();
    for _ in 0..8 {
        h.step();
    }
    assert!(h.app.canvas_rect.unwrap().right() <= shows(&h, "panel:right_panel").left());
    assert_eq!(h.app.ui.docking, saved, "folding changes nothing in the saved layout");
}

/// Screens in points, the long side first: phones up to 21:9, both screens of foldables, and tablets from 18:9 to 4:3.
const SCREENS: [[f32; 2]; 14] = [
    [780.0, 360.0],
    [832.0, 384.0],
    [891.0, 411.0],
    [960.0, 411.0],
    [657.0, 416.0],
    [932.0, 704.0],
    [834.0, 752.0],
    [960.0, 540.0],
    [1280.0, 720.0],
    [1080.0, 540.0],
    [1440.0, 720.0],
    [1280.0, 800.0],
    [1200.0, 800.0],
    [1024.0, 768.0],
];

/// On a small phone held upright the photos used to vanish when no panel was open: the dock was given an empty group for
/// the panels under the photo, and draws nothing for a layout that isn't valid.
/// On every screen, either way up, the photos and the open panels are there, apart, and big enough to use.
#[test]
fn every_screen_shows_the_photo_and_the_open_panels() {
    use crate::state::RightPanel;
    let mut h = phone(SCREENS[0]);
    for size in SCREENS.into_iter().flat_map(|[long, short]| [[long, short], [short, long]]) {
        h.size = size.into();
        let window = Rect::from_min_size(Pos2::ZERO, h.size);
        for (view, library, right) in
            [(ViewMode::PhotoGrid, false, RightPanel::None), (ViewMode::Detail, false, RightPanel::Edit), (ViewMode::Detail, true, RightPanel::Edit)]
        {
            (h.app.ui.view, h.app.ui.left_panel, h.app.ui.right) = (view, library, right);
            h.app.canvas_rect = None;
            for _ in 0..8 {
                h.step();
            }
            let what = format!("{size:?}, library {library}, {right:?}");
            let photo = h.app.canvas_rect.unwrap_or_else(|| panic!("{what}: no photos"));
            assert!(window.contains_rect(photo), "{what}: photo {photo}");
            // (a quarter of the width and of the height at the least)
            assert!(photo.width() * 4.0 > size[0] && photo.height() * 4.0 > size[1], "{what}: photo {photo}");
            if right == RightPanel::Edit {
                let tools = shows(&h, "panel:right_panel");
                assert!(window.contains_rect(tools) && !tools.shrink(1.0).intersects(photo), "{what}: photo {photo}, tools {tools}");
                assert!(tools.width() >= crate::state::RIGHT_WIDTH.min && tools.height() > 200.0, "{what}: tools {tools}");
            }
        }
    }
}

/// A tablet held upright has the tools under the photo. The on-screen keyboard makes what is left of the screen wider
/// than high, which must not move them beside it while one types.
#[test]
fn the_keyboard_does_not_rearrange_the_panels() {
    let size = [800.0, 1280.0];
    let mut h = phone(size);
    h.app.ui.view = ViewMode::Detail;
    h.app.ui.right = crate::state::RightPanel::Edit;
    let window = Rect::from_min_size(Pos2::ZERO, size.into());
    for keyboard in [0.0, 560.0, 0.0] {
        let bars = egui::epaint::MarginF32 { left: 0.0, right: 0.0, top: 40.0, bottom: keyboard };
        let raw = RawInput { screen_rect: Some(window), safe_area_insets: Some(egui::SafeAreaInsets(bars)), ..Default::default() };
        h.view.run(raw, |_| {});
        for _ in 0..8 {
            h.step();
        }
        let (photo, tools) = (h.app.canvas_rect.unwrap(), shows(&h, "panel:right_panel"));
        assert!(photo.bottom() <= tools.top(), "keyboard {keyboard}: photo {photo}, tools {tools}");
        assert!((window - bars).contains_rect(tools), "keyboard {keyboard}: tools {tools}");
    }
}

/// On a phone held sideways the histogram leaves no room for a slider under it: a swipe takes it along.
#[test]
fn a_swipe_reaches_the_sliders_on_a_phone_held_sideways() {
    let mut h = phone([780.0, 330.0]);
    h.app.ui.view = ViewMode::Detail;
    h.app.ui.right = crate::state::RightPanel::Edit;
    for _ in 0..8 {
        h.step();
    }
    let tools = shows(&h, "panel:right_panel");
    let from = egui::pos2(tools.center().x, tools.bottom() - 30.0);
    let whole = |h: &Headless, id: &str| widget(h, id).is_some_and(|rect| tools.contains_rect(rect));
    for _ in 0..8 {
        if whole(&h, "slider:light.exposure") {
            break;
        }
        let to = from - vec2(0.0, 100.0);
        h.events.push(touch(0, TouchPhase::Start, from));
        h.step();
        for i in 1..=8 {
            h.events.push(touch(0, TouchPhase::Move, from.lerp(to, i as f32 / 8.0)));
            h.step();
        }
        // (the finger rests before it lifts, so the panel does not run on)
        for _ in 0..12 {
            h.step();
        }
        h.events.push(touch(0, TouchPhase::End, to));
        for _ in 0..4 {
            h.step();
        }
    }
    assert!(whole(&h, "slider:light.exposure"), "the first slider can be seen and moved");
}

/// A phone's window reaches under the clock, the navigation bar and the on-screen keyboard; nothing to tap may.
#[test]
fn the_interface_keeps_clear_of_the_systems_bars() {
    for size in [FOLDED, UNFOLDED] {
        let mut h = phone(size);
        let window = Rect::from_min_size(Pos2::ZERO, size.into());
        let bars = egui::epaint::MarginF32 { left: 0.0, right: 12.0, top: 40.0, bottom: 60.0 };
        let raw = RawInput { screen_rect: Some(window), safe_area_insets: Some(egui::SafeAreaInsets(bars)), ..Default::default() };
        h.view.run(raw, |_| {});
        h.app.ui.view = ViewMode::Detail;
        h.app.ui.right = crate::state::RightPanel::Edit;
        for _ in 0..8 {
            h.step();
        }
        let room = window - bars;
        let photo = h.app.canvas_rect.unwrap();
        let bar = ["icon:sidebar", "icon:share", "field:search", "panel:right_panel"].map(|id| shows(&h, id));
        for r in bar.into_iter().chain([photo]) {
            assert!(room.contains_rect(r), "{size:?}: {r} is not in {room}");
        }
    }
}

/// The bar's buttons and the search field used to lie on top of each other on a narrow screen.
#[test]
fn a_folded_phones_top_bar_overlaps_nothing() {
    for size in [FOLDED, [704.0, 932.0], UNFOLDED] {
        let h = phone(size);
        let bar: Vec<(String, Rect)> = h
            .app
            .widgets
            .iter()
            .filter(|(id, r)| r.bottom() < 42.0 && (id.starts_with("icon:") || id.starts_with("menu:") || id == "field:search"))
            .cloned()
            .collect();
        for needed in ["icon:sidebar", "icon:back", "field:search", "icon:filter", "icon:import", "icon:share"] {
            assert!(bar.iter().any(|(id, _)| id == needed), "{size:?}: no {needed} in {bar:?}");
        }
        for (i, (a, ra)) in bar.iter().enumerate() {
            assert!(ra.left() >= 0.0 && ra.right() <= size[0], "{size:?}: {a} {ra}");
            for (b, rb) in &bar[i + 1..] {
                assert!(!ra.shrink(1.0).intersects(rb.shrink(1.0)), "{size:?}: {a} {ra} and {b} {rb}");
            }
        }
    }
}

fn detail(size: [f32; 2]) -> Headless {
    let mut h = phone(size);
    h.app.ui.view = ViewMode::Detail;
    h.app.ui.right = crate::state::RightPanel::Edit;
    for _ in 0..8 {
        h.step();
    }
    h
}

const SLIDER: &str = "slider:light.contrast";

/// The Edit panel is sliders in a scrolling list, and egui's lists take every drag on a touch screen for themselves.
#[test]
fn a_finger_moving_sideways_on_a_slider_changes_its_value() {
    let mut h = detail(UNFOLDED);
    let contrast = |h: &Headless| h.app.session.active().and_then(|id| h.app.session.develop_of(id)).map(|d| d.light.contrast);
    let (track, before) = (shows(&h, SLIDER), contrast(&h));
    let from = track.center();
    finger(&mut h, TouchPhase::Start, from);
    for i in 1..=6 {
        finger(&mut h, TouchPhase::Move, from + vec2(8.0, 0.3) * i as f32);
    }
    finger(&mut h, TouchPhase::End, from + vec2(48.0, 2.0));
    for _ in 0..6 {
        h.step();
    }
    assert!(contrast(&h) > before, "{:?} from {before:?}", contrast(&h));
    assert_eq!(shows(&h, SLIDER), track, "the list stays");
}

/// egui forgets a frame's scrolling when the scroll ends in that frame.
#[test]
fn a_flick_between_two_frames_scrolls_the_edit_panel() {
    let mut h = detail(UNFOLDED);
    let from = shows(&h, SLIDER);
    let to = from.center() - vec2(0.0, 90.0);
    h.events.extend([touch(0, TouchPhase::Start, from.center()), touch(0, TouchPhase::Move, to), touch(0, TouchPhase::End, to)]);
    for _ in 0..6 {
        h.step();
    }
    let now = shows(&h, SLIDER);
    assert!(now.top() < from.top() - 60.0, "{now:?} from {from:?}");
}

#[test]
fn two_fingers_zoom_the_photo() {
    let mut h = detail(UNFOLDED);
    let at = h.app.canvas_rect.expect("the photo").center();
    assert_eq!(h.app.ui.zoom, crate::state::Zoom::Fit);
    h.events.extend([touch(0, TouchPhase::Start, at), touch(1, TouchPhase::Start, at + vec2(60.0, 0.0))]);
    h.step();
    for i in 1..=6 {
        h.events.push(touch(1, TouchPhase::Move, at + vec2(60.0 + i as f32 * 20.0, 0.0)));
        h.step();
    }
    assert!(matches!(h.app.ui.zoom, crate::state::Zoom::Percent(_)), "{:?}", h.app.ui.zoom);
}
