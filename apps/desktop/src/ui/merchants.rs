use super::{
    components::{SETTING_ICON, row},
    insights::Transaction,
    theme::Theme,
};
use gpui::{prelude::*, *};
use momoni_core::insights::CATEGORIES;
use momoni_services::icons::{self, Icon};
use std::{collections::HashMap, sync::Arc};

const COIN_SIZE: f32 = 38.;
const ASSISTANT_MARK: f32 = 11.;

/// The same shape as a bank logo in Settings.
fn tile_shape() -> Div {
    row()
        .size(px(42.))
        .flex_shrink_0()
        .justify_center()
        .rounded(px(42. * 0.28))
        .border_1()
}

fn blank(size: f32) -> Div {
    row()
        .size(px(size))
        .flex_shrink_0()
        .justify_center()
        .rounded(px(12. * size / 40.))
        .overflow_hidden()
}

/// GPUI clips child overflow to a rectangle, so the image itself is round.
fn full_bleed(image: &Arc<RenderImage>, size: f32) -> Img {
    img(image.clone())
        .size(px(size))
        .rounded(px(12. * size / 40.))
}

fn vertical(top: Rgba, bottom: Rgba) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(top, 0.),
        linear_color_stop(bottom, 1.),
    )
}

pub(super) use momoni_services::view::Mark;

/// The front of two icons, over the lower right corner of the one behind.
fn front(surface: u32) -> Div {
    div()
        .absolute()
        .bottom(px(-2.))
        .right(px(-2.))
        .p(px(2.))
        .bg(rgb(surface))
}

#[derive(Default)]
pub(super) struct Marks {
    logos: HashMap<&'static str, Arc<RenderImage>>,
    symbols: HashMap<&'static str, Arc<RenderImage>>,
    glyphs: HashMap<&'static str, Arc<RenderImage>>,
    pngs: HashMap<&'static str, Arc<Image>>,
    /// Square artwork with its own background, which fills the tile.
    tiles: HashMap<&'static str, Arc<Image>>,
    /// By ticker.
    coins: HashMap<&'static str, Arc<RenderImage>>,
    binance: Option<Arc<RenderImage>>,
}

