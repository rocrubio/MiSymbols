//! Draws what lies on the glass: the content layer (search, labels, grid, bar)
//! and the overlay layer (what is on the drawing card and the tone picker). The
//! glass itself, the surfaces and the bubbles are the shader's work.

use std::collections::HashMap;

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows_numerics::{Matrix3x2, Vector2};

use crate::data::{image, Item, EMOJIS, EMOJI_GROUPS, SYMBOLS, TONES};
use crate::fonts::Fonts;
use crate::gfx::{self, Wic};
use crate::model::*;
use crate::motion::rise;
use crate::theme::Theme;

pub const EMOJI_SIZE: f32 = 29.0;
const SYMBOL_EM: f32 = 26.0;
const ICON_SIZE: f32 = 17.0;
const CATEGORY_EM: f32 = 18.0;
const CACHE_LIMIT: usize = 320;
/// Results appear one after another: the delay between cells and the last one
/// that is delayed, and how long the whole lasts.
const STAGGER: f32 = 0.005;
const STAGGERED: usize = 30;
pub const APPEAR_SECONDS: f32 = 0.45;

/// The emoji standing for each group in the category bar.
const GROUP_ICONS: [&str; 9] = [
    "\u{1f600}",
    "\u{1f44b}",
    "\u{1f43b}",
    "\u{1f354}",
    "\u{1f697}",
    "\u{26bd}",
    "\u{1f4a1}",
    "\u{2764}\u{fe0f}",
    "\u{1f3c1}",
];
const CATEGORY_ICONS: [char; 9] = ['§', '€', '±', '→', 'Ω', '½', '■', '★', '⌘'];

/// Which name is shown: Catalan or Spanish Windows get their language.
pub fn ui_language() -> usize {
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        0x03 => 1,
        0x0a => 2,
        _ => 0,
    }
}

/// The moving parts of one content frame.
#[derive(Default, Clone, Copy)]
pub struct Moment {
    /// The text caret is in its visible half.
    pub caret: bool,
    /// Seconds since the grid was rebuilt.
    pub appear: f32,
    /// A cell being pressed or just picked, and its size.
    pub cell: Option<(usize, f32)>,
    /// How far the drawing card is up.
    pub card: f32,
    /// Opacity of the scrollbar.
    pub scrollbar: f32,
    /// How far the pencil button has appeared.
    pub pencil: f32,
}

/// A tone picker being shown, also while it fades away.
#[derive(Clone, Copy)]
pub struct Picker {
    pub rect: Rect,
    pub emoji: u16,
    pub highlighted: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
}

struct Formats {
    search: IDWriteTextFormat,
    label: IDWriteTextFormat,
    strong: IDWriteTextFormat,
    header: IDWriteTextFormat,
    name: IDWriteTextFormat,
}

pub struct Painter {
    target: ID2D1RenderTarget,
    brush: ID2D1SolidColorBrush,
    round: ID2D1StrokeStyle,
    fonts: Fonts,
    wic: Wic,
    formats: Formats,
    scale: f32,
    /// Emoji bitmaps of the cells drawn recently, by (emoji, tone).
    cells: HashMap<(u16, u8), ID2D1Bitmap>,
    /// Grey category bar icons.
    icons: HashMap<(usize, bool), ID2D1Bitmap>,
    language: usize,
}

fn rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn faded(color: D2D1_COLOR_F, by: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        a: color.a * by.clamp(0.0, 1.0),
        ..color
    }
}

fn format(
    factory: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
) -> Result<IDWriteTextFormat> {
    let family: PCWSTR = w!("Segoe UI Variable Text");
    unsafe {
        let format = factory.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            ..Default::default()
        };
        let ellipsis = factory.CreateEllipsisTrimmingSign(&format)?;
        format.SetTrimming(&trimming, &ellipsis)?;
        Ok(format)
    }
}

