//! The panel in motion: follows the model with springs and draws each frame.
//! It knows nothing about the window, so `--render` draws the same frames.

use windows::core::{Interface, Result};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1RenderTarget};

use crate::data::Item;
use crate::gpu::{Globals, Gpu, Layer};
use crate::model::*;
use crate::motion::{Scroller, Spring};
use crate::paint::{Moment, Painter, Picker, APPEAR_SECONDS};
use crate::theme::Theme;

/// Room around the panel, inside the window, for its shadow and its bounce.
pub const MARGIN: f32 = 20.0;
const POP_SECONDS: f32 = 0.24;
const SCROLLBAR_SECONDS: f32 = 0.8;
const SLIDE: f32 = 40.0;

/// Device pixels per unit of the layout at a DPI scale.
pub fn unit(scale: f32) -> f32 {
    scale * ZOOM
}

/// The room around the panel in whole pixels, which is where the panel really
/// starts in its window.
pub fn margin(unit: f32) -> u32 {
    (MARGIN * unit).round() as u32
}

/// Where a window pixel lies on the panel, in the layout's units.
pub fn to_panel(pixel: f32, unit: f32) -> f32 {
    (pixel - margin(unit) as f32) / unit
}

/// The window pixel of a place on the panel.
pub fn to_window(at: f32, unit: f32) -> f32 {
    at * unit + margin(unit) as f32
}

/// The shader's measures in layout units, taken from the pixel sizes so that
/// every layer is sampled texel for pixel at any scale: the window's size and
/// margin, and the size of the panel's layers (which rounding can leave a
/// fraction of a unit off the panel's own).
fn measures(panel: (u32, u32), window: (u32, u32), unit: f32) -> ([f32; 4], [f32; 4]) {
    let at = |pixels: u32| pixels as f32 / unit;
    let margin = (window.0 - panel.0) / 2;
    (
        [at(window.0), at(window.1), at(margin), unit],
        [at(panel.0), at(panel.1), 0.0, 0.0],
    )
}

/// The panel's and the window's size in pixels at a DPI scale.
pub fn sizes(scale: f32) -> ((u32, u32), (u32, u32)) {
    let px = |v: f32| (v * unit(scale)).round() as u32;
    let margin = margin(unit(scale));
    let panel = (px(WIDTH), px(HEIGHT));
    (panel, (panel.0 + 2 * margin, panel.1 + 2 * margin))
}

/// The bubbles that can be pressed and dragged.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bubble {
    Segment,
    Category,
    Cell,
    Pencil,
}

struct Springs {
    open: Spring,
    segment: Spring,
    category: Spring,
    cell_x: Spring,
    /// In content coordinates, so that scrolling carries the bubble along.
    cell_y: Spring,
    cell: Spring,
    press: Spring,
    slide: Spring,
    /// The category bar's bubble, gone while searching.
    mark: Spring,
    card: Spring,
    pencil: Spring,
    picker: Spring,
    highlight: Spring,
    scrollbar: Spring,
}

impl Springs {
    fn all(&mut self) -> [&mut Spring; 14] {
        [
            &mut self.open,
            &mut self.segment,
            &mut self.category,
            &mut self.cell_x,
            &mut self.cell_y,
            &mut self.cell,
            &mut self.press,
            &mut self.slide,
            &mut self.mark,
            &mut self.card,
            &mut self.pencil,
            &mut self.picker,
            &mut self.highlight,
            &mut self.scrollbar,
        ]
    }
}

pub struct Stage {
    pub model: Model,
    pub gpu: Gpu,
    painter: Painter,
    pub theme: Theme,
    scale: f32,
    /// Windows' animation effects are off: everything jumps into place.
    reduced: bool,
    springs: Springs,
    scroller: Scroller,
    pub closing: bool,
    /// The point of the panel it grows out of: the side of the text caret.
    pub origin: (f32, f32),
    pressed: Option<Bubble>,
    dragged: Option<(Bubble, f32)>,
    slide_from: f32,
    appear: f32,
    pop: Option<(usize, f32)>,
    picker: Option<(Picker, (f32, f32))>,
    since_scrolled: f32,
    pub caret: bool,
    seen: (View, u32, bool),
    /// The scroll target the animation already knows about.
    seen_target: f32,
    /// The grid's soft edges in the frame drawn last, and in the one kept of
    /// the view being left.
    shown_edges: [f32; 4],
    left_edges: [f32; 4],
    content_dirty: bool,
    overlay_dirty: bool,
}

