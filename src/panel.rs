//! The popup window's contents: input handling and pacing the frames. It only
//! changes its own state and returns an [`Effect`] for the application to carry
//! out.

use std::sync::Arc;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::data::Item;
use crate::draw::{recognise, Template};
use crate::model::*;
use crate::stage::{to_panel, Bubble, Stage};
use crate::stats::Frames;
use crate::theme::{system_dark, transparency_enabled, Theme};

pub const TIMER_HOLD: usize = 1;
pub const TIMER_CARET: usize = 3;
pub const TIMER_REFOCUS: usize = 4;
const HOLD_MS: u32 = 450;
pub const WM_MOUSELEAVE: u32 = 0x02a3;
/// The caret stops blinking, staying visible, after this long without input, so
/// that an idle panel draws nothing.
const BLINK_SECONDS: u64 = 5;
/// Pixels one notch of a mouse wheel scrolls, and a full notch of a touchpad.
const NOTCH: f32 = CELL_H * 2.0;
const TOUCH_NOTCH: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    None,
    /// Close the panel, giving the keyboard back to the previous window.
    Close,
    Pick {
        item: Item,
        tone: u8,
        keep: bool,
    },
    /// Take the keyboard back after inserting with Shift.
    Refocus,
}

pub struct Panel {
    pub hwnd: HWND,
    /// The window that was in front, which receives what is picked.
    pub target: HWND,
    pub stage: Stage,
    /// Set while focus is deliberately handed to the target.
    pub keep_open: bool,
    templates: Option<Arc<Vec<Template>>>,
    scale: f32,
    /// Where the pointer was when the panel opened: until it moves, it does not
    /// take over the selection.
    pointer: POINT,
    pointer_moved: bool,
    stroking: bool,
    dragging_bar: bool,
    surrogate: Option<u16>,
    /// The cell being pressed, while holding it can still open its picker.
    holding: Option<usize>,
    /// The button that is down opened or closed the picker, so letting it go
    /// picks nothing but a tone it was slid onto.
    spent: bool,
    /// A frame is wanted; `animating` wants one after another.
    dirty: bool,
    animating: bool,
    /// The swap chain can take a frame without queueing it.
    pub ready: bool,
    last_frame: Instant,
    /// Seconds between two refreshes of the panel's monitor.
    refresh: f32,
    active: Instant,
    pub frames: Frames,
}