impl Painter {
    /// `scale` is device pixels per DIP and must match the target's DPI.
    pub fn new(factory: &ID2D1Factory, target: ID2D1RenderTarget, scale: f32) -> Result<Self> {
        let fonts = Fonts::new()?;
        let black = D2D1_COLOR_F {
            a: 1.0,
            ..Default::default()
        };
        let brush = unsafe { target.CreateSolidColorBrush(&black, None)? };
        unsafe { target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
        let properties = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let round = unsafe { factory.CreateStrokeStyle(&properties, None)? };
        let formats = Formats {
            search: format(&fonts.dwrite, 15.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            label: format(&fonts.dwrite, 14.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            strong: format(&fonts.dwrite, 14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            header: format(&fonts.dwrite, 13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            name: format(&fonts.dwrite, 13.0, DWRITE_FONT_WEIGHT_NORMAL)?,
        };
        Ok(Self {
            target,
            brush,
            round,
            fonts,
            wic: Wic::new()?,
            formats,
            scale,
            cells: HashMap::new(),
            icons: HashMap::new(),
            language: ui_language(),
        })
    }

    fn color(&self, color: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color) };
        &self.brush
    }

    fn fill(&self, r: Rect, radius: f32, color: D2D1_COLOR_F) {
        unsafe {
            self.target
                .FillRoundedRectangle(&rounded(r, radius), self.color(color))
        };
    }

    fn line(&self, from: (f32, f32), to: (f32, f32), color: D2D1_COLOR_F, width: f32) {
        unsafe {
            self.target.DrawLine(
                point(from.0, from.1),
                point(to.0, to.1),
                self.color(color),
                width,
                &self.round,
            )
        };
    }

    fn circle(&self, x: f32, y: f32, radius: f32, color: D2D1_COLOR_F, stroke: f32) {
        let ellipse = D2D1_ELLIPSE {
            point: point(x, y),
            radiusX: radius,
            radiusY: radius,
        };
        unsafe {
            if stroke > 0.0 {
                self.target
                    .DrawEllipse(&ellipse, self.color(color), stroke, None);
            } else {
                self.target.FillEllipse(&ellipse, self.color(color));
            }
        }
    }

    fn text(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        r: Rect,
        color: D2D1_COLOR_F,
        align: Align,
    ) {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let _ = format.SetTextAlignment(if align == Align::Center {
                DWRITE_TEXT_ALIGNMENT_CENTER
            } else {
                DWRITE_TEXT_ALIGNMENT_LEADING
            });
            self.target.DrawText(
                &utf16,
                format,
                &rect(r),
                self.color(color),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn text_width(&self, text: &str, format: &IDWriteTextFormat) -> f32 {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            let Ok(layout) = self
                .fonts
                .dwrite
                .CreateTextLayout(&utf16, format, 4000.0, 30.0)
            else {
                return 0.0;
            };
            let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = layout.GetMetrics(&mut metrics);
        }
        metrics.widthIncludingTrailingWhitespace
    }

    fn clip(&self, r: Rect) {
        unsafe {
            self.target
                .PushAxisAlignedClip(&rect(r), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
        };
    }

    fn unclip(&self) {
        unsafe { self.target.PopAxisAlignedClip() };
    }

    /// Draws a bitmap centred on a point. At rest (its own size) it is snapped
    /// to whole pixels; while moving in size it is not, which would jitter.
    fn blit(&self, bitmap: &ID2D1Bitmap, x: f32, y: f32, size: f32, grow: f32, opacity: f32) {
        let mut side = (size * self.scale).round() / self.scale * grow;
        let (mut left, mut top) = (x - side / 2.0, y - side / 2.0);
        if (grow - 1.0).abs() < 0.002 {
            let snap = |v: f32| (v * self.scale).round() / self.scale;
            (left, top, side) = (snap(left), snap(top), snap(side));
        }
        let to = D2D_RECT_F {
            left,
            top,
            right: left + side,
            bottom: top + side,
        };
        unsafe {
            self.target.DrawBitmap(
                bitmap,
                Some(&to),
                opacity.clamp(0.0, 1.0),
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            )
        };
    }

    /// `grey` gives the range the picture's luminance is squeezed into.
    fn load(&self, png: &[u8], size: f32, grey: Option<(u32, u32)>) -> Result<ID2D1Bitmap> {
        let side = (size * self.scale).round().max(1.0) as u32;
        let mut pixels = self.wic.decode(png, side, side)?;
        if let Some((dark, light)) = grey {
            for p in pixels.as_chunks_mut::<4>().0 {
                let l = (u32::from(p[0]) * 29 + u32::from(p[1]) * 150 + u32::from(p[2]) * 77) >> 8;
                // The pixels are premultiplied by their alpha.
                let alpha = u32::from(p[3]);
                let l = (dark * alpha + (light - dark) * l) / 255;
                p[..3].fill(l as u8);
            }
        }
        gfx::bitmap(&self.target, &pixels, side, side, self.scale)
    }

    fn emoji(&mut self, index: u16, tone: u8, at: (f32, f32), grow: f32, opacity: f32) {
        if !self.cells.contains_key(&(index, tone)) {
            if self.cells.len() >= CACHE_LIMIT {
                self.cells.clear();
            }
            let emoji = &EMOJIS[index as usize];
            let location = match (emoji.tones, tone) {
                (Some(t), 1..=5) => TONES[t as usize][tone as usize - 1].image,
                _ => emoji.image,
            };
            if let Ok(bitmap) = self.load(image(location), EMOJI_SIZE, None) {
                self.cells.insert((index, tone), bitmap);
            }
        }
        if let Some(bitmap) = self.cells.get(&(index, tone)) {
            self.blit(bitmap, at.0, at.1, EMOJI_SIZE, grow, opacity);
        }
    }

    /// Centres a symbol's glyph in `cell`, shrinking or re-centring glyphs
    /// whose ink would leave it.
    fn symbol(&self, c: char, category: u8, cell: Rect, size: f32, color: D2D1_COLOR_F) {
        let Some(glyph) = self.fonts.glyph(c, category) else {
            return;
        };
        let ink = self.fonts.ink(glyph);
        let (width, height) = (ink.right - ink.left, ink.bottom - ink.top);
        let room = (cell.w - 6.0, cell.h - 8.0);
        let em = size
            .min(room.0 / width.max(0.01))
            .min(room.1 / height.max(0.01));
        let (cx, cy) = cell.centre();
        let x = cx - (ink.left + ink.right) / 2.0 * em;
        // A common baseline keeps commas low and quotes high; only glyphs that
        // would stick out are centred on their ink.
        let mut baseline = cy + 0.35 * em;
        if baseline + ink.top * em < cell.y + 3.0
            || baseline + ink.bottom * em > cell.bottom() - 3.0
        {
            baseline = cy - (ink.top + ink.bottom) / 2.0 * em;
        }
        let brush = self.color(color);
        self.fonts.with_run(glyph, em, |run| unsafe {
            self.target.DrawGlyphRun(
                point(x, baseline),
                run,
                brush,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        });
    }

    fn search_field(&self, model: &Model, theme: &Theme, caret: bool) {
        let (x, y) = (SEARCH.x + 18.0, SEARCH.y + SEARCH.h / 2.0 - 1.0);
        self.circle(x, y, 5.0, theme.secondary, 1.6);
        self.line((x + 3.7, y + 3.7), (x + 6.8, y + 6.8), theme.secondary, 1.6);

        let area = Rect::new(SEARCH.x + 32.0, SEARCH.y, SEARCH.w - 42.0, SEARCH.h);
        self.clip(area);
        let typed = self.text_width(&model.query, &self.formats.search);
        // Long queries scroll so that the end stays visible.
        let shift = (typed + 2.0 - area.w).max(0.0);
        if model.query.is_empty() {
            let hint = Rect::new(area.x + 3.0, area.y, area.w, area.h);
            self.text(
                "Search symbols and emoji",
                &self.formats.search,
                hint,
                theme.secondary,
                Align::Left,
            );
        } else {
            let whole = Rect::new(area.x - shift, area.y, typed + 40.0, area.h);
            self.text(
                &model.query,
                &self.formats.search,
                whole,
                theme.text,
                Align::Left,
            );
        }
        if caret {
            let x = area.x + typed - shift + 1.0;
            self.line(
                (x, area.y + 8.0),
                (x, area.bottom() - 8.0),
                theme.accent,
                1.6,
            );
        }
        self.unclip();
    }

    fn segmented(&self, model: &Model, theme: &Theme) {
        for (i, view) in View::ALL.into_iter().enumerate() {
            let format = if model.view == view {
                &self.formats.strong
            } else {
                &self.formats.label
            };
            self.text(view.label(), format, segment(i), theme.text, Align::Center);
        }
    }

    /// A pencil, on the button that opens the drawing card.
    fn pencil(&self, model: &Model, theme: &Theme, shown: f32) {
        if shown <= 0.01 {
            return;
        }
        let (cx, cy) = PENCIL.centre();
        let color = if model.card {
            D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }
        } else {
            theme.text
        };
        let color = faded(color, shown);
        // Along the diagonal: u runs from the tip to the end, v across.
        let at = |u: f32, v: f32| {
            let k = std::f32::consts::FRAC_1_SQRT_2 * shown;
            (cx + (u + v) * k, cy + (v - u) * k)
        };
        for (a, b) in [
            ((-7.0, 0.0), (-3.5, -2.4)),
            ((-7.0, 0.0), (-3.5, 2.4)),
            ((-3.5, -2.4), (6.5, -2.4)),
            ((-3.5, 2.4), (6.5, 2.4)),
            ((6.5, -2.4), (6.5, 2.4)),
            ((-3.5, -2.4), (-3.5, 2.4)),
            ((3.6, -2.4), (3.6, 2.4)),
        ] {
            self.line(at(a.0, a.1), at(b.0, b.1), color, 1.2);
        }
    }

    fn grid(&mut self, model: &Model, theme: &Theme, moment: &Moment) {
        let grid = model.visual_grid();
        // The clip is where the shader has already faded the content away.
        self.clip(grid);
        let appear = moment.appear;
        let mut order = 0;
        for row in model.visible_rows(grid.h + CELL_H / 2.0) {
            let mut top = grid.y + row.y - model.scroll;
            top -= model.peek(top, moment.card);
            match row.kind {
                RowKind::Header(title) => {
                    let p = rise(appear, 24.0);
                    let r = Rect::new(GRID_LEFT + 6.0, top + 3.0, grid.w - 30.0, HEADER_H - 4.0);
                    let color = faded(theme.text, p);
                    self.text(title, &self.formats.header, r, color, Align::Left);
                }
                RowKind::Cells { start, len } => {
                    for i in start..start + len {
                        let mut cell =
                            Rect::new(GRID_LEFT + (i - start) as f32 * CELL_W, top, CELL_W, CELL_H);
                        let delay = order.min(STAGGERED) as f32 * STAGGER;
                        order += 1;
                        let p = if appear >= APPEAR_SECONDS {
                            1.0
                        } else {
                            rise(appear - delay, 26.0)
                        };
                        let opacity = p;
                        if opacity <= 0.001 {
                            continue;
                        }
                        cell.y += (1.0 - p) * 7.0;
                        let mut grow = 0.84 + 0.16 * p;
                        if let Some((at, by)) = moment.cell {
                            if at == i {
                                grow *= by;
                            }
                        }
                        let item = model.items[i];
                        self.item(item, model.tone(item), cell, grow, opacity, theme);
                        // A small corner mark tells that there are skin tones.
                        if item.has_tones() && (i == model.selected || model.hover == Some(i)) {
                            let (x, y) = (cell.x + cell.w - 7.0, cell.y + cell.h - 7.0);
                            self.circle(x, y, 1.8, faded(theme.secondary, opacity), 0.0);
                        }
                    }
                }
            }
        }
        self.unclip();
        if model.items.is_empty() && model.searching() {
            let color = faded(theme.secondary, rise(appear, 24.0));
            self.text(
                "No results",
                &self.formats.label,
                model.grid(),
                color,
                Align::Center,
            );
        }
        if let Some(thumb) = model.scrollbar() {
            if moment.scrollbar > 0.01 {
                self.fill(thumb, 1.5, faded(theme.scrollbar, moment.scrollbar));
            }
        }
    }

    fn item(&mut self, item: Item, tone: u8, cell: Rect, grow: f32, opacity: f32, theme: &Theme) {
        match item {
            Item::Emoji(i) => self.emoji(i, tone, cell.centre(), grow, opacity),
            Item::Symbol(i) => {
                let s = &SYMBOLS[i as usize];
                let color = faded(theme.text, opacity);
                self.symbol(
                    s.char(),
                    s.category,
                    cell.scaled(grow),
                    SYMBOL_EM * grow,
                    color,
                );
            }
        }
    }

    fn category_bar(&mut self, model: &Model, theme: &Theme) {
        // Search results belong to no category.
        let active = if model.searching() {
            CATEGORIES
        } else {
            model.active_category()
        };
        for i in 0..CATEGORIES {
            let r = category(i);
            let (x, y) = r.centre();
            if model.view == View::Emoji {
                // Light icons on dark glass and dark ones on light glass.
                let range = Some(if theme.dark { (130, 255) } else { (0, 180) });
                let key = (i, theme.dark);
                if !self.icons.contains_key(&key) {
                    let wanted = GROUP_ICONS[i.min(EMOJI_GROUPS.len() - 1)];
                    if let Some(emoji) = EMOJIS.iter().find(|e| e.text == wanted) {
                        if let Ok(bitmap) = self.load(image(emoji.image), ICON_SIZE, range) {
                            self.icons.insert(key, bitmap);
                        }
                    }
                }
                if let Some(bitmap) = self.icons.get(&key) {
                    let opacity = if i == active { 0.95 } else { 0.56 };
                    self.blit(bitmap, x, y, ICON_SIZE, 1.0, opacity);
                }
            } else {
                let color = if i == active {
                    theme.text
                } else {
                    theme.secondary
                };
                let c = CATEGORY_ICONS[i.min(CATEGORY_ICONS.len() - 1)];
                let category = SYMBOLS
                    .iter()
                    .find(|s| s.char() == c)
                    .map_or(0, |s| s.category);
                let cell = Rect::new(r.x, y - 15.0, r.w, 30.0);
                self.symbol(c, category, cell, CATEGORY_EM, color);
            }
        }
    }

    fn name(&self, model: &Model, theme: &Theme, align: Align) {
        if let Some(item) = model.named() {
            let line = model.name_line();
            self.text(
                item.name(self.language),
                &self.formats.name,
                line,
                theme.secondary,
                align,
            );
        }
    }

    /// The content layer, into a target on which drawing has begun.
    pub fn content(&mut self, model: &Model, theme: &Theme, moment: &Moment) {
        self.search_field(model, theme, moment.caret);
        self.segmented(model, theme);
        self.pencil(model, theme, moment.pencil);
        self.grid(model, theme, moment);
        self.category_bar(model, theme);
        if !model.card {
            self.name(model, theme, Align::Center);
        }
    }

    /// What is on the drawing card, `down` pixels below its resting place.
    pub fn card(&self, model: &Model, theme: &Theme, down: f32) {
        unsafe {
            self.target.SetTransform(&Matrix3x2::translation(0.0, down));
        }
        self.fill(CANVAS, CANVAS_RADIUS, theme.surface);
        let (_, cy) = CANVAS.centre();
        if model.strokes.is_empty() {
            let hint = Rect::new(CANVAS.x, cy - 10.0, CANVAS.w, 20.0);
            self.text(
                "Draw a symbol",
                &self.formats.label,
                hint,
                theme.secondary,
                Align::Center,
            );
        }
        self.clip(CANVAS);
        let ink = D2D1_COLOR_F {
            a: 1.0,
            ..theme.text
        };
        for stroke in &model.strokes {
            let at = |p: (f32, f32)| (CANVAS.x + p.0, CANVAS.y + p.1);
            if let [only] = stroke.as_slice() {
                let (x, y) = at(*only);
                self.circle(x, y, 1.6, ink, 0.0);
            }
            for pair in stroke.windows(2) {
                self.line(at(pair[0]), at(pair[1]), ink, 3.0);
            }
        }
        self.unclip();
        for (r, label) in [(UNDO, "Undo"), (CLEAR, "Clear")] {
            self.fill(r, r.h / 2.0, theme.surface);
            let color = if model.strokes.is_empty() {
                theme.secondary
            } else {
                theme.text
            };
            self.text(label, &self.formats.label, r, color, Align::Center);
        }
        if model.card {
            self.name(model, theme, Align::Left);
        }
        unsafe { self.target.SetTransform(&Matrix3x2::identity()) };
    }

    /// The emoji of the tone picker, grown and faded as the picker is, about
    /// `origin`. `highlight` is where the highlight is, in cells.
    pub fn picker(
        &mut self,
        picker: &Picker,
        theme: &Theme,
        highlight: f32,
        origin: (f32, f32),
        grow: f32,
        opacity: f32,
    ) {
        unsafe {
            self.target.SetTransform(&Matrix3x2 {
                M11: grow,
                M12: 0.0,
                M21: 0.0,
                M22: grow,
                M31: origin.0 * (1.0 - grow),
                M32: origin.1 * (1.0 - grow),
            });
        }
        let r = picker.rect;
        let mark = Rect::new(
            r.x + 4.0 + highlight * TONE_CELL,
            r.y + 4.0,
            TONE_CELL,
            TONE_CELL,
        )
        .inset(1.0);
        self.fill(mark, mark.h / 2.0, faded(theme.accent, 0.20 * opacity));
        for tone in 0..6 {
            let x = r.x + 4.0 + (tone as f32 + 0.5) * TONE_CELL;
            let y = r.y + 4.0 + TONE_CELL / 2.0;
            let grow = 1.0 + 0.14 * (1.0 - (highlight - tone as f32).abs()).max(0.0);
            self.emoji(picker.emoji, tone as u8, (x, y), grow, opacity);
        }
        unsafe { self.target.SetTransform(&Matrix3x2::identity()) };
    }
}
