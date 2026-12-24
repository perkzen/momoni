use super::{
    components::{SETTING_ICON, row},
    insights::Transaction,
    theme::Theme,
};
use gpui::{prelude::*, *};
use momoni_core::{insights::CATEGORIES, merchant};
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

/// Whose logo a payment gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mark {
    Payee,
    /// A card payment without the name of the shop.
    Card,
    /// The company or fund in the title.
    Shares,
    /// The bank itself pays interest and rewards.
    Bank(&'static str),
}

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
    logos: HashMap<&'static str, (Arc<RenderImage>, u32, f32)>,
    symbols: HashMap<&'static str, Arc<RenderImage>>,
    glyphs: HashMap<&'static str, Arc<RenderImage>>,
    pngs: HashMap<&'static str, Arc<Image>>,
    /// Square artwork with its own background, which fills the tile.
    tiles: HashMap<&'static str, Arc<Image>>,
    /// By ticker, with the name of the coin.
    coins: HashMap<&'static str, (Arc<RenderImage>, &'static str)>,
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
        macro_rules! logo {
            ($name:literal,$color:expr,$size:expr) => {
                self.logos.insert(
                    $name,
                    (
                        render(
                            include_bytes!(concat!("../../../../assets/merchants/", $name, ".svg")),
                            $size,
                        ),
                        $color,
                        $size,
                    ),
                );
            };
        }
        logo!("spar", 0xffffff, 30.);
        logo!("petrol", 0xee1d23, 38.);
        logo!("mol", 0xffffff, 34.);
        logo!("shell", 0xffffff, 29.);
        logo!("mcdonalds", 0xd91e18, 26.);
        logo!("lidl", 0x0050aa, 40.);
        logo!("hofer", 0xffffff, 34.);
        logo!("mercator", 0xffffff, 37.);
        logo!("google", 0xffffff, 24.);
        logo!("pia", 0xf8f8f9, 33.);
        logo!("posta", 0xffd500, 33.);
        logo!("patricks", 0x103f31, 31.);
        logo!("apple", 0xffffff, 24.);
        logo!("anthropic", 0xf0eee6, 24.);
        logo!("nvidia", 0xffffff, 30.);
        logo!("tsmc", 0xffffff, 36.);
        logo!("vanguard", 0xffffff, 21.);
        logo!("ishares", 0xffffff, 24.);
        logo!("openai", 0xffffff, 25.);
        logo!("netflix", 0x080808, 26.);
        logo!("spotify", 0x101010, 31.);
        logo!("dm", 0xffffff, 30.);
        logo!("ikea", 0x0058ab, 35.);
        logo!("starbucks", 0xffffff, 40.);
        logo!("hm", 0xffffff, 31.);
        logo!("1001dar", 0x201b18, 30.);
        logo!("shape-house", 0x000000, 24.);
        logo!("parakeet-ai", 0xffffff, 32.);
        logo!("s-sushi", 0x201c1c, 34.);
        logo!("paketomat", 0x30251e, 30.);
        logo!("kiko", 0x000000, 36.);
        for (name, bytes) in [
            (
                "otp",
                include_bytes!("../../../../assets/otp.svg").as_slice(),
            ),
            (
                "revolut",
                include_bytes!("../../../../assets/revolut.svg").as_slice(),
            ),
        ] {
            self.logos.insert(name, (render(bytes, 40.), 0xffffff, 40.));
        }
        self.logos.insert(
            "lang-schwarz",
            (
                render(include_bytes!("../../../../assets/lang-schwarz.svg"), 27.),
                0xffffff,
                27.,
            ),
        );
        self.logos.insert(
            "trade-republic",
            (
                render(include_bytes!("../../../../assets/trade-republic.svg"), 34.),
                0xffffff,
                34.,
            ),
        );
        macro_rules! coins {
            ($($file:literal $ticker:literal $name:literal),* $(,)?) => {
                $(self.coins.insert($ticker, (
                    render(include_bytes!(concat!("../../../../assets/coins/", $file, ".svg")), COIN_SIZE),
                    $name,
                ));)*
            };
        }
        coins!(
            "btc" "BTC" "Bitcoin",
            "eth" "ETH" "Ethereum",
            "bnb" "BNB" "BNB",
            "sol" "SOL" "Solana",
            "xrp" "XRP" "XRP",
            "ada" "ADA" "Cardano",
            "doge" "DOGE" "Dogecoin",
            "usdt" "USDT" "Tether",
            "eur" "EUR" "Euro",
            "usdc" "USDC" "USD Coin",
            "fdusd" "FDUSD" "First Digital USD",
            "dot" "DOT" "Polkadot",
            "link" "LINK" "Chainlink",
            "ltc" "LTC" "Litecoin",
            "avax" "AVAX" "Avalanche",
            "trx" "TRX" "TRON",
            "matic" "MATIC" "Polygon (MATIC)",
            "pol" "POL" "Polygon",
            "shib" "SHIB" "Shiba Inu",
            "pepe" "PEPE" "Pepe",
            "uni" "UNI" "Uniswap",
            "atom" "ATOM" "Cosmos",
            "xlm" "XLM" "Stellar",
            "etc" "ETC" "Ethereum Classic",
            "bch" "BCH" "Bitcoin Cash",
            "near" "NEAR" "NEAR Protocol",
            "icp" "ICP" "Internet Computer",
            "fil" "FIL" "Filecoin",
            "apt" "APT" "Aptos",
            "arb" "ARB" "Arbitrum",
            "op" "OP" "Optimism",
            "sui" "SUI" "Sui",
            "ton" "TON" "Toncoin",
            "hbar" "HBAR" "Hedera",
            "vet" "VET" "VeChain",
            "algo" "ALGO" "Algorand",
            "aave" "AAVE" "Aave",
            "mkr" "MKR" "Maker",
            "ldo" "LDO" "Lido DAO",
            "grt" "GRT" "The Graph",
            "sand" "SAND" "The Sandbox",
            "mana" "MANA" "Decentraland",
            "axs" "AXS" "Axie Infinity",
            "xtz" "XTZ" "Tezos",
            "eos" "EOS" "EOS",
            "theta" "THETA" "Theta Network",
            "ftm" "FTM" "Fantom",
            "inj" "INJ" "Injective",
            "rune" "RUNE" "THORChain",
            "imx" "IMX" "Immutable",
            "sei" "SEI" "Sei",
            "tia" "TIA" "Celestia",
            "jup" "JUP" "Jupiter",
            "wld" "WLD" "Worldcoin",
            "tao" "TAO" "Bittensor",
            "render" "RENDER" "Render",
            "fet" "FET" "Artificial Superintelligence Alliance",
            "cake" "CAKE" "PancakeSwap",
            "crv" "CRV" "Curve DAO",
            "comp" "COMP" "Compound",
            "dash" "DASH" "Dash",
            "zec" "ZEC" "Zcash",
            "dai" "DAI" "Dai",
            "wbtc" "WBTC" "Wrapped Bitcoin",
            "wbeth" "WBETH" "Wrapped Beacon ETH",
            "stx" "STX" "Stacks",
            "kas" "KAS" "Kaspa",
            "s" "S" "Sonic",
            "pendle" "PENDLE" "Pendle",
            "ens" "ENS" "Ethereum Name Service",
            "pyth" "PYTH" "Pyth Network",
            "gala" "GALA" "Gala",
            "chz" "CHZ" "Chiliz",
            "lunc" "LUNC" "Terra Classic",
            "egld" "EGLD" "MultiversX",
            "kava" "KAVA" "Kava",
            "neo" "NEO" "NEO",
            "iota" "IOTA" "IOTA",
            "rose" "ROSE" "Oasis",
            "1inch" "1INCH" "1inch",
            "dydx" "DYDX" "dYdX",
        );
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
        pngs!(
            pngs:
            "disney",
            "springer",
            "loccitane",
            "billa",
            "bipa",
            "atelierrebul",
            "bagsandmore",
            "bigbang",
            "continente",
            "cafeplusco",
            "gls-group",
            "grok",
            "booking",
            "jackandjoe",
            "kfc",
            "normal",
            "pohorska-kavarna",
            "pandaparken",
            "pingodoce",
            "smashljubljana",
            "merkur",
            "stuk",
            "yauya",
            "e-leclerc",
            "buns",
            "lush",
            "furs",
            "whsmith",
            "dhiffushi",
            "stone",
            "prokarting",
            "turkish-airlines",
            "wolt",
            "hetzner",
            "easypark",
            "ryanair",
            "proteini",
            "mimovrste",
            "mueller",
            "notino",
            "gymshark",
            "zara",
            "dream-gym",
            "vevericka"
        );
        pngs!(
            tiles:
            "airalo",
            "aldi",
            "ale-hop",
            "amazon",
            "anomaly",
            "arriva",
            "asfinag",
            "automatic-servis",
            "avolta",
            "aws",
            "azm",
            "barca-store",
            "bauhaus",
            "bens-cookies",
            "bunkergym",
            "burger-house",
            "burger-king",
            "cacao",
            "carrefour",
            "casa-del-nonno",
            "centimeter",
            "chutys",
            "claude",
            "clever-fit",
            "conad",
            "condis",
            "costa",
            "crai",
            "cursor",
            "dars",
            "dfyne",
            "douglas",
            "drivalia",
            "eni",
            "etihad",
            "eurospin",
            "eventim",
            "five-guys",
            "franck",
            "freenow",
            "fudo",
            "gen-i",
            "gmt",
            "hac",
            "harvey-norman",
            "headout",
            "heinemann",
            "jysk",
            "ksisters",
            "loterija",
            "marks-spencer",
            "marprom",
            "mercadona",
            "moderna-galerija",
            "moemax",
            "muji",
            "myprotein",
            "namecheap",
            "np-krka",
            "parallels",
            "parktherme",
            "relay",
            "riot",
            "sephora",
            "sinsay",
            "snaga",
            "sorbillo",
            "staninvest",
            "stradivarius",
            "studentski-servis",
            "stylevana",
            "swarovski",
            "tedi",
            "telemach",
            "tesco",
            "tezenis",
            "tfl",
            "the-alchemist",
            "the-sushi-co",
            "tortilla",
            "triglav",
            "trueqrcode",
            "tus",
            "univerza-mb",
            "vapiano",
            "vercel",
            "viator",
            "vueling",
            "wagamama",
            "wok-to-walk",
            "xiaomi",
            "zalando"
        );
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
            &"Pin",
            &"Copy",
            &"Theme",
            &"Glass",
            &"Assistants",
            &"Info",
            &"Clock",
        ]) {
            let path = match name {
                "Groceries" => "M3 9h18l-2 11H5z M7 9l3-6 M17 9l-3-6 M9 13v3 M15 13v3",
                "Dining" => "M4 3v5q0 3 3 3t3-3V3 M7 3v18 M19 21V3q-5 3-5 11h5",
                "Transport" => "M4 11l2-6h12l2 6v8H4z M4 11h16 M7 15h1 M16 15h1 M6 19v2 M18 19v2",
                "Fuel" => {
                    "M3 21h12 M5 21V4h9v17 M5 11h9 M14 13h2q1 0 1 1v3a2 2 0 0 0 4 0V8l-3-3 M21 9h-2v2h2"
                }
                "Shopping" => "M4 8h16l1 13H3z M9 10V6a3 3 0 0 1 6 0v4",
                "Taxes" => "M4 3h16v18l-4-2-4 2-4-2-4 2Z M9 15l6-8 M9 8h.1 M15 14h.1",
                "Bills" => "M5 3h14v18l-4-2-3 2-3-2-4 2z M9 8h6 M9 12h4",
                "Subscriptions" => {
                    "M3 11a9 9 0 0 1 16-5l2 3m0-5v5h-5 M21 13a9 9 0 0 1-16 5l-2-3m0 5v-5h5"
                }
                "Travel" => "M3 10l7-1 1-6q1-2 2 0l1 6 7 1v3l-7-1-1 6 3 2v1H8v-1l3-2-1-6-7 1z",
                "Health" => "M9 3h6v6h6v6h-6v6H9v-6H3V9h6z",
                "Entertainment" => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M10 8l6 4-6 4z",
                "ATM" => {
                    "M4 10H2V3H22V10H20 M5 7H19 M7 7V21H17V7 M10 15a2 2 0 1 0 4 0a2 2 0 1 0-4 0"
                }
                "Cash" => "M2 5h20v14H2z M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0 M5 12h.2 M19 12h.2",
                "People" => {
                    "M13 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0 M2 21v-1a6 6 0 0 1 6-6h2a6 6 0 0 1 6 6v1 M16 4a4 4 0 0 1 0 8 M18 14.500a6 6 0 0 1 4 5.500v1"
                }
                "Bank" => "M2 9l10-6 10 6H2 M5 12v6 M12 12v6 M19 12v6 M2 21h20",
                "Forward" => "M9 6l6 6-6 6",
                "Lock" => {
                    "M7 10V7a5 5 0 1 1 10 0v3 M6 10h12q2 0 2 2v7q0 2-2 2H6q-2 0-2-2v-7q0-2 2-2 M12 14v3"
                }
                "Fingerprint" => {
                    "M6 19c1-2.2 1.4-4.5 1.4-7a4.6 4.6 0 0 1 9.2 0c0 2.6-.2 5-.9 7.4 M12 11.6c0 3.4-.4 6.2-1.6 9 M3.6 15.5c.4-1.3.6-2.3.6-3.5a7.8 7.8 0 0 1 13.3-5.5 M19.5 9.5c.4 2.2.4 4.6 0 7"
                }
                "Pin" => {
                    "M5 6h14q2 0 2 2v8q0 2-2 2H5q-2 0-2-2V8q0-2 2-2 M8 12h.1 M12 12h.1 M16 12h.1"
                }
                "Copy" => {
                    "M11 9h8q2 0 2 2v8q0 2-2 2h-8q-2 0-2-2v-8q0-2 2-2 M5 15q-2 0-2-2V5q0-2 2-2h8q2 0 2 2"
                }
                // A circle with its right half shaded.
                "Theme" => {
                    "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18v18 M12.9 7.5h4.4 M12.9 10.5h6.6 M12.9 13.5h6.6 M12.9 16.5h4.4"
                }
                // A pane with two streaks of light.
                "Glass" => {
                    "M7 3h10q4 0 4 4v10q0 4-4 4H7q-4 0-4-4V7q0-4 4-4 M7.500 12.500l5-5 M10 16.500l6.500-6.500"
                }
                "Assistants" => {
                    "M11 4c.9 5 3 7.100 8 8-5 .9-7.100 3-8 8-.9-5-3-7.100-8-8 5-.9 7.100-3 8-8z M19 2.500v4 M17 4.500h4"
                }
                "Info" => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M12 11v5.500 M12 7.800h.01",
                "Clock" => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M12 7v5l3.500 2",
                "Back" => "M15 6l-6 6 6 6",
                "Transfer" => "M3 8h17l-5-5 M21 16H4l5 5",
                "Income" => "M19 5L5 19 M5 8v11h11",
                "Refund" => "M9 5L3 11l6 6 M3 11h12a5 5 0 0 1 0 10h-2",
                "Search" => "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0 M15 15l6 6",
                "Chevron" => "M6 9l6 6 6-6",
                "ChevronUp" => "M6 15l6-6 6 6",
                "Check" => "M4 12l5 5L20 6",
                "Close" => "M5 5l14 14 M19 5L5 19",
                "Flow" => "M3 7v10 M21 2v7 M21 15v7 M3 10c9 0 9-5 18-5 M3 14c9 0 9 5 18 5",
                "Daily" => "M3 20h18 M5 16v-6 M12 16V4 M19 16V8",
                "Wallet" => {
                    "M4 7h15a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a3 3 0 0 1-3-3V6a3 3 0 0 1 3-3h12v4 M21 12h-5a2 2 0 0 0 0 4h5 M16 14h.1"
                }
                "Calendar" => {
                    "M5 5h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2 M3 10h18 M8 3v4 M16 3v4"
                }
                "Tags" => "M3 3h9l9 9-9 9-9-9Z M8 7a1 1 0 1 0 0 2 1 1 0 0 0 0-2",
                _ => "M5 5h14q2 0 2 2v10q0 2-2 2H5q-2 0-2-2V7q0-2 2-2 M3 10h18 M7 15h3",
            };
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
        match (e.route, e.mark) {
            (Some((from, to)), _) => self.route(from, to, t, surface),
            (None, Mark::Card) => self.badge("Other", t, 40.),
            (None, Mark::Shares) => self.company(&e.label, t, 40.),
            (None, Mark::Bank(name)) => self.tile_size(name, "Bank", t, 40.),
            (None, Mark::Payee) => self.tile_size(&e.name, &e.category, t, 40.),
        }
    }

    /// A company or a fund. Without a logo it gets its initials.
    pub(super) fn company(&self, name: &str, t: Theme, size: f32) -> Div {
        merchant::company(name)
            .and_then(|logo| self.logo(logo, size))
            .or_else(|| self.initials(name, "Other", t, size))
            .unwrap_or_else(|| self.category_icon("Transfer", size))
    }

    /// The name of a known coin, else what Binance calls it.
    pub(super) fn coin_name<'a>(&'a self, ticker: &'a str) -> &'a str {
        self.coins.get(ticker).map_or(ticker, |(_, name)| name)
    }

    pub(super) fn coin(&self, ticker: &str, t: Theme) -> Div {
        let size = COIN_SIZE;
        match self.coins.get(ticker) {
            Some((image, _)) => blank(size).child(full_bleed(image, size)),
            None => self
                .initials(ticker, "Other", t, size)
                .unwrap_or_else(|| self.badge("Wallet", t, size)),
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
        let scale = size / 40.;
        // GPUI clips child overflow to a rectangle. Round full-bleed images directly.
        let radius = px(12. * scale);
        let tile = blank(size);
        if let Some(src) = self.tiles.get(logo) {
            let image = img(src.clone()).size(px(size)).rounded(radius);
            return Some(tile.child(image));
        }
        if let Some(src) = self.pngs.get(logo) {
            // Smaller than the tile, on the colour of the artwork.
            let inset = match logo {
                "grok" => Some((0x040404, 36., 36.)),
                "buns" => Some((0x161719, 36., 33.5)),
                "lush" => Some((0x080808, 32., 8.5)),
                _ => None,
            };
            if let Some((bg, w, h)) = inset {
                let image = img(src.clone()).w(px(w * scale)).h(px(h * scale));
                return Some(tile.bg(rgb(bg)).child(image));
            }
            // Matching the image edges avoids a white halo under the antialiased corners.
            let bg = match logo {
                "bagsandmore" | "smashljubljana" => 0x000000,
                "booking" => 0x003b95,
                "disney" => 0xfaf9f6,
                _ => 0xffffff,
            };
            return Some(
                tile.bg(rgb(bg))
                    .child(img(src.clone()).size(px(size)).rounded(radius)),
            );
        }
        let (src, bg, edge) = self.logos.get(logo)?;
        Some(
            tile.bg(rgb(*bg)).child(
                img(src.clone())
                    .size(px(*edge * scale))
                    .when(*edge == 40., |image| image.rounded(radius)),
            ),
        )
    }

    fn initials(&self, title: &str, category: &str, t: Theme, size: f32) -> Option<Div> {
        let initials: String = title
            .split_whitespace()
            .filter_map(|s| s.chars().next())
            .filter(|c| c.is_alphabetic())
            .take(2)
            .flat_map(char::to_uppercase)
            .collect();
        (!initials.is_empty()).then(|| {
            blank(size)
                .bg(rgb(t.category(category)).alpha(0.18))
                .text_size(px(14. * size / 40.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(t.ink))
                .child(initials)
        })
    }

    pub(super) fn tile_size(&self, title: &str, category: &str, t: Theme, size: f32) -> Div {
        if let Some(tile) = merchant::identify(title).and_then(|m| self.logo(m.logo, size)) {
            return tile;
        }
        if title == "ATM withdrawal" {
            return self.category_icon("ATM", size);
        }
        let named = matches!(category, "Other" | "People") && !matches!(title, "Debit" | "Credit");
        named
            .then(|| self.initials(title, category, t, size))
            .flatten()
            .unwrap_or_else(|| self.category_icon(category, size))
    }
}
