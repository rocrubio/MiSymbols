//! The panel's state and geometry, in device-independent pixels. No Win32 here.

use std::collections::HashMap;

use crate::data::{Item, EMOJIS, EMOJI_GROUPS, SYMBOLS, SYMBOL_CATEGORIES};
use crate::draw::Stroke;
use crate::motion::on_line;
use crate::search::search;

pub const WIDTH: f32 = 300.0;
pub const HEIGHT: f32 = 375.0;
/// Everything is laid out in these units and then shown a little smaller, all
/// in proportion: the panel is 350 logical pixels tall.
pub const ZOOM: f32 = 350.0 / HEIGHT;
/// Corner radius of the panel, and of the drawing card 10 inside it.
pub const RADIUS: f32 = 30.0;
pub const CARD_RADIUS: f32 = 22.0;
pub const CANVAS_RADIUS: f32 = 16.0;
/// Room at both ends of the category bar, beside the first and last button.
const BAR_END: f32 = 6.0;
/// The top of the line naming an item.
pub const NAME_TOP: f32 = BAR.y - 28.0;
/// The room left clear along every side.
const PAD: f32 = 14.0;
pub const COLUMNS: usize = 6;
pub const CELL_W: f32 = (WIDTH - 2.0 * PAD) / COLUMNS as f32;
pub const CELL_H: f32 = 44.0;
/// A section title is a line like any row.
pub const HEADER_H: f32 = CELL_H;
/// The lines the grid shows, in every view; the half one says there is more.
pub const LINES: f32 = 4.5;
/// How far the content of the half line rides up in its row, so that even the
/// low glyphs (commas, periods) show in it. Emoji are centred and need less,
/// which leaves more air under the row above.
const PEEK: f32 = 12.0;
const EMOJI_PEEK: f32 = 8.0;
pub const GRID_LEFT: f32 = PAD;
pub const TONE_CELL: f32 = 40.0;
/// Drawing: the most results listed.
pub const DRAW_RESULTS: usize = 30;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn centre(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn inset(&self, by: f32) -> Self {
        Self::new(
            self.x + by,
            self.y + by,
            self.w - 2.0 * by,
            self.h - 2.0 * by,
        )
    }

    /// Scaled about its centre.
    pub fn scaled(&self, by: f32) -> Self {
        let (x, y) = self.centre();
        Self::new(
            x - self.w * by / 2.0,
            y - self.h * by / 2.0,
            self.w * by,
            self.h * by,
        )
    }
}

pub const SEARCH: Rect = Rect::new(PAD, PAD, WIDTH - 2.0 * PAD, 34.0);
pub const SEGMENTED: Rect = Rect::new(50.0, 58.0, 200.0, 30.0);
/// Shows and hides the drawing card, in the Symbols view.
pub const PENCIL: Rect = Rect::new(256.0, 58.0, 30.0, 30.0);
/// The category bar, floating as far from the bottom as from the sides.
pub const BAR: Rect = Rect::new(PAD, HEIGHT - 48.0, WIDTH - 2.0 * PAD, 36.0);
const GRID_TOP: f32 = 96.0;

/// The drawing card, which slides up over the lower part of the grid.
pub const CARD: Rect = Rect::new(10.0, HEIGHT - 194.0, WIDTH - 20.0, 184.0);
pub const CANVAS: Rect = Rect::new(20.0, CARD.y + 10.0, WIDTH - 40.0, 128.0);
pub const UNDO: Rect = Rect::new(154.0, CARD.y + 148.0, 60.0, 26.0);
pub const CLEAR: Rect = Rect::new(220.0, CARD.y + 148.0, 60.0, 26.0);

/// The Symbols bar has as many buttons as the Emoji one, so some stand for
/// several neighbouring sections: each entry is the first section of a button.
/// In order: punctuation, currency, math, arrows, Greek and Latin letters,
/// numbers and letterlike signs, shapes, stars, and technical, music and boxes.
const SYMBOL_BUTTONS: [usize; 9] = [0, 1, 2, 3, 4, 6, 8, 9, 10];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    Symbols,
    Emoji,
}

impl View {
    pub const ALL: [View; 2] = [View::Symbols, View::Emoji];

    pub fn label(self) -> &'static str {
        match self {
            View::Emoji => "Emoji",
            View::Symbols => "Symbols",
        }
    }

    pub fn index(self) -> usize {
        match self {
            View::Symbols => 0,
            View::Emoji => 1,
        }
    }
}