/// The animation time a frame stands for, `interval` seconds after the one
/// before it was started.
fn frame_step(animating: bool, interval: f32, refresh: f32) -> f32 {
    if !animating {
        // After a pause the time that passed is not animation time.
        return refresh;
    }
    // Each frame is on screen for a refresh at least, however soon it was
    // drawn after the last one: queued frames are drawn back to back.
    interval.clamp(refresh, (1.0 / 30.0f32).max(refresh))
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

impl Panel {
    pub fn new(
        hwnd: HWND,
        target: HWND,
        stage: Stage,
        (scale, refresh): (f32, f32),
        frames: Frames,
    ) -> Self {
        Self {
            hwnd,
            target,
            stage,
            keep_open: false,
            templates: None,
            scale,
            pointer: cursor(),
            pointer_moved: false,
            stroking: false,
            dragging_bar: false,
            surrogate: None,
            holding: None,
            spent: false,
            dirty: true,
            animating: true,
            ready: false,
            last_frame: Instant::now(),
            refresh,
            active: Instant::now(),
            frames,
        }
    }

    /// Draws the first frame of the opening, before the window is shown.
    pub fn first_frame(&mut self) -> windows::core::Result<()> {
        self.stage.show();
        self.stage.step(1.0 / 90.0);
        if let Some(refresh) = self.stage.gpu.waitable() {
            unsafe { WaitForSingleObject(refresh, 100) };
        }
        self.stage.draw()?;
        self.stage.gpu.commit()?;
        self.frames.shown();
        self.last_frame = Instant::now();
        self.blink();
        Ok(())
    }

    pub fn wants_frame(&self) -> bool {
        self.dirty || self.animating
    }

    /// Advances and draws one frame. Returns whether the panel has finished
    /// closing, or cannot be drawn any more.
    pub fn frame(&mut self) -> bool {
        let start = Instant::now();
        let interval = start.duration_since(self.last_frame).as_secs_f32();
        let dt = frame_step(self.animating, interval, self.refresh);
        let continued = self.animating;
        self.last_frame = start;
        self.ready = false;
        self.dirty = false;
        self.animating = self.stage.step(dt);
        if self.stage.draw().is_err() {
            return true;
        }
        self.frames
            .add(start.elapsed(), continued.then_some(interval));
        self.stage.closed()
    }

    pub fn close(&mut self) {
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_CARET) };
        self.cancel_hold();
        // Or it would take the keyboard back while the panel fades.
        let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_REFOCUS) };
        self.keep_open = true;
        self.stage.close();
        self.invalidate();
    }

    pub fn closing(&self) -> bool {
        self.stage.closing
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    /// Keeps the caret visible and blinking again.
    fn blink(&mut self) {
        self.active = Instant::now();
        self.stage.caret = true;
        let blink = unsafe { GetCaretBlinkTime() };
        if blink != u32::MAX && blink > 0 {
            unsafe { SetTimer(Some(self.hwnd), TIMER_CARET, blink, None) };
        }
    }

    /// The model changed: let the stage follow and draw.
    fn changed(&mut self) {
        self.stage.sync();
        self.blink();
        self.invalidate();
    }

    pub fn theme_changed(&mut self) {
        let dark = system_dark();
        let translucent = self.stage.theme.translucent && transparency_enabled();
        self.stage.theme = Theme::new(dark, translucent);
        self.stage.invalidate();
        self.invalidate();
    }

    fn cancel_hold(&mut self) {
        if self.holding.take().is_some() {
            let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_HOLD) };
        }
    }

    pub fn timer(&mut self, timer: usize) -> Effect {
        match timer {
            TIMER_CARET => {
                if self.active.elapsed().as_secs() >= BLINK_SECONDS {
                    let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_CARET) };
                    if self.stage.caret {
                        return Effect::None;
                    }
                }
                self.stage.caret = !self.stage.caret;
                self.stage.invalidate();
                self.invalidate();
            }
            TIMER_HOLD => {
                let held = self.holding;
                self.cancel_hold();
                if held.is_some_and(|i| self.stage.model.open_popup(i)) {
                    self.spent = true;
                    self.stage.release();
                    self.changed();
                }
            }
            TIMER_REFOCUS => {
                let _ = unsafe { KillTimer(Some(self.hwnd), TIMER_REFOCUS) };
                if !self.closing() {
                    return Effect::Refocus;
                }
            }
            _ => {}
        }
        Effect::None
    }

    fn pick(&mut self, index: usize, keep: bool) -> Effect {
        match self.stage.model.items.get(index) {
            Some(&item) => {
                self.stage.picked(index);
                self.invalidate();
                Effect::Pick {
                    item,
                    tone: self.stage.model.tone(item),
                    keep,
                }
            }
            None => Effect::None,
        }
    }

    /// A skin tone was chosen in the picker: remember it and insert.
    fn choose_tone(&mut self, tone: usize, keep: bool) -> Effect {
        let model = &mut self.stage.model;
        let Some(popup) = model.popup.take() else {
            return Effect::None;
        };
        let Some(&item @ Item::Emoji(emoji)) = model.items.get(popup.index) else {
            return Effect::None;
        };
        let tone = tone.min(5) as u8;
        if tone == 0 {
            model.tones.remove(&emoji);
        } else {
            model.tones.insert(emoji, tone);
        }
        self.changed();
        self.stage.picked(popup.index);
        Effect::Pick { item, tone, keep }
    }

    fn switch_view(&mut self, view: View) {
        self.stage.model.query.clear();
        self.stage.model.set_view(view);
        self.changed();
    }

    fn toggle_card(&mut self) {
        let open = !self.stage.model.card;
        self.stage.model.set_card(open);
        self.changed();
    }

    pub fn set_templates(&mut self, templates: Arc<Vec<Template>>) {
        self.templates = Some(templates);
        if !self.stage.model.strokes.is_empty() {
            self.recognise();
        }
    }

    pub fn has_templates(&self) -> bool {
        self.templates.is_some()
    }

    fn recognise(&mut self) {
        let Some(templates) = &self.templates else {
            return;
        };
        let results = recognise(templates, &self.stage.model.strokes, CANVAS.h, DRAW_RESULTS);
        self.stage
            .model
            .set_draw_results(results.into_iter().map(Item::Symbol).collect());
        self.changed();
    }

    fn undo(&mut self) {
        self.stage.model.strokes.pop();
        self.after_erase();
    }

    fn after_erase(&mut self) {
        if self.stage.model.strokes.is_empty() {
            self.stage.model.set_draw_results(Vec::new());
            self.changed();
        } else {
            self.recognise();
        }
    }

    pub fn key_down(&mut self, key: WPARAM) -> Effect {
        if self.closing() {
            return Effect::None;
        }
        // The grid may change under a held button.
        self.cancel_hold();
        let key = VIRTUAL_KEY(key.0 as u16);
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(k.0)) < 0 };
        let shift = held(VK_SHIFT);
        let model = &mut self.stage.model;
        if let Some(popup) = &mut model.popup {
            match key {
                VK_LEFT => popup.highlighted = popup.highlighted.saturating_sub(1),
                VK_RIGHT => popup.highlighted = (popup.highlighted + 1).min(5),
                VK_RETURN => {
                    let tone = popup.highlighted;
                    return self.choose_tone(tone, shift);
                }
                VK_ESCAPE => model.popup = None,
                _ => {}
            }
            self.changed();
            return Effect::None;
        }
        match key {
            VK_ESCAPE if model.card => model.set_card(false),
            VK_ESCAPE if model.query.is_empty() => return Effect::Close,
            VK_ESCAPE => model.set_query(String::new()),
            VK_RETURN => {
                let selected = model.selected;
                return self.pick(selected, shift);
            }
            VK_LEFT => model.move_selection(-1, 0),
            VK_RIGHT => model.move_selection(1, 0),
            VK_UP => model.move_selection(0, -1),
            VK_DOWN => model.move_selection(0, 1),
            VK_TAB => {
                let count = View::ALL.len();
                let step = if shift { count - 1 } else { 1 };
                let next = View::ALL[(model.view.index() + step) % count];
                self.switch_view(next);
                return Effect::None;
            }
            VIRTUAL_KEY(0x5a) if held(VK_CONTROL) && model.card => self.undo(),
            _ => return Effect::None,
        }
        self.changed();
        Effect::None
    }

    /// A typed UTF-16 unit, after dead keys have been composed.
    pub fn character(&mut self, unit: u16) -> Effect {
        if self.closing() {
            return Effect::None;
        }
        self.cancel_hold();
        let mut query = self.stage.model.query.clone();
        match unit {
            0x08 => {
                if query.pop().is_none() {
                    return Effect::None;
                }
            }
            0x7f => {
                // Ctrl+Backspace: the last word.
                let end = query.trim_end().rfind(' ').map_or(0, |i| i + 1);
                query.truncate(end);
            }
            0xd800..=0xdbff => {
                self.surrogate = Some(unit);
                return Effect::None;
            }
            0..=0x1f => return Effect::None,
            _ => {
                let units = self.surrogate.take().into_iter().chain([unit]);
                query.extend(char::decode_utf16(units).filter_map(|c| c.ok()));
            }
        }
        if query.chars().count() > 80 {
            return Effect::None;
        }
        self.stage.model.set_query(query);
        self.changed();
        Effect::None
    }

    fn position(&self, lparam: LPARAM) -> (f32, f32) {
        let x = (lparam.0 & 0xffff) as i16;
        let y = ((lparam.0 >> 16) & 0xffff) as i16;
        (
            to_panel(f32::from(x), self.scale),
            to_panel(f32::from(y), self.scale),
        )
    }

    fn canvas_point(x: f32, y: f32) -> (f32, f32) {
        (
            (x - CANVAS.x).clamp(0.0, CANVAS.w),
            (y - CANVAS.y).clamp(0.0, CANVAS.h),
        )
    }

    pub fn mouse(&mut self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Effect {
        const SHIFT: usize = 0x4;
        let shift = wparam.0 & SHIFT != 0;
        if self.closing() {
            return Effect::None;
        }
        match message {
            WM_MOUSEMOVE => {
                let (x, y) = self.position(lparam);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut track) };
                self.moved(x, y);
            }
            WM_MOUSELEAVE => {
                self.cancel_hold();
                if self.stage.model.hover.take().is_some() {
                    self.changed();
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (x, y) = self.position(lparam);
                // Around the panel is only its shadow: that is outside.
                if !Rect::new(0.0, 0.0, WIDTH, HEIGHT).contains(x, y) {
                    return Effect::Close;
                }
                unsafe { SetCapture(self.hwnd) };
                self.button_down(x, y);
            }
            WM_LBUTTONUP => {
                let (x, y) = self.position(lparam);
                self.cancel_hold();
                let _ = unsafe { ReleaseCapture() };
                return self.button_up(x, y, shift);
            }
            WM_RBUTTONUP => {
                let (x, y) = self.position(lparam);
                self.stage.model.popup = None;
                if let Hit::Item(i) = self.stage.model.hit(x, y) {
                    self.stage.model.open_popup(i);
                }
                self.changed();
            }
            WM_MOUSEWHEEL => {
                self.cancel_hold();
                let delta = (wparam.0 >> 16) as u16 as i16;
                // Precision touchpads send fractions of a notch.
                let precise = delta % 120 != 0;
                let notch = if precise { TOUCH_NOTCH } else { NOTCH };
                self.stage.wheel(-f32::from(delta) / 120.0 * notch, precise);
                self.invalidate();
            }
            _ => {}
        }
        Effect::None
    }

    fn moved(&mut self, x: f32, y: f32) {
        if self
            .holding
            .is_some_and(|i| self.stage.model.hit(x, y) != Hit::Item(i))
        {
            self.cancel_hold();
        }
        if !self.pointer_moved {
            let now = cursor();
            // Tests post messages without moving the real pointer.
            self.pointer_moved = now != self.pointer || self.stroking;
        }
        if self.stroking {
            let point = Self::canvas_point(x, y);
            if let Some(stroke) = self.stage.model.strokes.last_mut() {
                if stroke
                    .last()
                    .is_none_or(|&(px, py)| (px - point.0).hypot(py - point.1) > 1.2)
                {
                    stroke.push(point);
                    self.stage.invalidate();
                    self.invalidate();
                }
            }
            return;
        }
        if self.dragging_bar {
            self.stage.model.drag_scrollbar(y);
            self.stage.dragged_scrollbar();
            self.invalidate();
            return;
        }
        match self.stage.dragging() {
            Some((Bubble::Segment, _)) => {
                self.stage.drag(Bubble::Segment, x);
                self.invalidate();
                return;
            }
            Some((Bubble::Category, _)) => {
                let before = self.category_at(self.stage.dragging().map_or(x, |d| d.1));
                self.stage.drag(Bubble::Category, x);
                let now = self.category_at(x);
                if now != before {
                    self.stage.model.jump_to_category(now);
                    self.changed();
                }
                self.invalidate();
                return;
            }
            _ => {}
        }
        if !self.pointer_moved {
            return;
        }
        let hit = self.stage.model.hit(x, y);
        let model = &mut self.stage.model;
        if let Some(popup) = &mut model.popup {
            if let Hit::Tone(t) = hit {
                if popup.highlighted != t {
                    popup.highlighted = t;
                    self.changed();
                }
            }
            return;
        }
        let hover = match hit {
            Hit::Item(i) => Some(i),
            _ => None,
        };
        if hover != model.hover {
            model.hover = hover;
            // The one bubble is the selection too: what it is on, Enter inserts.
            if let Some(i) = hover {
                model.selected = i;
            }
            self.changed();
        }
    }

    fn category_at(&self, x: f32) -> usize {
        let w = category(0).w;
        (((x - category(0).x) / w).max(0.0) as usize).min(CATEGORIES - 1)
    }

    fn button_down(&mut self, x: f32, y: f32) {
        self.spent = false;
        let hit = self.stage.model.hit(x, y);
        if self.stage.model.popup.is_some() {
            if !matches!(hit, Hit::Tone(_)) {
                self.stage.model.popup = None;
                self.spent = true;
                self.changed();
            }
            return;
        }
        match hit {
            Hit::Segment(_) => {
                self.stage.press(Bubble::Segment);
                self.stage.drag(Bubble::Segment, x);
            }
            Hit::Pencil => self.stage.press(Bubble::Pencil),
            Hit::Item(i) => {
                self.stage.model.selected = i;
                self.stage.model.hover = Some(i);
                self.stage.press(Bubble::Cell);
                self.holding = Some(i);
                unsafe { SetTimer(Some(self.hwnd), TIMER_HOLD, HOLD_MS, None) };
            }
            Hit::Category(i) => {
                self.stage.press(Bubble::Category);
                self.stage.drag(Bubble::Category, x);
                self.stage.model.jump_to_category(i);
            }
            Hit::Canvas => {
                self.stroking = true;
                self.stage
                    .model
                    .strokes
                    .push(vec![Self::canvas_point(x, y)]);
            }
            Hit::Undo => self.undo(),
            Hit::Clear => {
                self.stage.model.strokes.clear();
                self.after_erase();
            }
            Hit::Scrollbar => {
                self.dragging_bar = true;
                self.stage.model.drag_scrollbar(y);
                self.stage.dragged_scrollbar();
            }
            _ => {}
        }
        self.changed();
    }

    fn button_up(&mut self, x: f32, y: f32, shift: bool) -> Effect {
        if std::mem::take(&mut self.stroking) {
            self.recognise();
            return Effect::None;
        }
        self.dragging_bar = false;
        let dragged = self.stage.dragging();
        let hit = self.stage.model.hit(x, y);
        self.stage.release();
        self.invalidate();
        if std::mem::take(&mut self.spent) {
            // Press-and-hold can slide onto a variant and let go there.
            return match hit {
                Hit::Tone(tone) => self.choose_tone(tone, shift),
                _ => Effect::None,
            };
        }
        if let Some((bubble, _)) = dragged {
            if bubble == Bubble::Segment {
                // Whichever segment the bubble was let go nearest to.
                let nearest = View::ALL
                    .into_iter()
                    .min_by_key(|v| (segment(v.index()).centre().0 - x).abs() as u32);
                if let Some(view) = nearest.filter(|&v| v != self.stage.model.view) {
                    self.switch_view(view);
                }
            }
            return Effect::None;
        }
        match hit {
            Hit::Tone(tone) => self.choose_tone(tone, shift),
            Hit::Pencil => {
                self.toggle_card();
                Effect::None
            }
            Hit::Item(i) if i == self.stage.model.selected => self.pick(i, shift),
            _ => Effect::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage::MARGIN;
    use std::collections::HashMap;

    /// A panel with no window, drawing offscreen.
    fn panel(query: &str) -> Panel {
        let model = Model::new(View::Symbols, query, HashMap::new());
        let mut stage = crate::render::offscreen(model, false).unwrap();
        stage.finish();
        let none = HWND::default();
        Panel::new(none, none, stage, (1.0, 1.0 / 60.0), Frames::default())
    }

    /// A panel searching for an emoji that has skin tones, and the middle of
    /// its cell.
    fn toned() -> (Panel, (f32, f32)) {
        let panel = panel("thumbs up");
        let at = panel.stage.model.cell(0).unwrap().centre();
        (panel, at)
    }

    fn send(panel: &mut Panel, message: u32, (x, y): (f32, f32)) -> Effect {
        let px = |v: f32| ((v + MARGIN) as i32 & 0xffff) as isize;
        panel.mouse(message, WPARAM(0), LPARAM(px(x) | px(y) << 16))
    }

    #[test]
    fn a_click_picks() {
        let (mut panel, at) = toned();
        assert_eq!(send(&mut panel, WM_LBUTTONDOWN, at), Effect::None);
        assert!(matches!(
            send(&mut panel, WM_LBUTTONUP, at),
            Effect::Pick { keep: false, .. }
        ));
    }

    #[test]
    fn letting_go_after_a_hold_leaves_the_picker_open() {
        let (mut panel, at) = toned();
        send(&mut panel, WM_LBUTTONDOWN, at);
        panel.timer(TIMER_HOLD);
        assert!(panel.stage.model.popup.is_some());
        assert_eq!(send(&mut panel, WM_LBUTTONUP, at), Effect::None);
        assert!(panel.stage.model.popup.is_some());
        // Then a tone is clicked.
        let tone = panel.stage.model.tone_cell(3).unwrap().centre();
        send(&mut panel, WM_LBUTTONDOWN, tone);
        assert!(matches!(
            send(&mut panel, WM_LBUTTONUP, tone),
            Effect::Pick { tone: 3, .. }
        ));
    }

    #[test]
    fn a_hold_can_slide_onto_a_tone() {
        let (mut panel, at) = toned();
        send(&mut panel, WM_LBUTTONDOWN, at);
        panel.timer(TIMER_HOLD);
        let tone = panel.stage.model.tone_cell(5).unwrap().centre();
        assert!(matches!(
            send(&mut panel, WM_LBUTTONUP, tone),
            Effect::Pick { tone: 5, .. }
        ));
    }

    #[test]
    fn clicking_off_the_picker_only_closes_it() {
        let (mut panel, at) = toned();
        send(&mut panel, WM_RBUTTONUP, at);
        assert!(panel.stage.model.popup.is_some());
        send(&mut panel, WM_LBUTTONDOWN, at);
        assert_eq!(send(&mut panel, WM_LBUTTONUP, at), Effect::None);
        assert!(panel.stage.model.popup.is_none());
    }

    #[test]
    fn a_category_clears_the_search_and_jumps_there() {
        let mut panel = panel("arrow");
        let at = crate::model::category(3).centre();
        send(&mut panel, WM_LBUTTONDOWN, at);
        send(&mut panel, WM_LBUTTONUP, at);
        let model = &panel.stage.model;
        assert!(!model.searching());
        assert!(model.scroll > 0.0 && model.sections.contains(&model.scroll));
        assert_eq!(model.active_category(), 3);
    }

    #[test]
    fn leaving_the_cell_or_scrolling_ends_the_hold() {
        let (mut panel, at) = toned();
        let off = (at.0 + 60.0, at.1);
        send(&mut panel, WM_LBUTTONDOWN, at);
        send(&mut panel, WM_MOUSEMOVE, off);
        panel.timer(TIMER_HOLD);
        assert!(panel.stage.model.popup.is_none());
        send(&mut panel, WM_LBUTTONUP, off);

        send(&mut panel, WM_LBUTTONDOWN, at);
        panel.mouse(WM_MOUSEWHEEL, WPARAM(0xff88 << 16), LPARAM(0));
        panel.timer(TIMER_HOLD);
        assert!(panel.stage.model.popup.is_none());
    }

    #[test]
    fn a_closing_panel_does_not_take_the_keyboard_back() {
        let mut panel = panel("");
        assert_eq!(panel.timer(TIMER_REFOCUS), Effect::Refocus);
        panel.close();
        assert_eq!(panel.timer(TIMER_REFOCUS), Effect::None);
    }

    #[test]
    fn frames_advance_by_what_is_seen() {
        let refresh = 1.0 / 60.0;
        // Drawn back to back into the queue: still a refresh apart on screen.
        assert_eq!(frame_step(true, 0.002, refresh), refresh);
        assert_eq!(frame_step(true, 0.025, refresh), 0.025);
        // A stall does not jump the animation ahead.
        assert_eq!(frame_step(true, 1.0, refresh), 1.0 / 30.0);
        assert_eq!(frame_step(false, 5.0, refresh), refresh);
        // A display slower than 30 Hz.
        assert_eq!(frame_step(true, 0.001, 1.0 / 24.0), 1.0 / 24.0);
    }
}