fn mix(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> [f32; 4] {
    let at = |a: f32, b: f32| a + (b - a) * t.clamp(0.0, 1.0);
    [at(a.r, b.r), at(a.g, b.g), at(a.b, b.b), at(a.a, b.a)]
}

fn array(r: Rect) -> [f32; 4] {
    [r.x, r.y, r.w, r.h]
}

fn around(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x - w / 2.0, y - h / 2.0, w, h)
}

impl Stage {
    pub fn new(model: Model, gpu: Gpu, theme: Theme, scale: f32, reduced: bool) -> Result<Self> {
        let factory: ID2D1Factory = gpu.factory.cast()?;
        let target: ID2D1RenderTarget = gpu.d2d.cast()?;
        let painter = Painter::new(&factory, target, scale)?;
        let spring = |x, response, damping| Spring::new(x, response, damping, 0.002);
        let place = |x, response, damping| Spring::new(x, response, damping, 0.05);
        let springs = Springs {
            open: spring(0.0, 0.34, 0.74),
            segment: place(segment(model.view.index()).centre().0, 0.36, 0.72),
            category: place(category(model.active_category()).centre().0, 0.34, 0.74),
            cell_x: place(0.0, 0.24, 0.78),
            cell_y: place(0.0, 0.24, 0.78),
            cell: spring(0.0, 0.2, 1.0),
            press: spring(0.0, 0.22, 0.62),
            slide: spring(1.0, 0.36, 1.0),
            mark: spring(f32::from(u8::from(!model.searching())), 0.26, 1.0),
            card: spring(0.0, 0.40, 0.82),
            pencil: spring(f32::from(u8::from(model.view == View::Symbols)), 0.3, 0.68),
            picker: spring(0.0, 0.26, 0.72),
            highlight: spring(0.0, 0.22, 0.76),
            scrollbar: spring(0.0, 0.25, 1.0),
        };
        let seen = (model.view, model.generation, model.card);
        let mut stage = Self {
            model,
            gpu,
            painter,
            theme,
            scale,
            reduced,
            springs,
            scroller: Scroller::on_lines(CELL_H),
            closing: false,
            origin: (WIDTH / 2.0, 0.0),
            pressed: None,
            dragged: None,
            slide_from: 1.0,
            appear: APPEAR_SECONDS,
            pop: None,
            picker: None,
            since_scrolled: SCROLLBAR_SECONDS,
            caret: true,
            seen,
            seen_target: 0.0,
            shown_edges: [0.0; 4],
            left_edges: [0.0; 4],
            content_dirty: true,
            overlay_dirty: true,
        };
        stage.place_cell(true);
        stage.springs.cell.snap(stage.springs.cell.target);
        Ok(stage)
    }

    /// Starts the opening animation.
    pub fn show(&mut self) {
        self.springs.open.target = 1.0;
    }

    /// Starts the closing animation; `picked` is the cell to make pop.
    pub fn close(&mut self) {
        self.closing = true;
        self.springs.open.tune(0.20, 1.0);
        self.springs.open.target = 0.0;
    }

    /// The closing animation has nothing left to show.
    pub fn closed(&self) -> bool {
        self.closing && (self.springs.open.x < 0.03 || self.reduced)
    }

    /// The cell of the picked item pops.
    pub fn picked(&mut self, index: usize) {
        if !self.reduced {
            self.pop = Some((index, 0.0));
        }
        self.content_dirty = true;
    }

    /// Where the highlighted item's bubble belongs.
    fn place_cell(&mut self, jump: bool) {
        let index = self.model.hover.unwrap_or(self.model.selected);
        let cell = self
            .model
            .content_cell(index)
            .filter(|_| index < self.model.items.len());
        let Some(cell) = cell else {
            self.springs.cell.target = 0.0;
            return;
        };
        let (x, y) = cell.centre();
        if jump || self.springs.cell.x < 0.05 {
            self.springs.cell_x.snap(x);
            self.springs.cell_y.snap(y);
        } else {
            self.springs.cell_x.target = x;
            self.springs.cell_y.target = y;
        }
        self.springs.cell.target = 1.0;
    }