pub fn segment(i: usize) -> Rect {
    let w = SEGMENTED.w / View::ALL.len() as f32;
    Rect::new(SEGMENTED.x + i as f32 * w, SEGMENTED.y, w, SEGMENTED.h)
}

/// The buttons of either category bar.
pub const CATEGORIES: usize = SYMBOL_BUTTONS.len();

pub fn category(i: usize) -> Rect {
    let w = (BAR.w - 2.0 * BAR_END) / CATEGORIES as f32;
    Rect::new(BAR.x + BAR_END + i as f32 * w, BAR.y, w, BAR.h)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RowKind {
    Header(&'static str),
    /// `len` items starting at `start`.
    Cells {
        start: usize,
        len: usize,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// Top, relative to the start of the content.
    pub y: f32,
    pub kind: RowKind,
}

impl Row {
    pub fn height(&self) -> f32 {
        match self.kind {
            RowKind::Header(_) => HEADER_H,
            RowKind::Cells { .. } => CELL_H,
        }
    }
}

/// The skin-tone picker over one emoji cell.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Popup {
    pub index: usize,
    pub highlighted: usize,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Search,
    Segment(View),
    Pencil,
    Item(usize),
    Category(usize),
    Undo,
    Clear,
    Canvas,
    Scrollbar,
    Tone(usize),
    Nothing,
}

#[derive(Default)]
pub struct Model {
    pub view: View,
    /// The drawing card is open (in the Symbols view).
    pub card: bool,
    pub query: String,
    pub items: Vec<Item>,
    pub rows: Vec<Row>,
    /// Content y of each section, for the category bar.
    pub sections: Vec<f32>,
    pub content_height: f32,
    pub selected: usize,
    pub hover: Option<usize>,
    /// Where the grid is shown now, which the animation moves towards `target`.
    pub scroll: f32,
    pub target: f32,
    /// Changes whenever the grid is rebuilt.
    pub generation: u32,
    /// Emoji index to chosen skin tone (1-5).
    pub tones: HashMap<u16, u8>,
    pub strokes: Vec<Stroke>,
    pub draw_results: Vec<Item>,
    pub popup: Option<Popup>,
}

impl Model {
    pub fn new(view: View, query: &str, tones: HashMap<u16, u8>) -> Self {
        let mut model = Model {
            view,
            query: query.to_string(),
            tones,
            ..Model::default()
        };
        model.refresh();
        model
    }

    pub fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// The grid shows what was drawn instead of the symbol sections.
    pub fn showing_drawn(&self) -> bool {
        self.card && !self.searching() && !self.strokes.is_empty()
    }

    /// The part of the grid that can be used: what lies above the card.
    pub fn grid(&self) -> Rect {
        let bottom = if self.card {
            CARD.y - 2.0
        } else {
            self.visual_grid().bottom()
        };
        Rect::new(0.0, GRID_TOP, WIDTH, bottom - GRID_TOP)
    }

    /// The part of the grid that is drawn: the card covers it, but what is
    /// behind the card still shows through its glass.
    pub fn visual_grid(&self) -> Rect {
        Rect::new(0.0, GRID_TOP, WIDTH, LINES * CELL_H)
    }

    /// How far in from the top and the bottom of the grid the content fades
    /// when it is cut there: at the bottom, the half line.
    pub fn fades(&self) -> (f32, f32) {
        (if self.card { 14.0 } else { 24.0 }, 26.0)
    }

    /// How far up what lies in a row is drawn when the row, its `top` in the
    /// window, is on the half line at the bottom: nothing while the row is
    /// whole, growing smoothly as it goes under. `card` is how far the drawing
    /// card is up: its edge takes over from the grid's own as it slides.
    pub fn peek(&self, top: f32, card: f32) -> f32 {
        let most = match self.view {
            View::Symbols => PEEK,
            View::Emoji => EMOJI_PEEK,
        };
        let at = |bottom: f32| most * ((top + CELL_H - bottom) / (CELL_H / 2.0)).clamp(0.0, 1.0);
        let open = at(self.visual_grid().bottom());
        open + (at(CARD.y - 2.0) - open) * card.clamp(0.0, 1.0)
    }

    /// The soft edges of the grid as they are now, for the shader: where they
    /// lie and how long they are, `[top, bottom, top length, bottom length]`.
    /// A length of zero is no fade: nothing lies beyond that edge. `card` is
    /// how far the drawing card is up.
    pub fn edges(&self, card: f32) -> [f32; 4] {
        let grid = self.visual_grid();
        let card = card.clamp(0.0, 1.0);
        let (top, bottom) = self.fades();
        // Full a few units in, so that nothing is ever cut by a bare edge.
        let ramp = |beyond: f32, full: f32| (beyond * 4.0).clamp(0.0, full);
        // Nothing is cut while a line starts at the very top.
        let into = self.scroll.rem_euclid(CELL_H);
        let sliced = into.min(CELL_H - into).min(self.scroll);
        [
            grid.y,
            grid.bottom() + (CARD.y - 2.0 - grid.bottom()) * card,
            ramp(sliced, top),
            ramp(self.max_scroll() - self.scroll, bottom),
        ]
    }

    /// Where the name of the hovered or selected item goes.
    pub fn name_line(&self) -> Rect {
        if self.card {
            Rect::new(CANVAS.x + 4.0, UNDO.y, UNDO.x - CANVAS.x - 10.0, UNDO.h)
        } else {
            Rect::new(PAD, NAME_TOP, WIDTH - 2.0 * PAD, 22.0)
        }
    }

    /// Rebuilds the grid for the current view and query, from the top.
    pub fn refresh(&mut self) {
        let mut groups: Vec<(Option<&'static str>, Vec<Item>)> = Vec::new();
        if self.searching() {
            // Titled like the other views, so that the row cut by the edge
            // shows as much of itself as theirs does.
            let found = search(&self.query);
            groups.push(((!found.is_empty()).then_some("Results"), found));
        } else if self.showing_drawn() {
            groups.push((None, self.draw_results.clone()));
        } else {
            match self.view {
                View::Emoji => {
                    for (g, name) in EMOJI_GROUPS.iter().enumerate() {
                        let items = EMOJIS
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| usize::from(e.group) == g)
                            .map(|(i, _)| Item::Emoji(i as u16));
                        groups.push((Some(*name), items.collect()));
                    }
                }
                View::Symbols => {
                    for (c, name) in SYMBOL_CATEGORIES.iter().enumerate() {
                        let items = SYMBOLS
                            .iter()
                            .enumerate()
                            .filter(|(_, s)| usize::from(s.category) == c)
                            .map(|(i, _)| Item::Symbol(i as u16));
                        groups.push((Some(*name), items.collect()));
                    }
                }
            }
        }
        self.items.clear();
        self.rows.clear();
        self.sections.clear();
        let mut y = 0.0;
        for (title, items) in groups {
            self.sections.push(y);
            // Under the drawing card there is room for one row: no header
            // takes it.
            if let Some(title) = title.filter(|_| !self.card) {
                let kind = RowKind::Header(title);
                self.rows.push(Row { y, kind });
                y += HEADER_H;
            }
            for chunk in items.chunks(COLUMNS) {
                let kind = RowKind::Cells {
                    start: self.items.len(),
                    len: chunk.len(),
                };
                self.rows.push(Row { y, kind });
                self.items.extend_from_slice(chunk);
                y += CELL_H;
            }
        }
        self.content_height = y;
        self.generation = self.generation.wrapping_add(1);
        (self.selected, self.hover, self.popup) = (0, None, None);
        (self.scroll, self.target) = (0.0, 0.0);
    }

    pub fn set_view(&mut self, view: View) {
        self.view = view;
        self.card = false;
        self.strokes.clear();
        self.draw_results.clear();
        self.refresh();
    }

    pub fn set_query(&mut self, query: String) {
        self.query = query;
        self.refresh();
    }

    /// Opens or closes the drawing card (Symbols only). A fresh card has no
    /// strokes.
    pub fn set_card(&mut self, open: bool) {
        let open = open && self.view == View::Symbols;
        if open == self.card {
            return;
        }
        self.card = open;
        self.popup = None;
        // Only a new card is cleared: a closing one keeps its drawing while it
        // slides away.
        if open {
            self.strokes.clear();
            self.draw_results.clear();
        }
        self.refresh();
    }

    pub fn tone(&self, item: Item) -> u8 {
        match item {
            Item::Emoji(i) => self.tones.get(&i).copied().unwrap_or(0),
            Item::Symbol(_) => 0,
        }
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height - self.grid().h).max(0.0)
    }

    /// The resting place nearest to `y`: a whole line, or the end.
    pub fn snapped(&self, y: f32) -> f32 {
        on_line(y, CELL_H, self.max_scroll())
    }

    /// Sets where smooth scrolling is heading.
    pub fn scroll_to(&mut self, y: f32) {
        self.target = y.clamp(0.0, self.max_scroll());
        self.popup = None;
    }

    /// Ends the scrolling animation at once.
    #[cfg(test)]
    pub fn settle(&mut self) {
        self.scroll = self.target;
    }

    fn row_of(&self, index: usize) -> Option<usize> {
        self.rows.iter().position(|r| {
            matches!(r.kind, RowKind::Cells { start, len } if index >= start && index < start + len)
        })
    }

    /// A cell relative to the start of the content.
    pub fn content_cell(&self, index: usize) -> Option<Rect> {
        let row = self.rows[self.row_of(index)?];
        let RowKind::Cells { start, .. } = row.kind else {
            return None;
        };
        Some(Rect::new(
            GRID_LEFT + (index - start) as f32 * CELL_W,
            row.y,
            CELL_W,
            CELL_H,
        ))
    }

    /// The window rectangle of a cell, which may be scrolled out of view.
    pub fn cell(&self, index: usize) -> Option<Rect> {
        let mut cell = self.content_cell(index)?;
        cell.y += self.grid().y - self.scroll;
        Some(cell)
    }

    /// The rows intersecting a view `height` tall at the current position: the
    /// only ones drawn.
    pub fn visible_rows(&self, height: f32) -> &[Row] {
        let top = self.scroll;
        let bottom = top + height;
        let first = self.rows.partition_point(|r| r.y + r.height() <= top);
        let last = self.rows.partition_point(|r| r.y < bottom);
        &self.rows[first..last.max(first)]
    }

    pub fn item_at(&self, x: f32, y: f32) -> Option<usize> {
        let grid = self.grid();
        if !grid.contains(x, y) || x < GRID_LEFT {
            return None;
        }
        let column = ((x - GRID_LEFT) / CELL_W) as usize;
        // As drawn: a row on the half line rides up over the one above it, so
        // the lower rows are asked first.
        let card = f32::from(u8::from(self.card));
        let rows = self.visible_rows(grid.h + PEEK);
        rows.iter().rev().find_map(|r| match r.kind {
            RowKind::Cells { start, len } => {
                let top = grid.y + r.y - self.scroll;
                let top = top - self.peek(top, card);
                (y >= top && y < top + CELL_H && column < len).then_some(start + column)
            }
            _ => None,
        })
    }

    /// Arrow keys: by one item, or to the same column of the next row.
    pub fn move_selection(&mut self, dx: isize, dy: isize) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() - 1;
        if dx != 0 {
            self.selected = self.selected.saturating_add_signed(dx).min(last);
        }
        if dy != 0 {
            let cells: Vec<(usize, usize)> = self
                .rows
                .iter()
                .filter_map(|r| match r.kind {
                    RowKind::Cells { start, len } => Some((start, len)),
                    RowKind::Header(_) => None,
                })
                .collect();
            let row = cells.partition_point(|&(start, _)| start <= self.selected) - 1;
            let column = self.selected - cells[row].0;
            let next = row.saturating_add_signed(dy).min(cells.len() - 1);
            self.selected = cells[next].0 + column.min(cells[next].1 - 1);
        }
        self.hover = None;
        self.reveal(self.selected);
    }

    /// Scrolls just enough whole lines to show a cell (and the title above the
    /// first row) clear of the half line.
    fn reveal(&mut self, index: usize) {
        let Some(row) = self.row_of(index).map(|r| self.rows[r]) else {
            return;
        };
        let full = (self.grid().h / CELL_H).floor() * CELL_H;
        let top = if index < COLUMNS { 0.0 } else { row.y };
        if top < self.target {
            self.target = top;
        } else if row.y + CELL_H > self.target + full {
            self.target = row.y + CELL_H - full;
        }
        self.target = self.target.clamp(0.0, self.max_scroll());
    }

    pub fn category_count(&self) -> usize {
        match self.view {
            View::Emoji => EMOJI_GROUPS.len(),
            View::Symbols => SYMBOL_BUTTONS.len(),
        }
    }

    /// The first section a category button stands for.
    fn section_of(&self, button: usize) -> usize {
        match self.view {
            View::Symbols => SYMBOL_BUTTONS[button.min(SYMBOL_BUTTONS.len() - 1)],
            View::Emoji => button,
        }
    }

    /// The button of the section at the top of the grid.
    pub fn active_category(&self) -> usize {
        let section = self.top_section();
        (0..self.category_count())
            .rev()
            .find(|&i| self.section_of(i) <= section)
            .unwrap_or(0)
    }

    fn top_section(&self) -> usize {
        // Where it is heading, so that a jump does not light up every button on
        // the way.
        let at = self.target;
        let at_end = self.max_scroll() > 0.0 && at >= self.max_scroll() - 1.0;
        if at_end {
            return self.sections.len().saturating_sub(1);
        }
        self.sections
            .partition_point(|&y| y <= at + 1.0)
            .saturating_sub(1)
    }

    /// Also from search results, which it leaves.
    pub fn jump_to_category(&mut self, i: usize) {
        let searched = self.searching();
        if searched {
            self.set_query(String::new());
        }
        if let Some(&y) = self.sections.get(self.section_of(i)) {
            self.scroll_to(y);
            // A grid just rebuilt is there already: no trip from the top.
            if searched {
                self.scroll = self.target;
            }
            if let Some(start) = self.rows.iter().find_map(|r| match r.kind {
                RowKind::Cells { start, .. } if r.y >= y => Some(start),
                _ => None,
            }) {
                self.selected = start;
                self.hover = None;
            }
        }
    }

    pub fn scrollbar(&self) -> Option<Rect> {
        let grid = self.grid();
        let max = self.max_scroll();
        if max <= 0.0 {
            return None;
        }
        let mut length = (grid.h * grid.h / self.content_height).max(24.0);
        // Squeezed while pulled past an end.
        let past = (-self.scroll).max(self.scroll - max).max(0.0);
        length = (length - past).max(10.0);
        let y = grid.y + (grid.h - length) * (self.scroll / max).clamp(0.0, 1.0);
        Some(Rect::new(WIDTH - 6.0, y, 3.0, length))
    }

    /// Scroll position that puts the scrollbar thumb's centre at `y`.
    pub fn drag_scrollbar(&mut self, y: f32) {
        let grid = self.grid();
        if let Some(thumb) = self.scrollbar() {
            let f = (y - grid.y - thumb.h / 2.0) / (grid.h - thumb.h).max(1.0);
            self.scroll_to(self.snapped(f.clamp(0.0, 1.0) * self.max_scroll()));
            self.scroll = self.target;
        }
    }

    /// Opens the tone picker if the item has tones.
    pub fn open_popup(&mut self, index: usize) -> bool {
        let Some(&item) = self.items.get(index) else {
            return false;
        };
        if !item.has_tones() {
            return false;
        }
        self.popup = Some(Popup {
            index,
            highlighted: usize::from(self.tone(item)),
        });
        self.selected = index;
        true
    }

    /// The picker: above its cell, or below when there is no room.
    pub fn popup_rect(&self) -> Option<Rect> {
        let cell = self.cell(self.popup?.index)?;
        let (w, h) = (6.0 * TONE_CELL + 8.0, TONE_CELL + 8.0);
        let x = (cell.x + cell.w / 2.0 - w / 2.0).clamp(8.0, WIDTH - w - 8.0);
        let above = cell.y - h - 2.0;
        let y = if above >= 44.0 {
            above
        } else {
            cell.bottom() + 2.0
        };
        Some(Rect::new(x, y, w, h))
    }

    pub fn tone_cell(&self, tone: usize) -> Option<Rect> {
        let popup = self.popup_rect()?;
        Some(Rect::new(
            popup.x + 4.0 + tone as f32 * TONE_CELL,
            popup.y + 4.0,
            TONE_CELL,
            TONE_CELL,
        ))
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if let Some(popup) = self.popup_rect() {
            if popup.contains(x, y) {
                return (0..6)
                    .find(|&t| self.tone_cell(t).is_some_and(|c| c.contains(x, y)))
                    .map_or(Hit::Nothing, Hit::Tone);
            }
        }
        if self.card && CARD.contains(x, y) {
            return if CANVAS.contains(x, y) {
                Hit::Canvas
            } else if UNDO.contains(x, y) {
                Hit::Undo
            } else if CLEAR.contains(x, y) {
                Hit::Clear
            } else {
                Hit::Nothing
            };
        }
        if SEARCH.contains(x, y) {
            return Hit::Search;
        }
        if self.view == View::Symbols && PENCIL.contains(x, y) {
            return Hit::Pencil;
        }
        if let Some(i) = (0..View::ALL.len()).find(|&i| segment(i).contains(x, y)) {
            return Hit::Segment(View::ALL[i]);
        }
        if let Some(i) = (0..self.category_count()).find(|&i| category(i).contains(x, y)) {
            return Hit::Category(i);
        }
        if self.scrollbar().is_some() && x >= WIDTH - 10.0 && self.grid().contains(x, y) {
            return Hit::Scrollbar;
        }
        self.item_at(x, y).map_or(Hit::Nothing, Hit::Item)
    }

    /// Replaces the recognition results without disturbing anything else.
    pub fn set_draw_results(&mut self, results: Vec<Item>) {
        self.draw_results = results;
        if self.card && !self.searching() {
            self.refresh();
        }
    }

    /// The item whose name is shown.
    pub fn named(&self) -> Option<Item> {
        self.items.get(self.hover.unwrap_or(self.selected)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(view: View, query: &str) -> Model {
        Model::new(view, query, HashMap::new())
    }

    #[test]
    fn layout_follows_the_view_and_query() {
        let m = model(View::Emoji, "");
        assert_eq!(m.category_count(), 9);
        assert!(matches!(m.rows[0].kind, RowKind::Header(_)));
        assert_eq!(m.items.len(), EMOJIS.len());
        let m = model(View::Symbols, "");
        assert_eq!(m.category_count(), 9);
        // Every button is a comfortable target.
        assert!(category(0).w >= 28.0 && category(0).h >= 34.0);
        // The first and last bubble sit well inside the bar.
        assert!(category(0).centre().0 - 15.0 - BAR.x >= 5.0);
        let last = category(CATEGORIES - 1).centre().0;
        assert!(BAR.x + BAR.w - last - 15.0 >= 5.0);
        assert_eq!(m.items.len(), SYMBOLS.len());
        let m = model(View::Symbols, "ohm");
        assert!(!m.items.is_empty());
        assert_eq!(m.category_count(), 9);
    }

    #[test]
    fn everything_fits_inside_the_panel() {
        let panel = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let inside =
            |r: Rect| panel.contains(r.x, r.y) && r.x + r.w <= WIDTH && r.bottom() <= HEIGHT;
        for r in [SEARCH, SEGMENTED, PENCIL, BAR, CARD, CANVAS, UNDO, CLEAR] {
            assert!(inside(r), "{r:?}");
        }
        const { assert!(SEGMENTED.x + SEGMENTED.w < PENCIL.x) };
        assert_eq!(GRID_LEFT, BAR.x);
    }

    #[test]
    fn the_card_opens_over_the_symbols_and_shows_what_was_drawn() {
        let mut m = model(View::Emoji, "");
        m.set_card(true);
        assert!(!m.card, "there is no card in the Emoji view");
        assert_eq!(View::ALL[0], View::Symbols, "symbols are the main use");
        m.set_view(View::Symbols);
        let tall = m.grid().h;
        m.set_card(true);
        assert!(m.card && m.grid().h < tall && m.grid().bottom() <= CARD.y);
        assert_eq!(m.visual_grid().h, tall);
        assert_eq!(m.hit(CANVAS.x + 5.0, CANVAS.y + 5.0), Hit::Canvas);
        assert_eq!(m.hit(UNDO.x + 5.0, UNDO.y + 5.0), Hit::Undo);
        // Without strokes the symbols can still be browsed above the card.
        assert_eq!(m.items.len(), SYMBOLS.len());
        m.strokes.push(vec![(1.0, 1.0)]);
        m.set_draw_results(vec![Item::Symbol(3), Item::Symbol(4)]);
        assert_eq!(m.items, [Item::Symbol(3), Item::Symbol(4)]);
        m.set_card(false);
        assert_eq!(m.items.len(), SYMBOLS.len());
        m.set_card(true);
        assert!(m.strokes.is_empty() && m.items.len() == SYMBOLS.len());
        m.set_card(true);
        m.set_view(View::Emoji);
        assert!(!m.card);
    }

    #[test]
    fn only_visible_rows_are_listed() {
        let mut m = model(View::Emoji, "");
        let h = m.grid().h;
        assert!(m.visible_rows(h).len() <= 7);
        m.scroll_to(5000.0);
        m.settle();
        assert!(m.visible_rows(h).len() <= 7);
        assert!(m.visible_rows(h)[0].y >= 4900.0);
    }

    #[test]
    fn arrows_move_between_rows_and_stay_visible() {
        let mut m = model(View::Emoji, "");
        m.move_selection(1, 0);
        m.move_selection(0, 1);
        assert_eq!(m.selected, 1 + COLUMNS);
        m.move_selection(0, 20);
        m.settle();
        let cell = m.cell(m.selected).unwrap();
        assert!(cell.y >= m.grid().y && cell.bottom() <= m.grid().bottom() + 0.1);
        m.move_selection(0, -100);
        m.settle();
        assert_eq!((m.selected, m.scroll), (1, 0.0));
        m.move_selection(-5, 0);
        assert_eq!(m.selected, 0);
    }

    #[test]
    fn every_view_shows_four_and_a_half_lines() {
        assert_eq!((HEIGHT * ZOOM).round(), 350.0);
        assert_eq!((WIDTH * ZOOM).round(), 280.0);
        let views = [
            model(View::Symbols, ""),
            model(View::Emoji, ""),
            model(View::Symbols, "arrow"),
            model(View::Emoji, "face"),
        ];
        for m in views {
            assert_eq!(m.grid().h, 4.5 * CELL_H);
            assert!(m.grid().bottom() < NAME_TOP && m.name_line().bottom() < BAR.y);
            assert_eq!(m.category_count(), 9);
            // A title is the first line, then rows: all of one height.
            assert!(matches!(m.rows[0].kind, RowKind::Header(_)));
            for (line, row) in m.rows.iter().enumerate() {
                assert_eq!((row.y, row.height()), (line as f32 * CELL_H, CELL_H));
            }
        }
        let m = model(View::Symbols, "arrow");
        assert!(matches!(m.rows[0].kind, RowKind::Header("Results")));
        assert!(model(View::Symbols, "qqqqzz").rows.is_empty());
    }

    #[test]
    fn a_category_jump_puts_its_title_on_the_first_line() {
        for (view, query) in [
            (View::Symbols, ""),
            (View::Emoji, ""),
            (View::Symbols, "arrow"),
        ] {
            let mut m = model(view, query);
            for button in 0..9 {
                m.jump_to_category(button);
                assert!(!m.searching());
                m.settle();
                let title = m.sections[m.section_of(button)];
                assert_eq!(m.scroll, title.min(m.max_scroll()), "{button}");
                assert_eq!(m.snapped(m.scroll), m.scroll);
                // Nothing is cut at the top, so nothing fades there.
                if m.scroll < m.max_scroll() {
                    assert_eq!(m.edges(0.0)[2], 0.0);
                }
            }
        }
    }

    #[test]
    fn the_half_line_rides_up_into_view() {
        let m = model(View::Symbols, "");
        let grid = m.grid();
        assert_eq!(m.peek(grid.y + 3.0 * CELL_H, 0.0), 0.0);
        assert_eq!(m.peek(grid.y + 4.0 * CELL_H, 0.0), PEEK);
        assert_eq!(
            m.peek(grid.y + 3.5 * CELL_H + CELL_H / 4.0, 0.0),
            PEEK / 2.0
        );
    }

    #[test]
    fn the_half_line_is_hit_where_it_is_drawn() {
        for (view, lift) in [(View::Symbols, PEEK), (View::Emoji, EMOJI_PEEK)] {
            let m = model(view, "");
            let top = m.grid().y + 4.0 * CELL_H;
            let x = GRID_LEFT + CELL_W / 2.0;
            let half = m.item_at(x, top + 1.0).unwrap();
            assert_eq!(m.item_at(x, top - lift + 0.1), Some(half));
            assert_ne!(m.item_at(x, top - lift - 0.1), Some(half));
        }
    }

    #[test]
    fn the_card_moves_the_half_line_smoothly() {
        let m = model(View::Symbols, "");
        for row in 0..5 {
            let top = m.grid().y + row as f32 * CELL_H;
            let mut last = m.peek(top, 0.0);
            for step in 1..=20 {
                let now = m.peek(top, step as f32 / 20.0);
                assert!((now - last).abs() <= PEEK / 20.0 + 0.001, "{row} {step}");
                last = now;
            }
        }
    }

    #[test]
    fn edges_fade_only_where_there_is_more() {
        let mut m = model(View::Symbols, "");
        let (above, below) = m.fades();
        let grid = m.grid();
        assert_eq!(m.edges(0.0), [grid.y, grid.bottom(), 0.0, below]);
        // Lines start at the top: nothing is cut there.
        m.scroll = 3.0 * CELL_H;
        assert_eq!(m.edges(0.0), [grid.y, grid.bottom(), 0.0, below]);
        m.scroll = 100.5;
        assert_eq!(m.edges(0.0), [grid.y, grid.bottom(), above, below]);
        m.scroll = m.max_scroll();
        assert_eq!(m.edges(0.0), [grid.y, grid.bottom(), above, 0.0]);
        // The same with the card up: the last row is not left half faded.
        m.set_card(true);
        m.scroll = m.max_scroll();
        assert_eq!(m.edges(1.0)[3], 0.0);
        m.set_card(false);
        // The card takes the bottom edge with it as it rises.
        m.scroll = 0.0;
        m.set_card(true);
        assert_eq!(m.edges(1.0)[1], CARD.y - 2.0);
    }

    #[test]
    fn keys_keep_the_selection_clear_of_the_fades() {
        for card in [false, true] {
            let mut m = model(View::Symbols, "");
            m.set_card(card);
            let check = |m: &mut Model| {
                m.settle();
                let cell = m.cell(m.selected).unwrap();
                let [top, bottom, above, below] = m.edges(f32::from(u8::from(m.card)));
                assert!(cell.y >= top + above - 0.01, "{card} {}", m.selected);
                assert!(
                    cell.bottom() <= bottom - below + 4.01,
                    "{card} {}",
                    m.selected
                );
                assert_eq!(m.snapped(m.scroll), m.scroll, "between lines");
            };
            for _ in 0..40 {
                m.move_selection(0, 1);
                check(&mut m);
            }
            for _ in 0..40 {
                m.move_selection(0, -1);
                check(&mut m);
            }
        }
    }

    #[test]
    fn hit_testing_matches_the_cells() {
        let m = model(View::Emoji, "");
        let cell = m.cell(10).unwrap();
        assert_eq!(m.hit(cell.x + 5.0, cell.y + 5.0), Hit::Item(10));
        assert_eq!(m.hit(segment(1).x + 4.0, 60.0), Hit::Segment(View::Emoji));
        assert_eq!(m.hit(20.0, BAR.y + 10.0), Hit::Category(0));
        assert_ne!(m.hit(PENCIL.x + 5.0, PENCIL.y + 5.0), Hit::Pencil);
        let m = model(View::Symbols, "");
        assert_eq!(m.hit(PENCIL.x + 5.0, PENCIL.y + 5.0), Hit::Pencil);
    }

    #[test]
    fn categories_jump_and_report_the_active_one() {
        let mut m = model(View::Symbols, "");
        for button in 0..m.category_count() {
            m.jump_to_category(button);
            m.settle();
            // The last sections may be too short to reach the top.
            if m.scroll < m.max_scroll() - 1.0 {
                assert_eq!(m.active_category(), button);
            }
        }
        // A section inside a merged button lights that button.
        m.target = m.sections[5] + 2.0;
        assert_eq!(m.active_category(), 4);
    }

    #[test]
    fn tone_popup_only_for_emoji_with_tones_and_stays_inside() {
        let mut m = model(View::Emoji, "thumbs up");
        assert!(m.open_popup(0));
        let r = m.popup_rect().unwrap();
        assert!(r.x >= 0.0 && r.x + r.w <= WIDTH && r.y >= 0.0 && r.bottom() <= HEIGHT);
        let c = m.tone_cell(3).unwrap();
        assert_eq!(m.hit(c.x + 3.0, c.y + 3.0), Hit::Tone(3));
        let mut m = model(View::Symbols, "");
        assert!(!m.open_popup(0));
    }
}
