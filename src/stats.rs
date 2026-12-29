//! Frame timing, recorded only by test instances that ask for it.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Frames {
    file: Option<PathBuf>,
    asked: Option<Instant>,
    lines: Vec<String>,
}

impl Frames {
    /// `file` is where to append; without one nothing is recorded. `asked` is
    /// when the panel was asked for.
    pub fn new(file: Option<PathBuf>, asked: Instant) -> Self {
        Self {
            file,
            asked: Some(asked),
            lines: Vec::new(),
        }
    }

    /// The first frame is on its way to the screen.
    pub fn shown(&mut self) {
        if let (Some(_), Some(asked)) = (&self.file, self.asked.take()) {
            self.lines.push(format!(
                "open {:.2}",
                asked.elapsed().as_secs_f32() * 1000.0
            ));
        }
    }

    /// One frame: the time spent making it, and, while animating, the time
    /// since the one before it.
    pub fn add(&mut self, work: Duration, interval: Option<f32>) {
        if self.file.is_some() && self.lines.len() < 100_000 {
            let interval = interval.map_or(0.0, |s| s * 1000.0);
            self.lines.push(format!(
                "frame {:.3} {interval:.3}",
                work.as_secs_f32() * 1000.0
            ));
        }
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        let Some(file) = &self.file else {
            return;
        };
        let file = OpenOptions::new().create(true).append(true).open(file);
        if let Ok(mut file) = file {
            let _ = file.write_all((self.lines.join("\n") + "\n").as_bytes());
        }
    }
}