    /// Takes in whatever changed in the model.
    pub fn sync(&mut self) {
        let (view, generation, card) = (self.model.view, self.model.generation, self.model.card);
        let rebuilt = generation != self.seen.1;
        if view != self.seen.0 {
            // The old content is still in its layer: keep it to slide it out.
            self.gpu.keep_content();
            // It goes on fading where it did, not where the new view does.
            self.left_edges = self.shown_edges;
            self.slide_from = if view.index() > self.seen.0.index() {
                1.0
            } else {
                -1.0
            };
            self.springs.slide.snap(0.0);
            self.springs.slide.target = 1.0;
            self.appear = APPEAR_SECONDS;
        } else if rebuilt && card == self.seen.2 {
            // New results come in one after another; the card coming or going
            // is animation enough.
            self.appear = 0.0;
        }
        self.seen = (view, generation, card);
        if rebuilt {
            self.seen_target = self.model.target;
            self.scroller.snap(self.model.scroll);
            self.pop = None;
            self.place_cell(true);
        } else {
            if self.model.target != self.seen_target {
                self.seen_target = self.model.target;
                self.scroller.go(self.model.target);
                self.since_scrolled = 0.0;
            }
            self.place_cell(false);
        }
        if self.dragged.map(|d| d.0) != Some(Bubble::Segment) {
            self.springs.segment.target = segment(view.index()).centre().0;
        }
        if self.dragged.map(|d| d.0) != Some(Bubble::Category) && !self.model.searching() {
            self.springs.category.target = category(self.model.active_category()).centre().0;
            if rebuilt {
                self.springs.category.snap(self.springs.category.target);
            }
        }
        self.springs.mark.target = f32::from(u8::from(!self.model.searching()));
        self.springs.card.target = f32::from(u8::from(card));
        self.springs.pencil.target = f32::from(u8::from(view == View::Symbols));
        self.sync_picker();
        self.content_dirty = true;
        self.overlay_dirty = true;
    }

    fn sync_picker(&mut self) {
        let shown = self.model.popup.and_then(|popup| {
            let rect = self.model.popup_rect()?;
            let cell = self.model.cell(popup.index)?;
            match self.model.items.get(popup.index) {
                Some(&Item::Emoji(emoji)) => {
                    let (x, y) = cell.centre();
                    let y = if rect.y < y { rect.bottom() } else { rect.y };
                    let picker = Picker {
                        rect,
                        emoji,
                        highlighted: popup.highlighted,
                    };
                    Some((picker, (x, y)))
                }
                _ => None,
            }
        });
        match shown {
            Some((picker, origin)) => {
                if self.springs.picker.target == 0.0 {
                    self.springs.highlight.snap(picker.highlighted as f32);
                    self.springs.picker.tune(0.26, 0.72);
                }
                self.springs.highlight.target = picker.highlighted as f32;
                self.springs.picker.target = 1.0;
                self.picker = Some((picker, origin));
            }
            None => {
                if self.springs.picker.target != 0.0 {
                    self.springs.picker.tune(0.16, 1.0);
                    self.springs.picker.target = 0.0;
                }
            }
        }
    }

    /// The wheel or the touchpad moved the grid by so many pixels.
    pub fn wheel(&mut self, by: f32, precise: bool) {
        let (max, height) = (self.model.max_scroll(), self.model.grid().h);
        // A wheel's notch is whole lines, so that each one lands on a line.
        let by = if precise {
            by
        } else {
            (by / CELL_H).round() * CELL_H
        };
        self.scroller.wheel(by, precise, max, height);
        if self.reduced {
            // No momentum and no pull past the ends: straight there.
            self.scroller.arrive(max);
            self.model.scroll = self.scroller.position();
        }
        self.model.target = self.scroller.spring.target.clamp(0.0, max);
        self.seen_target = self.model.target;
        self.model.popup = None;
        self.model.hover = None;
        self.since_scrolled = 0.0;
        self.sync_picker();
        self.place_cell(false);
        if !self.model.searching() {
            self.springs.category.target = category(self.model.active_category()).centre().0;
        }
        self.content_dirty = true;
    }

    /// The scrollbar is being dragged to where the model already is.
    pub fn dragged_scrollbar(&mut self) {
        self.scroller.snap(self.model.scroll);
        self.seen_target = self.model.target;
        self.since_scrolled = 0.0;
        self.sync();
    }

    pub fn press(&mut self, bubble: Bubble) {
        self.pressed = Some(bubble);
        self.springs.press.tune(0.22, 0.62);
        self.springs.press.target = 1.0;
        self.content_dirty = true;
    }

    pub fn release(&mut self) {
        self.dragged = None;
        self.springs.press.tune(0.32, 0.5);
        self.springs.press.target = 0.0;
        self.sync();
    }

