//! The pattern behind the screens. A screen can only name a picture, so each
//! one is drawn once into a file, away from the thread that answers.
use crate::{
    jobs::{Done, Jobs},
    types::Paper,
};
use momoni_services::{
    Pattern,
    pattern::{self, BLUR, HEIGHT, View},
};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Tree},
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// Pixels in a point, as on nearly every iPhone.
const SCALE: usize = 3;
/// Another version may draw its patterns differently.
const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub pattern: Pattern,
    pub light: bool,
    /// In points.
    pub width: f32,
    pub height: f32,
    /// To choose from, not to lie behind a page.
    pub small: bool,
}

impl Look {
    fn file(self) -> String {
        format!(
            "{VERSION}-{}-{}-{}-{}x{}.png",
            if self.small { "small" } else { "page" },
            self.pattern.name(),
            if self.light { "light" } else { "dark" },
            self.width,
            self.height,
        )
    }

    /// The same one blurred, for glass cards to show. Only for behind a page.
    fn soft(self) -> String {
        self.file().replacen("page", "soft", 1)
    }

    fn ready(self, dir: &Path) -> bool {
        dir.join(self.file()).is_file() && (self.small || dir.join(self.soft()).is_file())
    }

    /// The picture, and the soft one that goes with it.
    fn draw(self) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        // The whole height of the pattern fits on the screen.
        let (zoom, thicker) = if self.small {
            let zoom = pattern::zoom(self.pattern);
            (zoom, zoom * 0.55)
        } else {
            (HEIGHT / self.height, HEIGHT / self.height)
        };
        let mut view = View::corner(self.width * zoom, self.height * zoom);
        if self.pattern == Pattern::Graphite {
            // Its lines end left of the corner, out of sight on a narrow screen.
            view.x -= 160.;
        }
        // `color.page` and `color.ink` of the app's theme.
        let colors = if self.light {
            (0xf4f5f7, 0x151517)
        } else {
            (0x0b0c0e, 0xf7f8fa)
        };
        let lines = pattern::lines(self.pattern);
        let svg = pattern::svg(self.pattern, &lines, self.light, colors, view, thicker);
        let tree = Tree::from_str(&svg, &Options::default()).ok()?;
        let mut picture = Pixmap::new(
            (self.width * SCALE as f32).round() as u32,
            (self.height * SCALE as f32).round() as u32,
        )?;
        let scale = Transform::from_scale(
            picture.width() as f32 / view.width,
            picture.height() as f32 / view.height,
        );
        resvg::render(&tree, scale, &mut picture.as_mut());
        let (width, height) = (picture.width() as usize, picture.height() as usize);
        let soft = (!self.small).then(|| {
            // One pixel in a point is enough for it.
            let mut soft = pattern::soften(picture.data(), width, SCALE, BLUR);
            pattern::grain(&mut soft, false, 0);
            encode(&soft, width / SCALE, height / SCALE)
        });
        let coarse = self.pattern == Pattern::Graphite;
        if coarse || !self.small {
            pattern::grain(picture.data_mut(), coarse, 0);
        }
        Some((encode(picture.data(), width, height)?, soft.flatten()))
    }

    /// Whole or not at all, because a screen may read it at any time.
    fn write(self, dir: &Path) -> Option<()> {
        std::fs::create_dir_all(dir).ok()?;
        let write = |name: String, picture: Vec<u8>| {
            let file = dir.join(name);
            let part = file.with_extension("part");
            std::fs::write(&part, picture).ok()?;
            std::fs::rename(part, file).ok()
        };
        let (sharp, soft) = self.draw()?;
        if let Some(soft) = soft {
            write(self.soft(), soft)?;
        }
        write(self.file(), sharp)
    }
}

/// Most of the time would go into making the file small, so this does not.
fn encode(pixels: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let mut file = vec![];
    let mut encoder = png::Encoder::new(&mut file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::Fast);
    let pixels = pixels.as_chunks::<4>().0.iter();
    let pixels: Vec<u8> = pixels.flat_map(|&[r, g, b, _]| [r, g, b]).collect();
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    Some(file)
}

pub struct Pictures {
    dir: PathBuf,
    /// Also the ones that failed, which are not tried again.
    drawing: HashSet<String>,
    /// The last one behind the pages.
    shown: Option<Look>,
}

impl Pictures {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            drawing: HashSet::new(),
            shown: None,
        }
    }

    /// Nobody will hear from the ones that are being drawn.
    pub fn again(&mut self) {
        self.drawing.clear();
    }

    /// The name of the picture, or empty while it is being drawn.
    pub fn find(&mut self, look: Look, jobs: &Jobs) -> String {
        let file = look.file();
        if look.pattern == Pattern::Plain || !(look.width >= 1. && look.height >= 1.) {
            return String::new();
        }
        if look.ready(&self.dir) {
            return file;
        }
        if self.drawing.insert(file) {
            let dir = self.dir.clone();
            jobs.run(move || Done::Picture(look, look.write(&dir).is_some()));
        }
        String::new()
    }

    /// The one behind the pages, sharp and soft. The last pattern stays until the
    /// new one is there, but not across themes.
    pub fn behind(&mut self, look: Look, jobs: &Jobs) -> Paper {
        let found = self.find(look, jobs);
        if look.pattern == Pattern::Plain {
            self.shown = None;
        } else if !found.is_empty() {
            self.shown = Some(look);
        }
        match self.shown {
            Some(shown) if shown.light == look.light && shown.ready(&self.dir) => Paper {
                page: shown.file(),
                glass: shown.soft(),
            },
            _ => Paper::default(),
        }
    }

    /// The large ones of other patterns would only take up room.
    pub fn finish(&mut self, look: Look, drawn: bool, chosen: Pattern) {
        if !drawn {
            return;
        }
        self.drawing.remove(&look.file());
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let small = format!("{VERSION}-small-");
        let kept = ["page", "soft"].map(|kind| format!("{VERSION}-{kind}-{}-", chosen.name()));
        for file in files.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            let drawing = name.strip_suffix(".part").is_some_and(|name| {
                let name = name.replacen("soft", "page", 1);
                self.drawing.contains(&format!("{name}.png"))
            });
            if !(name.starts_with(&small)
                || kept.iter().any(|kept| name.starts_with(kept))
                || drawing)
            {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
}
