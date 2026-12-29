//! `--render`: draws the panel offscreen into a PNG, with the same shaders and
//! painter as the live panel, over a made-up screen.

use std::collections::HashMap;

use windows::core::Result;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

use crate::gfx::Wic;
use crate::gpu::{self, Driver, Gpu};
use crate::model::{Model, View};
use crate::snapshot;
use crate::stage::{self, Stage};
use crate::theme::{system_dark, Theme};

/// Pictures are twice the logical size.
const SCALE: f32 = 2.0;

pub struct Options {
    pub out: String,
    pub view: View,
    pub card: bool,
    pub dark: Option<bool>,
    pub query: String,
}

pub fn render(options: &Options) -> Result<()> {
    let mut model = Model::new(options.view, &options.query, HashMap::new());
    model.set_card(options.card);
    render_model(
        model,
        options.dark.unwrap_or_else(system_dark),
        &options.out,
    )
}

/// A stage that draws offscreen, over a colourful stand-in for the screen.
pub fn offscreen(model: Model, dark: bool) -> Result<Stage> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let (panel, window) = stage::sizes(SCALE);
    // The software rasteriser draws the same picture on every computer.
    let device = gpu::device(Driver::Software)?;
    let unit = stage::unit(SCALE);
    let mut gpu = Gpu::new(device, None, panel, window, unit)?;
    let screen = snapshot::sample(window.0, window.1, SCALE);
    gpu.set_backdrop(&snapshot::prepare(&screen, SCALE))?;
    let mut stage = Stage::new(model, gpu, Theme::new(dark, true), unit, false)?;
    stage.show();
    stage.sync();
    Ok(stage)
}

/// Saves the frame a stage drew last, on top of the made-up screen.
pub fn save(stage: &Stage, out: &str) -> Result<()> {
    let (width, height) = stage.gpu.window;
    let mut pixels = stage.gpu.read()?;
    let screen = snapshot::sample(width, height, SCALE);
    let under = screen.pixels.as_chunks::<4>().0;
    for (over, under) in pixels.as_chunks_mut::<4>().0.iter_mut().zip(under) {
        // Premultiplied over opaque.
        let through = 255 - u32::from(over[3]);
        for c in 0..3 {
            let mixed = u32::from(over[c]) + (u32::from(under[c]) * through + 127) / 255;
            over[c] = mixed.min(255) as u8;
        }
        over[3] = 255;
    }
    let wic = Wic::new()?;
    let bitmap = wic.from_pixels(&pixels, width, height)?;
    wic.save_png(&bitmap, out)
}

/// Renders any panel state, at rest.
fn render_model(model: Model, dark: bool, out: &str) -> Result<()> {
    let mut stage = offscreen(model, dark)?;
    stage.finish();
    stage.draw()?;
    save(&stage, out)
}