    /// The segmented control's or category bar's bubble follows the pointer.
    pub fn drag(&mut self, bubble: Bubble, x: f32) {
        self.dragged = Some((bubble, x));
        match bubble {
            Bubble::Segment => {
                let last = View::ALL.len() - 1;
                self.springs.segment.target =
                    x.clamp(segment(0).centre().0, segment(last).centre().0);
            }
            Bubble::Category => {
                self.springs.category.target =
                    x.clamp(category(0).centre().0, category(CATEGORIES - 1).centre().0);
            }
            _ => {}
        }
    }

    pub fn dragging(&self) -> Option<(Bubble, f32)> {
        self.dragged
    }

    /// Advances by `dt` seconds. Returns whether more frames are needed.
    pub fn step(&mut self, dt: f32) -> bool {
        let mut moving = false;
        if self.scroller.moving() {
            let max = self.model.max_scroll();
            moving |= self.scroller.step(dt, max);
            if self.reduced {
                self.scroller.arrive(max);
            }
            self.model.scroll = self.scroller.position();
            self.since_scrolled = 0.0;
            self.content_dirty = true;
        }
        self.since_scrolled += dt;
        let scrollbar = f32::from(u8::from(self.since_scrolled < SCROLLBAR_SECONDS));
        self.springs.scrollbar.target = scrollbar;
        moving |= scrollbar > 0.0;
        if self.appear < APPEAR_SECONDS {
            self.appear = if self.reduced {
                APPEAR_SECONDS
            } else {
                self.appear + dt
            };
            moving = true;
            self.content_dirty = true;
        }
        if let Some((_, t)) = &mut self.pop {
            *t += dt;
            if *t >= POP_SECONDS {
                self.pop = None;
            }
            moving = true;
            self.content_dirty = true;
        }
        let content = |s: &Springs| [s.scrollbar.x, s.pencil.x, s.mark.x, s.press.x, s.card.x];
        let overlay = |s: &Springs| [s.card.x, s.picker.x, s.highlight.x];
        let before = (content(&self.springs), overlay(&self.springs));
        let reduced = self.reduced;
        for spring in self.springs.all() {
            if reduced {
                spring.snap(spring.target);
            } else {
                moving |= spring.step(dt);
            }
        }
        self.content_dirty |= content(&self.springs) != before.0;
        self.overlay_dirty |= overlay(&self.springs) != before.1;
        moving
    }

