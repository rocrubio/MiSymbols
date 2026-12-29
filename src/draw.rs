//! Recognition of hand-drawn symbols by image matching.
//!
//! Drawing and glyphs become point clouds normalised to a small grid (keeping
//! the aspect ratio), compared with a two-way chamfer distance. Each glyph gives
//! two clouds, its centre lines and its outline, so that filled shapes such as
//! a black star can be drawn as an outline. Stroke order plays no part.

use crate::data::SYMBOLS;
use crate::fonts::{Fonts, Glyph};

const GRID: usize = 48;
/// Side of the square the longer dimension is scaled to.
const BOX: f32 = 40.0;
/// Em size glyphs are rasterised at.
const EM: f32 = 96.0;
/// Distances are stored in thirds of a cell and capped here.
const FAR: u8 = 36;
const MAX_POINTS: usize = 160;
/// Below this size a drawing also has to sit where the glyph does, which tells
/// a degree sign from a ring operator or a subscript o. The demand fades in
/// down to `TINY`: a symbol drawn a bit small may be anywhere.
const SMALL: f32 = 0.36;
const TINY: f32 = 0.24;
/// Hands draw wider or narrower than fonts: the drawing is also tried
/// stretched sideways by these factors, at a small cost.
const STRETCHES: [f32; 5] = [1.0, 0.8, 1.25, 0.65, 1.5];
/// A pen draws thin lines. Ink thicker than this (in ems) makes a filled or
/// heavy glyph, whose centre lines no longer stand for it: the cost per em
/// over, and its limit. Its outline can still be drawn.
const THIN_INK: f32 = 0.09;
const HEAVY_COST: f32 = 24.0;
const HEAVY_LIMIT: f32 = 3.0;
/// A drawing this much longer than it is broad is a single straight line. Many
/// symbols look like that, so the everyday ones go first: those of these
/// categories (punctuation and math) rather than technical or box drawing ones.
const STRAIGHT: f32 = 0.15;
const EVERYDAY: [u8; 2] = [0, 2];
const RARE_LINE_COST: f32 = 0.5;
/// Among shapes that look alike, ornaments, technical signs and box drawing
/// pieces (these categories) are the less likely intent.
const DECORATIVE: [u8; 3] = [9, 10, 12];
const DECORATIVE_COST: f32 = 0.5;

pub type Stroke = Vec<(f32, f32)>;

struct Cloud {
    points: Vec<u16>,
    distance: Box<[u8]>,
    /// Log aspect ratio of the bounding box.
    aspect: f32,
    /// Longer side relative to the reference size (canvas height or em).
    size: f32,
    /// Height of the centre, 0 at the top of the canvas or line and 1 at the bottom.
    level: f32,
}

/// One glyph shape of a symbol. A symbol has one per font that draws it
/// noticeably differently.
pub struct Template {
    pub symbol: u16,
    lines: Cloud,
    outline: Cloud,
    /// Mean thickness of the ink, in ems.
    weight: f32,
}

