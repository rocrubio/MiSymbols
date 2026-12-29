//! Pictures of the panel in the middle of its animations, drawn offscreen (no
//! window is shown). Set `MISYMBOLS_SHOTS` to a folder and run
//! `cargo test --release --test visual -- --ignored`.

use std::collections::HashMap;
use std::path::Path;

use misymbols::model::{segment, Model, View};
use misymbols::render::{offscreen, save};
use misymbols::stage::{Bubble, Stage};

/// Runs the animation at 60 frames a second.
fn run(stage: &mut Stage, seconds: f32) {
    for _ in 0..(seconds * 60.0).round() as usize {
        stage.step(1.0 / 60.0);
        stage.draw().unwrap();
    }
}

fn at_rest(view: View, query: &str, dark: bool) -> Stage {
    let mut stage = offscreen(Model::new(view, query, HashMap::new()), dark).unwrap();
    stage.finish();
    stage.draw().unwrap();
    stage
}

#[test]
#[ignore = "writes pictures for a person to look at"]
fn mid_animation_frames() {
    let Ok(folder) = std::env::var("MISYMBOLS_SHOTS") else {
        return;
    };
    let shot = |stage: &Stage, name: &str| {
        let file = Path::new(&folder).join(format!("{name}.png"));
        save(stage, &file.to_string_lossy()).unwrap();
    };

    for dark in [false, true] {
        let theme = if dark { "dark" } else { "light" };

        let mut stage = offscreen(Model::new(View::Symbols, "", HashMap::new()), dark).unwrap();
        run(&mut stage, 0.07);
        shot(&stage, &format!("anim-open-{theme}"));

        let mut stage = at_rest(View::Symbols, "", dark);
        stage.model.set_view(View::Emoji);
        stage.sync();
        run(&mut stage, 0.09);
        shot(&stage, &format!("anim-switch-{theme}"));

        let mut stage = at_rest(View::Symbols, "", dark);
        stage.press(Bubble::Segment);
        stage.drag(Bubble::Segment, segment(0).centre().0);
        run(&mut stage, 0.2);
        stage.drag(Bubble::Segment, segment(1).centre().0);
        run(&mut stage, 0.08);
        shot(&stage, &format!("anim-drag-{theme}"));

        let mut stage = at_rest(View::Symbols, "", dark);
        stage.model.set_card(true);
        stage.sync();
        run(&mut stage, 0.11);
        shot(&stage, &format!("anim-card-{theme}"));

        let mut stage = at_rest(View::Symbols, "thumbs up", dark);
        assert!(stage.model.open_popup(0));
        stage.sync();
        run(&mut stage, 0.6);
        shot(&stage, &format!("tones-{theme}"));

        // Scrolled part of a row, with the selection in each faded edge.
        for (name, view, query, scroll) in [
            ("top", View::Symbols, "", 0.0),
            ("scrolled", View::Symbols, "", 81.0),
            ("slightly", View::Symbols, "", 5.0),
            ("emoji", View::Emoji, "", 137.0),
            ("search", View::Symbols, "arrow", 63.0),
        ] {
            for (edge, row) in [("upper", 0.0), ("lower", 4.0)] {
                let mut stage = at_rest(view, query, dark);
                stage.model.scroll_to(scroll);
                let grid = stage.model.grid();
                stage.model.scroll = scroll;
                stage.model.hover = stage.model.item_at(80.0, grid.y + 10.0 + row * 44.0);
                stage.sync();
                stage.finish();
                stage.draw().unwrap();
                shot(&stage, &format!("fade-{name}-{edge}-{theme}"));
            }
        }

        let mut stage = at_rest(View::Symbols, "", dark);
        stage.model.set_card(true);
        stage.model.strokes.push(vec![(70.0, 60.0), (190.0, 60.0)]);
        stage
            .model
            .set_draw_results(misymbols::search::search("arrow"));
        stage.model.scroll_to(21.0);
        stage.sync();
        stage.finish();
        stage.draw().unwrap();
        shot(&stage, &format!("fade-drawn-{theme}"));

        // At rest, every view shows four and a half lines.
        for (name, view, query, jump) in [
            ("symbols", View::Symbols, "", None),
            ("symbols-jump", View::Symbols, "", Some(3)),
            ("emoji", View::Emoji, "", None),
            ("emoji-jump", View::Emoji, "", Some(4)),
            ("search", View::Symbols, "arrow", None),
            ("emoji-search", View::Emoji, "face", None),
            ("end", View::Symbols, "", Some(usize::MAX)),
        ] {
            let mut stage = at_rest(view, query, dark);
            match jump {
                Some(usize::MAX) => {
                    stage.model.scroll_to(f32::MAX);
                    stage.model.scroll = stage.model.target;
                }
                Some(category) => {
                    stage.model.jump_to_category(category);
                    stage.model.scroll = stage.model.target;
                }
                None => {}
            }
            stage.sync();
            stage.finish();
            stage.draw().unwrap();
            shot(&stage, &format!("lines-{name}-{theme}"));
        }

        let mut stage = at_rest(View::Symbols, "", dark);
        stage.model.set_query("arrow".into());
        stage.sync();
        run(&mut stage, 0.08);
        shot(&stage, &format!("anim-results-{theme}"));
    }
}