    fn globals(&self) -> Globals {
        let s = &self.springs;
        let theme = &self.theme;
        let (window, extent) = measures(self.gpu.panel, self.gpu.window, self.scale);
        let open = s.open.x.max(0.0);
        let (grow, opacity) = if self.reduced {
            (1.0, s.open.target)
        } else {
            (0.86 + 0.14 * open, (open * 1.7).min(1.0))
        };
        let slide = s.slide.x;
        let grid = self.model.visual_grid();
        let colour = |c: D2D1_COLOR_F| [c.r, c.g, c.b, c.a];
        let mut g = Globals {
            window,
            panel: [WIDTH, HEIGHT, RADIUS, opacity],
            open: [
                self.origin.0,
                self.origin.1,
                grow,
                f32::from(u8::from(theme.translucent)),
            ],
            tint: colour(theme.tint),
            look: [
                theme.saturation,
                theme.brightness,
                0.0,
                f32::from(u8::from(theme.dark)),
            ],
            solid: colour(theme.background),
            grid: array(grid),
            edges: self.model.edges(s.card.x),
            left_edges: self.left_edges,
            extent,
            slide: [
                self.slide_from * (1.0 - slide) * SLIDE,
                (slide * 1.3).clamp(0.0, 1.0),
                -self.slide_from * slide * SLIDE,
                (1.0 - slide * 1.8).clamp(0.0, 1.0),
            ],
            sheet_tint: colour(theme.sheet),
            line: colour(theme.line),
            ..Globals::default()
        };

        let mut surface = 0;
        let mut add = |r: Rect, radius: f32, fill: [f32; 4], shown: f32| {
            if shown > 0.01 {
                g.surface_rect[surface] = array(r);
                g.surface_style[surface] = [radius, 0.0, 0.0, 0.0];
                g.surface_fill[surface] = [fill[0], fill[1], fill[2], fill[3] * shown.min(1.0)];
                surface += 1;
            }
        };
        let body = colour(theme.surface);
        add(SEARCH, SEARCH.h / 2.0, body, 1.0);
        add(SEGMENTED, SEGMENTED.h / 2.0, body, 1.0);
        let pressed = |b: Bubble| {
            if self.pressed == Some(b) {
                s.press.x
            } else {
                0.0
            }
        };
        let pencil = PENCIL.scaled(s.pencil.x.max(0.0) * (1.0 + 0.12 * pressed(Bubble::Pencil)));
        let filled = mix(theme.surface, theme.accent, s.card.x);
        add(pencil, pencil.h / 2.0, filled, s.pencil.x);
        add(BAR, BAR.h / 2.0, body, 1.0);

        let mut bubble = |i: usize, r: Rect, style: [f32; 3]| {
            g.bubble_rect[i] = array(r);
            g.bubble_style[i] = [r.w.min(r.h) / 2.0, style[0], style[1], style[2]];
        };
        // A bubble in motion stretches along its way and gets flatter; a
        // pressed one swells.
        let pill = |spring: &Spring, y: f32, w: f32, h: f32, press: f32| {
            let speed = spring.v.abs();
            let stretch = (speed * 0.055).min(w * 0.5);
            let flat = (speed * 0.006).min(h * 0.14);
            around(
                spring.x,
                y,
                w + stretch + 6.0 * press,
                h - flat + 6.0 * press,
            )
        };
        let press = pressed(Bubble::Segment);
        let width = segment(0).w - 4.0;
        let r = pill(
            &s.segment,
            SEGMENTED.centre().1,
            width,
            SEGMENTED.h - 4.0,
            press,
        );
        // Not magnified: across a wide pill that would slant the labels.
        bubble(0, r, [1.0, 1.0, theme.bubble]);
        let press = pressed(Bubble::Category);
        let r = pill(&s.category, BAR.centre().1, 30.0, 30.0, press);
        bubble(
            1,
            r,
            [1.08 + 0.10 * press, s.mark.x.clamp(0.0, 1.0), theme.mark],
        );
        let press = pressed(Bubble::Cell);
        let (x, mut y) = (s.cell_x.x, grid.y + s.cell_y.x - self.model.scroll);
        // It rides up with what it marks.
        y -= self.model.peek(y - CELL_H / 2.0, s.card.x);
        let w = 42.0 + (s.cell_x.v.abs() * 0.035).min(16.0) + 4.0 * press;
        let h = 40.0 + (s.cell_y.v.abs() * 0.035).min(14.0) + 4.0 * press;
        let grow = 0.7 + 0.3 * s.cell.x.clamp(0.0, 1.0);
        bubble(
            2,
            around(x, y, w * grow, h * grow),
            [1.06 + 0.08 * press, s.cell.x.clamp(0.0, 1.0), theme.mark],
        );

        let card = s.card.x;
        if card > 0.001 {
            let mut r = CARD;
            r.y += self.card_down();
            g.sheet_rect[0] = array(r);
            g.sheet_style[0] = [CARD_RADIUS, (card * 2.0).min(1.0), theme.sheet.a, 0.0];
        }
        if let Some((picker, origin)) = &self.picker {
            let p = s.picker.x;
            if p > 0.001 {
                let grow = self.picker_grow();
                let r = picker.rect;
                g.sheet_rect[1] = [
                    origin.0 + (r.x - origin.0) * grow,
                    origin.1 + (r.y - origin.1) * grow,
                    r.w * grow,
                    r.h * grow,
                ];
                g.sheet_style[1] = [r.h / 2.0 * grow, self.picker_opacity(), theme.sheet.a, 0.0];
            }
        }
        g
    }

    fn card_down(&self) -> f32 {
        (1.0 - self.springs.card.x) * (HEIGHT - CARD.y + 6.0)
    }

    fn picker_grow(&self) -> f32 {
        0.6 + 0.4 * self.springs.picker.x
    }

    fn picker_opacity(&self) -> f32 {
        (self.springs.picker.x * 1.6).clamp(0.0, 1.0)
    }

    fn moment(&self) -> Moment {
        let cell = match (self.pop, self.pressed) {
            (Some((index, t)), _) => {
                let swell = (t / POP_SECONDS * std::f32::consts::PI).sin();
                Some((index, 1.0 + 0.34 * swell))
            }
            (None, Some(Bubble::Cell)) => {
                Some((self.model.selected, 1.0 - 0.12 * self.springs.press.x))
            }
            _ => None,
        };
        Moment {
            caret: self.caret,
            appear: self.appear,
            cell,
            card: self.springs.card.x,
            scrollbar: self.springs.scrollbar.x,
            pencil: self.springs.pencil.x,
        }
    }

