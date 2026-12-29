//! The fonts symbols are drawn with: glyph lookup, metrics and alpha rasters.

use std::mem::ManuallyDrop;

use windows::core::{w, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::DirectWrite::*;

const FAMILIES: [PCWSTR; 3] = [w!("Segoe UI"), w!("Segoe UI Symbol"), w!("Cambria Math")];

/// A glyph found in one of the symbol fonts.
#[derive(Clone, Copy)]
pub struct Glyph {
    pub face: usize,
    pub index: u16,
}

/// Bounding box of a glyph's ink in em units, baseline at 0, `y` down.
pub struct Ink {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

pub struct Fonts {
    pub dwrite: IDWriteFactory,
    faces: Vec<IDWriteFontFace>,
}

fn factory() -> Result<IDWriteFactory> {
    unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
}

impl Fonts {
    pub fn new() -> Result<Self> {
        let dwrite = factory()?;
        let mut faces = Vec::new();
        unsafe {
            let mut collection = None;
            dwrite.GetSystemFontCollection(&mut collection, false)?;
            let collection: IDWriteFontCollection =
                collection.ok_or_else(windows::core::Error::empty)?;
            for family in FAMILIES {
                let mut index = 0;
                let mut exists = BOOL(0);
                collection.FindFamilyName(family, &mut index, &mut exists)?;
                if !exists.as_bool() {
                    continue;
                }
                let font = collection.GetFontFamily(index)?.GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )?;
                faces.push(font.CreateFontFace()?);
            }
        }
        Ok(Self { dwrite, faces })
    }

    pub fn face(&self, glyph: Glyph) -> &IDWriteFontFace {
        &self.faces[glyph.face]
    }

    /// The fonts having `c`, preferred first. Text-like categories prefer
    /// Segoe UI, the rest Segoe UI Symbol.
    pub fn glyphs(&self, c: char, category: u8) -> impl Iterator<Item = Glyph> + '_ {
        const TEXT: [&str; 5] = [
            "Punctuation",
            "Currency",
            "Greek",
            "Latin letters",
            "Numbers & fractions",
        ];
        let name = crate::data::SYMBOL_CATEGORIES.get(category as usize);
        let order: [usize; 3] = if name.is_some_and(|n| TEXT.contains(n)) {
            [0, 1, 2]
        } else {
            [1, 2, 0]
        };
        let code = c as u32;
        order
            .into_iter()
            .filter(|&f| f < self.faces.len())
            .filter_map(move |face| {
                let mut index = 0u16;
                unsafe { self.faces[face].GetGlyphIndices(&code, 1, &mut index) }.ok()?;
                (index != 0).then_some(Glyph { face, index })
            })
    }

    /// The glyph `c` is drawn with.
    pub fn glyph(&self, c: char, category: u8) -> Option<Glyph> {
        self.glyphs(c, category).next()
    }

    pub fn ink(&self, glyph: Glyph) -> Ink {
        let face = self.face(glyph);
        let mut font = DWRITE_FONT_METRICS::default();
        let mut m = DWRITE_GLYPH_METRICS::default();
        unsafe {
            face.GetMetrics(&mut font);
            // A failure leaves zeroed metrics, which draws the glyph unadjusted.
            let _ = face.GetDesignGlyphMetrics(&glyph.index, 1, &mut m, false);
        }
        let em = f32::from(font.designUnitsPerEm.max(1));
        let v = m.verticalOriginY;
        Ink {
            left: m.leftSideBearing as f32 / em,
            right: (m.advanceWidth as i32 - m.rightSideBearing) as f32 / em,
            top: (m.topSideBearing - v) as f32 / em,
            bottom: (m.advanceHeight as i32 - m.bottomSideBearing - v) as f32 / em,
        }
    }

    /// Calls `f` with a one-glyph run of `glyph` at `size`.
    pub fn with_run<T>(
        &self,
        glyph: Glyph,
        size: f32,
        f: impl FnOnce(&DWRITE_GLYPH_RUN) -> T,
    ) -> T {
        let advance = 0.0f32;
        let offset = DWRITE_GLYPH_OFFSET::default();
        let mut run = DWRITE_GLYPH_RUN {
            fontFace: ManuallyDrop::new(Some(self.face(glyph).clone())),
            fontEmSize: size,
            glyphCount: 1,
            glyphIndices: &glyph.index,
            glyphAdvances: &advance,
            glyphOffsets: &offset,
            isSideways: BOOL(0),
            bidiLevel: 0,
        };
        let result = f(&run);
        // SAFETY: the face reference was cloned into the run above.
        unsafe { ManuallyDrop::drop(&mut run.fontFace) };
        result
    }

    /// Black-and-white raster of a glyph: (width, height, set pixels).
    pub fn raster(&self, glyph: Glyph, size: f32) -> Result<(usize, usize, Vec<bool>)> {
        let analysis = self.with_run(glyph, size, |run| unsafe {
            self.dwrite.CreateGlyphRunAnalysis(
                run,
                1.0,
                None,
                DWRITE_RENDERING_MODE_ALIASED,
                DWRITE_MEASURING_MODE_NATURAL,
                0.0,
                0.0,
            )
        })?;
        unsafe {
            let bounds: RECT = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
            let width = (bounds.right - bounds.left).max(0) as usize;
            let height = (bounds.bottom - bounds.top).max(0) as usize;
            let mut alpha = vec![0u8; width * height];
            if !alpha.is_empty() {
                analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut alpha)?;
            }
            Ok((width, height, alpha.into_iter().map(|a| a > 127).collect()))
        }
    }
}