impl Marks {
    pub(super) fn prepare(&mut self, scale: f32, cx: &App) {
        let render = |bytes: &[u8], points: f32| {
            let svg = cx
                .svg_renderer()
                .parse_svg(bytes)
                .expect("valid merchant artwork");
            let edge = DevicePixels((points * scale).round() as i32);
            cx.svg_renderer()
                .render_parsed(&svg, SvgSize::ExactSize(size(edge, edge)))
                .expect("render merchant artwork")
        };
        macro_rules! logos {
            ($($name:literal $color:literal $size:literal),*) => {
                $(self.logos.insert(
                    $name,
                    render(
                        include_bytes!(concat!("../../../../assets/merchants/", $name, ".svg")),
                        $size,
                    ),
                );)*
            };
        }
        momoni_services::svg_logos!(logos);
        for (name, bytes) in [
            (
                "otp",
                include_bytes!("../../../../crates/integrations/assets/otp.svg").as_slice(),
            ),
            (
                "revolut",
                include_bytes!("../../../../crates/integrations/assets/revolut.svg").as_slice(),
            ),
        ] {
            self.logos.insert(name, render(bytes, 40.));
        }
        self.logos.insert(
            "lang-schwarz",
            render(include_bytes!("../../../../assets/lang-schwarz.svg"), 27.),
        );
        self.logos.insert(
            "trade-republic",
            render(
                include_bytes!("../../../../crates/integrations/assets/trade-republic.svg"),
                34.,
            ),
        );
        macro_rules! coins {
            ($($file:literal $ticker:literal $name:literal),*) => {
                $(self.coins.insert($ticker, render(
                    include_bytes!(concat!("../../../../assets/coins/", $file, ".svg")),
                    COIN_SIZE,
                ));)*
            };
        }
        momoni_services::coin_logos!(coins);
        self.binance = Some(render(
            include_bytes!("../../../../assets/coins/binance.svg"),
            56.,
        ));
        macro_rules! pngs {
            ($set:ident: $($name:literal),*) => {
                $(self.$set.insert($name,Arc::new(Image::from_bytes(ImageFormat::Png,
                    include_bytes!(concat!("../../../../assets/merchants/", $name, ".png")).to_vec())));)*
            };
        }
        macro_rules! bitmaps {
            ($($name:literal),*) => { pngs!(pngs: $($name),*) };
        }
        macro_rules! squares {
            ($($name:literal),*) => { pngs!(tiles: $($name),*) };
        }
        momoni_services::png_logos!(bitmaps);
        momoni_services::tile_logos!(squares);
        for &name in CATEGORIES.iter().chain([
            &"Search",
            &"Chevron",
            &"ChevronUp",
            &"Wallet",
            &"Calendar",
            &"Flow",
            &"Daily",
            &"Tags",
            &"Check",
            &"Close",
            &"ATM",
            &"Back",
            &"Forward",
            &"Lock",
            &"Fingerprint",
            &"Phone",
            &"Pin",
            &"Copy",
            &"Theme",
            &"Glass",
            &"Assistants",
            &"Info",
            &"Clock",
        ]) {
            let path = icons::symbol(name);
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="#929298" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8"/></svg>"##
            );
            self.symbols.insert(name, render(svg.as_bytes(), 22.));
            if name == "Check" {
                let green = svg.replace("#929298", "#34a870");
                self.glyphs.insert(name, render(green.as_bytes(), 23.));
            }
        }
        for (name, bytes) in [
            (
                "Claude",
                include_bytes!("../../../../assets/assistants/claude.svg").as_slice(),
            ),
            (
                "Codex",
                include_bytes!("../../../../assets/assistants/codex.svg").as_slice(),
            ),
            (
                "Antigravity",
                include_bytes!("../../../../assets/assistants/antigravity.svg").as_slice(),
            ),
            (
                "More",
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 4v16 M4 12h16" fill="none" stroke="#5b5e66" stroke-linecap="round" stroke-width="3.2"/></svg>"##.as_slice(),
            ),
            (
                "MoreDark",
                br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 4v16 M4 12h16" fill="none" stroke="#d3d5da" stroke-linecap="round" stroke-width="3.2"/></svg>"##.as_slice(),
            ),
        ] {
            self.glyphs.insert(name, render(bytes, ASSISTANT_MARK));
        }
    }

    pub(super) fn glyph(&self, name: &str, edge: f32) -> Img {
        img(self.glyphs[name].clone())
            .size(px(edge))
            .flex_shrink_0()
    }

    /// The icon in front of a setting, without a tile.
    pub(super) fn setting_icon(&self, name: &str) -> Div {
        row()
            .size(px(SETTING_ICON))
            .flex_shrink_0()
            .justify_center()
            .child(self.symbol(name, 22.))
    }

    /// A green check for what is allowed, a quiet cross for what is not.
    pub(super) fn permission(&self, allowed: bool) -> Arc<RenderImage> {
        if allowed {
            self.glyphs["Check"].clone()
        } else {
            self.symbols["Close"].clone()
        }
    }

    /// A few AI agents and a plus for any other, like apps in a folder.
    pub(super) fn assistants(&self, t: Theme) -> Div {
        let ink = rgb(t.ink);
        let app = |name, top: u32, bottom: u32, edge: Rgba| {
            row()
                .size(px(16.))
                .justify_center()
                .rounded(px(5.))
                .bg(vertical(rgb(top), rgb(bottom)))
                .border(px(0.5))
                .border_color(edge)
                .child(self.glyph(name, ASSISTANT_MARK))
        };
        let shade = rgba(0x0000001f);
        let plus = if t.light() { "More" } else { "MoreDark" };
        tile_shape()
            .bg(ink.alpha(if t.light() { 0.055 } else { 0.09 }))
            .border_color(ink.alpha(if t.light() { 0.05 } else { 0.08 }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .w(px(34.))
                    .gap(px(2.))
                    .child(app("Claude", 0xe58f70, 0xcf6847, rgba(0)))
                    .child(app("Antigravity", 0xffffff, 0xffffff, shade))
                    .child(app("Codex", 0x26272b, 0x08080a, rgba(0)))
                    .child(
                        row()
                            .size(px(16.))
                            .justify_center()
                            .rounded(px(5.))
                            .bg(ink.alpha(if t.light() { 0.07 } else { 0.12 }))
                            .child(self.glyph(plus, ASSISTANT_MARK)),
                    ),
            )
    }

    pub(super) fn symbol(&self, name: &str, edge: f32) -> impl IntoElement {
        img(self
            .symbols
            .get(name)
            .unwrap_or(&self.symbols["Other"])
            .clone())
        .size(px(edge))
        .flex_shrink_0()
    }

    /// A quiet tile for something without a logo, among rows that have one.
    pub(super) fn badge(&self, name: &str, t: Theme, size: f32) -> Div {
        blank(size)
            .bg(rgb(t.ink).alpha(if t.light() { 0.05 } else { 0.075 }))
            .child(self.symbol(name, size * 0.46))
    }

    // Keep the transaction logo column aligned even for an unboxed symbol.
    pub(super) fn category_icon(&self, name: &str, size: f32) -> Div {
        row()
            .size(px(size))
            .flex_shrink_0()
            .justify_center()
            .child(self.symbol(name, (size * 0.95).min(22.)))
    }

    pub(super) fn category_label(&self, name: &str) -> Div {
        row()
            .gap_3()
            .min_w_0()
            .child(self.category_icon(name, 20.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(momoni_core::insights::pretty(name).into_owned()),
            )
    }

    /// Where the user's own money moved from (behind) and to (in front).
    /// `surface` is the colour behind the icon.
    pub(super) fn route(&self, from: &str, to: &str, t: Theme, surface: u32) -> Div {
        let mark = |name: &str, edge: f32| {
            let tile = self.tile_size(name, "Bank", t, edge).relative();
            // White logos on a white page need an outline to read as two tiles.
            tile.when(t.light(), |r| {
                r.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(edge * 0.3))
                        .border_1()
                        .border_color(rgb(t.ink).alpha(0.14)),
                )
            })
        };
        let frame = div().relative().size(px(40.)).flex_shrink_0();
        if from == to {
            let corner = self.corner("Transfer", t, surface);
            return frame.child(mark(to, 40.)).child(corner);
        }
        frame
            .child(mark(from, 26.))
            .child(front(surface).rounded(px(10.)).child(mark(to, 26.)))
    }

    /// A small symbol in the corner of an icon, cut out of it.
    fn corner(&self, name: &str, t: Theme, surface: u32) -> Div {
        front(surface).rounded_full().child(
            row()
                .size(px(17.))
                .justify_center()
                .rounded_full()
                .bg(rgb(t.active))
                .child(self.symbol(name, 11.)),
        )
    }

    /// The icon of a payment. `surface` is the colour behind it.
    pub(super) fn payment(&self, e: &Transaction, t: Theme, surface: u32) -> Div {
        let icon = self.payee(e, t, surface);
        if !e.pending {
            return icon;
        }
        div()
            .relative()
            .size(px(40.))
            .flex_shrink_0()
            .child(icon)
            .child(self.corner("Clock", t, surface))
    }

    fn payee(&self, e: &Transaction, t: Theme, surface: u32) -> Div {
        match (e.route, icons::payment_icon(e)) {
            (Some((from, to)), _) => self.route(from, to, t, surface),
            (None, Some(icon)) => self.icon(icon, t, 40.),
            (None, None) => self.badge("Other", t, 40.),
        }
    }

    fn icon(&self, icon: Icon, t: Theme, size: f32) -> Div {
        match icon {
            Icon::Logo(logo) => self.logo(logo, size).unwrap_or_else(|| blank(size)),
            Icon::Initials(letters, category) => self.initials(letters, category, t, size),
            Icon::Symbol(name) => self.category_icon(name, size),
        }
    }

    /// A company or a fund. Without a logo it gets its initials.
    pub(super) fn company(&self, name: &str, t: Theme, size: f32) -> Div {
        self.icon(icons::company_icon(name), t, size)
    }

    pub(super) fn coin(&self, ticker: &str, t: Theme) -> Div {
        let size = COIN_SIZE;
        match self.coins.get(ticker) {
            Some(image) => blank(size).child(full_bleed(image, size)),
            None => icons::initials(ticker).map_or_else(
                || self.badge("Wallet", t, size),
                |letters| self.initials(letters, "Other", t, size),
            ),
        }
    }

    pub(super) fn binance(&self, size: f32) -> Div {
        let images = self.binance.iter();
        blank(size).children(images.map(|image| full_bleed(image, size)))
    }

    pub(super) fn lang_schwarz(&self, size: f32) -> Div {
        let tile = self.logo("lang-schwarz", size);
        // The same edge as the banks above it.
        tile.unwrap_or_else(|| blank(size))
            .border_1()
            .border_color(rgba(0x00000014))
    }

    fn logo(&self, logo: &str, size: f32) -> Option<Div> {
        let shape = icons::logo(logo)?;
        let scale = size / 40.;
        // GPUI clips child overflow to a rectangle. Round full-bleed images directly.
        let radius = px(12. * scale);
        let tile = blank(size).when_some(shape.background, |tile, bg| tile.bg(rgb(bg)));
        let image = if shape.vector {
            img(self.logos.get(logo)?.clone())
        } else {
            img(self
                .pngs
                .get(logo)
                .or_else(|| self.tiles.get(logo))?
                .clone())
        };
        let full = shape.width == 40. && shape.height == 40.;
        Some(
            tile.child(
                image
                    .w(px(shape.width * scale))
                    .h(px(shape.height * scale))
                    .when(full, |image| image.rounded(radius)),
            ),
        )
    }

    fn initials(&self, letters: String, category: &str, t: Theme, size: f32) -> Div {
        blank(size)
            .bg(rgb(t.category(category)).alpha(0.18))
            .text_size(px(14. * size / 40.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(t.ink))
            .child(letters)
    }

    pub(super) fn tile_size(&self, title: &str, category: &str, t: Theme, size: f32) -> Div {
        self.icon(icons::payee_icon(title, category), t, size)
    }
}