    /// The text caret changed or the theme did: draw the layers again.
    pub fn invalidate(&mut self) {
        self.content_dirty = true;
        self.overlay_dirty = true;
    }

    /// Draws one frame and presents it.
    pub fn draw(&mut self) -> Result<()> {
        if std::mem::take(&mut self.content_dirty) {
            let moment = self.moment();
            self.gpu.begin(Layer::Content);
            self.painter.content(&self.model, &self.theme, &moment);
            self.gpu.end()?;
        }
        if std::mem::take(&mut self.overlay_dirty) {
            self.gpu.begin(Layer::Overlay);
            if self.springs.card.x > 0.001 {
                self.painter
                    .card(&self.model, &self.theme, self.card_down());
            }
            if let Some((picker, origin)) = self.picker {
                if self.springs.picker.x > 0.001 {
                    let (grow, opacity) = (self.picker_grow(), self.picker_opacity());
                    let highlight = self.springs.highlight.x;
                    self.painter
                        .picker(&picker, &self.theme, highlight, origin, grow, opacity);
                }
            }
            self.gpu.end()?;
        }
        let globals = self.globals();
        self.shown_edges = globals.edges;
        let sheets = globals.sheet_style.iter().any(|s| s[1] > 0.001);
        self.gpu.composite(&globals, sheets);
        self.gpu.present()
    }

    /// Jumps to the end of every animation, for still pictures.
    pub fn finish(&mut self) {
        for spring in self.springs.all() {
            spring.snap(spring.target);
        }
        self.scroller.snap(self.model.target);
        self.model.scroll = self.model.target;
        self.appear = APPEAR_SECONDS;
        self.pop = None;
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn every_scale_samples_texel_for_pixel() {
        for dpi in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
            let u = unit(dpi);
            let (panel, window) = sizes(dpi);
            let (measured, extent) = measures(panel, window, u);
            let m = margin(u);
            assert_eq!(window, (panel.0 + 2 * m, panel.1 + 2 * m));
            for (pixels, extent) in [(panel.0, extent[0]), (panel.1, extent[1])] {
                for i in [0, pixels / 2, pixels - 1] {
                    // As the final pass does: from the window's pixel to the
                    // place on the panel, and from there to the layer's texel.
                    let at = (i + m) as f32 + 0.5;
                    let q = at / measured[3] - measured[2];
                    let texel = q / extent * pixels as f32;
                    assert!(
                        (texel - (i as f32 + 0.5)).abs() < 0.001,
                        "{dpi} {i} {texel}"
                    );
                    assert!((to_panel(at, u) - q).abs() < 0.001);
                    assert!((to_window(q, u) - at).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn the_view_being_left_keeps_its_own_edges() {
        let model = Model::new(View::Symbols, "", HashMap::new());
        let mut stage = crate::render::offscreen(model, false).unwrap();
        stage.model.scroll_to(100.0);
        stage.finish();
        stage.draw().unwrap();
        let before = stage.model.edges(0.0);
        assert!(before[2] > 0.0);
        stage.model.set_view(View::Emoji);
        stage.sync();
        assert_eq!(stage.left_edges, before);
        assert_eq!(stage.model.edges(0.0)[2], 0.0);
    }

    #[test]
    fn without_animations_the_grid_stops_at_its_ends() {
        let model = Model::new(View::Symbols, "", HashMap::new());
        let mut stage = crate::render::offscreen(model, false).unwrap();
        stage.reduced = true;
        stage.wheel(-500.0, false);
        stage.step(1.0 / 60.0);
        assert_eq!(stage.model.scroll, 0.0);
        let max = stage.model.max_scroll();
        stage.wheel(60.0, false);
        stage.step(1.0 / 60.0);
        assert_eq!(stage.model.scroll, CELL_H);
        // A touchpad is followed, and settles on a line when it stops.
        stage.wheel(30.0, true);
        stage.step(1.0 / 60.0);
        assert_eq!(stage.model.scroll, CELL_H + 30.0);
        for _ in 0..10 {
            stage.step(1.0 / 60.0);
        }
        assert_eq!(stage.model.scroll, 2.0 * CELL_H);
        stage.wheel(max * 2.0, true);
        stage.step(1.0 / 60.0);
        assert_eq!(stage.model.scroll, max);
    }
}