/// Normalises poly-lines (in any unit) into a cloud. `None` when empty.
/// `middle` is the `y` of the centre of the canvas or line.
fn cloud(lines: &[Vec<(f32, f32)>], reference: f32, middle: f32) -> Option<Cloud> {
    let all = || lines.iter().flatten();
    all().next()?;
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in all() {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let (width, height) = (x1 - x0, y1 - y0);
    let longer = width.max(height).max(reference * 0.01);
    let scale = BOX / longer;
    // Halve the proportions' distance from square (on a log scale), so that a
    // wide or narrow hand still lines up; the aspect penalty keeps the rest.
    let pad = longer * 0.1;
    let ratio = (width + pad) / (height + pad);
    let stretch = |r: f32| r.max(1.0).sqrt().min(1.6);
    let (sx, sy) = (scale * stretch(1.0 / ratio), scale * stretch(ratio));
    let place = |(x, y): (f32, f32)| {
        let centre = (GRID - 1) as f32 / 2.0;
        (
            centre + (x - x0 - width / 2.0) * sx,
            centre + (y - y0 - height / 2.0) * sy,
        )
    };
    let mut set = [false; GRID * GRID];
    let mut mark = |(x, y): (f32, f32)| {
        let clamp = |v: f32| (v.round().max(0.0) as usize).min(GRID - 1);
        set[clamp(y) * GRID + clamp(x)] = true;
    };
    for line in lines {
        let mut previous = None;
        for &point in line {
            let to = place(point);
            let from = previous.unwrap_or(to);
            let (dx, dy) = (to.0 - from.0, to.1 - from.1);
            let steps = (dx.abs().max(dy.abs()) * 2.0).ceil().max(1.0) as usize;
            for i in 1..=steps {
                let t = i as f32 / steps as f32;
                mark((from.0 + dx * t, from.1 + dy * t));
            }
            previous = Some(to);
        }
    }
    let mut points: Vec<u16> = (0..GRID * GRID)
        .filter(|&i| set[i])
        .map(|i| i as u16)
        .collect();
    let distance = distances(&set);
    if points.len() > MAX_POINTS {
        points = (0..MAX_POINTS)
            .map(|i| points[i * points.len() / MAX_POINTS])
            .collect();
    }
    Some(Cloud {
        points,
        distance,
        aspect: ratio.ln(),
        size: longer / reference,
        level: 0.5 + ((y0 + y1) / 2.0 - middle) / reference,
    })
}

/// 3-4 chamfer distance transform.
fn distances(set: &[bool]) -> Box<[u8]> {
    let mut d: Box<[u8]> = set.iter().map(|&s| if s { 0 } else { FAR }).collect();
    let n = GRID as isize;
    let mut relax = |x: isize, y: isize, around: [(isize, isize, u8); 4]| {
        let mut best = d[(y * n + x) as usize];
        for (dx, dy, cost) in around {
            let (px, py) = (x + dx, y + dy);
            if px >= 0 && py >= 0 && px < n && py < n {
                best = best.min(d[(py * n + px) as usize].saturating_add(cost));
            }
        }
        d[(y * n + x) as usize] = best;
    };
    for y in 0..n {
        for x in 0..n {
            relax(x, y, [(-1, 0, 3), (0, -1, 3), (-1, -1, 4), (1, -1, 4)]);
        }
    }
    for y in (0..n).rev() {
        for x in (0..n).rev() {
            relax(x, y, [(1, 0, 3), (0, 1, 3), (1, 1, 4), (-1, 1, 4)]);
        }
    }
    d
}

/// Mean distance from `from` to `to`, plus part of the mean of the worst fifth
/// so that a missing or extra stroke counts.
fn one_way(from: &Cloud, to: &Cloud) -> f32 {
    let mut histogram = [0u16; FAR as usize + 1];
    for &p in &from.points {
        histogram[to.distance[p as usize] as usize] += 1;
    }
    let total: u32 = histogram
        .iter()
        .zip(0u32..)
        .map(|(&n, d)| u32::from(n) * d)
        .sum();
    let count = from.points.len().max(1);
    let worst = count.div_ceil(5);
    let (mut left, mut sum) = (worst, 0usize);
    for d in (0..=FAR as usize).rev() {
        let take = left.min(histogram[d] as usize);
        sum += take * d;
        left -= take;
    }
    (total as f32 / count as f32 + 0.35 * sum as f32 / worst as f32) / 3.0
}

/// `drawing` against `glyph`. Moderate differences in proportions and size cost
/// little; large ones tell symbols apart.
fn difference(drawing: &Cloud, glyph: &Cloud) -> f32 {
    let aspect = (drawing.aspect - glyph.aspect).abs().min(2.0);
    let size = (drawing.size / glyph.size.max(0.01)).ln().abs();
    let small = ((SMALL - drawing.size) / (SMALL - TINY)).clamp(0.0, 1.0);
    (one_way(drawing, glyph) + one_way(glyph, drawing)) / 2.0
        + 0.6 * aspect
        + 0.8 * (aspect - 0.35).max(0.0)
        + 0.25 * size
        + 1.2 * (size - 0.6).max(0.0)
        + 4.0 * small * (drawing.level - glyph.level).abs()
}

/// Whether the drawing has next to no extent in one direction.
fn straight(strokes: &[Stroke]) -> bool {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in strokes.iter().flatten() {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    let (width, height) = (x1 - x0, y1 - y0);
    width.min(height) < STRAIGHT * width.max(height)
}

/// Takes the tremble out of a hand-drawn line: each point moves halfway to the
/// middle of its two neighbours. The ends stay.
fn steadied(stroke: &[(f32, f32)]) -> Stroke {
    let mut out = stroke.to_vec();
    for (point, three) in out.iter_mut().skip(1).zip(stroke.windows(3)) {
        let mean = |f: fn((f32, f32)) -> f32| (f(three[0]) + 2.0 * f(three[1]) + f(three[2])) / 4.0;
        *point = (mean(|p| p.0), mean(|p| p.1));
    }
    out
}

/// The symbols that look most like the strokes, best first.
/// `canvas_height` is in the same unit as the stroke coordinates.
pub fn recognise(
    templates: &[Template],
    strokes: &[Stroke],
    canvas_height: f32,
    n: usize,
) -> Vec<u16> {
    let strokes: Vec<Stroke> = strokes.iter().map(|s| steadied(s)).collect();
    let strokes = strokes.as_slice();
    let line = straight(strokes);
    let drawings: Vec<(Cloud, f32)> = STRETCHES
        .iter()
        // Stretching a straight line would only change its length.
        .filter(|&&stretch| !line || stretch == 1.0)
        .filter_map(|&stretch| {
            let lines: Vec<Stroke> = strokes
                .iter()
                .map(|s| s.iter().map(|&(x, y)| (x * stretch, y)).collect())
                .collect();
            let drawing = cloud(&lines, canvas_height, canvas_height / 2.0)?;
            Some((drawing, 0.3 * stretch.ln().abs()))
        })
        .collect();
    if drawings.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<(f32, u16)> = templates
        .iter()
        .map(|t| {
            let best = drawings
                .iter()
                .map(|(drawing, cost)| {
                    let heavy = (HEAVY_COST * (t.weight - THIN_INK).max(0.0)).min(HEAVY_LIMIT);
                    let lines = difference(drawing, &t.lines) + heavy;
                    // A small handicap: an outline match is the less likely intent.
                    let outline = difference(drawing, &t.outline) + 0.3;
                    lines.min(outline) + cost
                })
                .fold(f32::MAX, f32::min);
            let category = SYMBOLS[t.symbol as usize].category;
            let mut cost = if DECORATIVE.contains(&category) {
                DECORATIVE_COST
            } else {
                0.0
            };
            if line && !EVERYDAY.contains(&category) {
                cost += RARE_LINE_COST;
            }
            (best + cost, t.symbol)
        })
        .collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut seen = vec![false; SYMBOLS.len()];
    scored.retain(|s| !std::mem::replace(&mut seen[s.1 as usize], true));
    scored.truncate(n);
    scored.into_iter().map(|s| s.1).collect()
}

/// Zhang-Suen thinning, leaving one-pixel centre lines.
fn thin(width: usize, height: usize, image: &mut [bool]) {
    let at = |image: &[bool], x: isize, y: isize| {
        x >= 0
            && y >= 0
            && (x as usize) < width
            && (y as usize) < height
            && image[y as usize * width + x as usize]
    };
    let mut active: Vec<usize> = (0..image.len()).filter(|&i| image[i]).collect();
    let mut remove = Vec::new();
    loop {
        let mut changed = false;
        for pass in 0..2 {
            remove.clear();
            for &i in &active {
                let (x, y) = ((i % width) as isize, (i / width) as isize);
                // Neighbours clockwise from north.
                let p = [
                    at(image, x, y - 1),
                    at(image, x + 1, y - 1),
                    at(image, x + 1, y),
                    at(image, x + 1, y + 1),
                    at(image, x, y + 1),
                    at(image, x - 1, y + 1),
                    at(image, x - 1, y),
                    at(image, x - 1, y - 1),
                ];
                let neighbours = p.iter().filter(|&&v| v).count();
                let transitions = (0..8).filter(|&k| !p[k] && p[(k + 1) % 8]).count();
                let (a, b) = if pass == 0 {
                    (p[0] && p[2] && p[4], p[2] && p[4] && p[6])
                } else {
                    (p[0] && p[2] && p[6], p[0] && p[4] && p[6])
                };
                if (2..=6).contains(&neighbours) && transitions == 1 && !a && !b {
                    remove.push(i);
                }
            }
            for &i in &remove {
                image[i] = false;
            }
            if !remove.is_empty() {
                changed = true;
                active.retain(|&i| image[i]);
            }
        }
        if !changed {
            break;
        }
    }
}

/// Set pixels as points, plus short segments between touching ones so that
/// upscaled lines stay connected.
fn segments(width: usize, image: &[bool]) -> Vec<Vec<(f32, f32)>> {
    let mut lines = Vec::new();
    for i in (0..image.len()).filter(|&i| image[i]) {
        let x = i % width;
        lines.push(vec![(x as f32, (i / width) as f32)]);
        let right = (x + 1 < width).then(|| i + 1);
        let below = [
            (x > 0).then(|| i + width - 1),
            Some(i + width),
            (x + 1 < width).then(|| i + width + 1),
        ];
        for j in below.into_iter().chain([right]).flatten() {
            if j < image.len() && image[j] {
                lines.push(vec![
                    ((i % width) as f32, (i / width) as f32),
                    ((j % width) as f32, (j / width) as f32),
                ]);
            }
        }
    }
    lines
}

fn template(fonts: &Fonts, symbol: u16, glyph: Glyph) -> Option<Template> {
    let (width, height, ink) = fonts.raster(glyph, EM).ok()?;
    let inside = |x: usize, y: usize, dx: isize, dy: isize| {
        let (px, py) = (x as isize + dx, y as isize + dy);
        px >= 0
            && py >= 0
            && (px as usize) < width
            && (py as usize) < height
            && ink[py as usize * width + px as usize]
    };
    let border: Vec<bool> = (0..ink.len())
        .map(|i| {
            let (x, y) = (i % width, i / width);
            ink[i]
                && [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .iter()
                    .any(|&(dx, dy)| !inside(x, y, dx, dy))
        })
        .collect();
    let mut skeleton = ink.clone();
    thin(width, height, &mut skeleton);
    // The raster starts at the ink's top left; find where that is on the line.
    let em_ink = fonts.ink(glyph);
    let middle = (-0.35 - em_ink.top) * EM;
    let count = |image: &[bool]| image.iter().filter(|&&v| v).count();
    let weight = count(&ink) as f32 / count(&skeleton).max(1) as f32 / EM;
    Some(Template {
        symbol,
        weight,
        lines: cloud(&segments(width, &skeleton), EM, middle)?,
        outline: cloud(&segments(width, &border), EM, middle)?,
    })
}

/// Ways of writing a symbol by hand that no font draws, as poly-lines in a
/// 100-unit square. The radical is usually written with a bar, long or short,
/// with or without a lead-in serif; alpha as one looped stroke, like a fish.
const HANDWRITTEN: [(char, &[(f32, f32)]); 5] = [
    (
        '√',
        &[
            (0.0, 58.0),
            (9.0, 52.0),
            (20.0, 90.0),
            (38.0, 12.0),
            (100.0, 12.0),
        ],
    ),
    (
        '√',
        &[
            (8.0, 58.0),
            (20.0, 50.0),
            (38.0, 92.0),
            (62.0, 8.0),
            (92.0, 8.0),
        ],
    ),
    (
        '√',
        &[(2.0, 50.0), (22.0, 90.0), (42.0, 12.0), (100.0, 12.0)],
    ),
    ('√', &[(12.0, 50.0), (36.0, 92.0), (62.0, 8.0), (90.0, 8.0)]),
    (
        'α',
        &[
            (96.0, 18.0),
            (72.0, 55.0),
            (48.0, 80.0),
            (22.0, 82.0),
            (4.0, 62.0),
            (6.0, 36.0),
            (24.0, 18.0),
            (48.0, 22.0),
            (70.0, 48.0),
            (82.0, 74.0),
            (96.0, 82.0),
        ],
    ),
];

fn handwritten(symbol: u16, points: &[(f32, f32)]) -> Option<Template> {
    let line = [points.to_vec()];
    Some(Template {
        symbol,
        weight: 0.0,
        lines: cloud(&line, 130.0, 50.0)?,
        outline: cloud(&line, 130.0, 50.0)?,
    })
}

/// Renders and prepares every symbol. Takes a moment: call it off the UI thread.
pub fn build_templates(fonts: &Fonts) -> Vec<Template> {
    let mut templates = Vec::new();
    for (i, s) in SYMBOLS.iter().enumerate() {
        let first = templates.len();
        for glyph in fonts.glyphs(s.char(), s.category) {
            let Some(new) = template(fonts, i as u16, glyph) else {
                continue;
            };
            let known = templates[first..]
                .iter()
                .any(|t: &Template| difference(&new.lines, &t.lines) < 1.0);
            if !known {
                templates.push(new);
            }
        }
    }
    for (c, points) in HANDWRITTEN {
        if let Some(i) = SYMBOLS.iter().position(|s| s.char() == c) {
            templates.extend(handwritten(i as u16, points));
        }
    }
    templates.shrink_to_fit();
    templates
}
