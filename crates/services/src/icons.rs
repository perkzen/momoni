//! Which picture stands for a payee, a coin or a category. Each client draws it.
use crate::view::{Mark, Transaction};
use momoni_core::merchant;

/// Vector logos, with the colour of their tile and their width on a tile of 40.
#[macro_export]
macro_rules! svg_logos {
    ($each:ident) => {
        $each! {
            "spar" 0xffffff 30.,
            "petrol" 0xee1d23 38.,
            "mol" 0xffffff 34.,
            "shell" 0xffffff 29.,
            "mcdonalds" 0xd91e18 26.,
            "lidl" 0x0050aa 40.,
            "hofer" 0xffffff 34.,
            "mercator" 0xffffff 37.,
            "google" 0xffffff 24.,
            "pia" 0xf8f8f9 33.,
            "posta" 0xffd500 33.,
            "patricks" 0x103f31 31.,
            "apple" 0xffffff 24.,
            "anthropic" 0xf0eee6 24.,
            "nvidia" 0xffffff 30.,
            "tsmc" 0xffffff 36.,
            "vanguard" 0xffffff 21.,
            "ishares" 0xffffff 24.,
            "openai" 0xffffff 25.,
            "netflix" 0x080808 26.,
            "spotify" 0x101010 31.,
            "dm" 0xffffff 30.,
            "ikea" 0x0058ab 35.,
            "starbucks" 0xffffff 40.,
            "hm" 0xffffff 31.,
            "1001dar" 0x201b18 30.,
            "shape-house" 0x000000 24.,
            "parakeet-ai" 0xffffff 32.,
            "s-sushi" 0x201c1c 34.,
            "paketomat" 0x30251e 30.,
            "kiko" 0x000000 36.
        }
    };
}

/// Bitmap logos that lie on a tile of their own colour.
#[macro_export]
macro_rules! png_logos {
    ($each:ident) => {
        $each! {
            "disney", "springer", "loccitane", "billa", "bipa", "atelierrebul", "bagsandmore",
            "bigbang", "continente", "cafeplusco", "gls-group", "grok", "booking",
            "jackandjoe", "kfc", "normal", "pohorska-kavarna", "pandaparken", "pingodoce",
            "smashljubljana", "merkur", "stuk", "yauya", "e-leclerc", "buns", "lush", "furs",
            "whsmith", "dhiffushi", "stone", "prokarting", "turkish-airlines", "wolt",
            "hetzner", "easypark", "ryanair", "proteini", "mimovrste", "mueller", "notino",
            "gymshark", "zara", "dream-gym", "vevericka"
        }
    };
}

/// Square artwork with its own background, which fills the tile.
#[macro_export]
macro_rules! tile_logos {
    ($each:ident) => {
        $each! {
            "airalo", "aldi", "ale-hop", "amazon", "anomaly", "arriva", "asfinag",
            "automatic-servis", "avolta", "aws", "azm", "barca-store", "bauhaus",
            "bens-cookies", "bunkergym", "burger-house", "burger-king", "cacao", "carrefour",
            "casa-del-nonno", "centimeter", "chutys", "claude", "clever-fit", "conad",
            "condis", "costa", "crai", "cursor", "dars", "dfyne", "douglas", "drivalia", "eni",
            "etihad", "eurospin", "eventim", "five-guys", "franck", "freenow", "fudo", "gen-i",
            "gmt", "hac", "harvey-norman", "headout", "heinemann", "jysk", "ksisters",
            "loterija", "marks-spencer", "marprom", "mercadona", "moderna-galerija", "moemax",
            "muji", "myprotein", "namecheap", "np-krka", "parallels", "parktherme", "relay",
            "riot", "sephora", "sinsay", "snaga", "sorbillo", "staninvest", "stradivarius",
            "studentski-servis", "stylevana", "swarovski", "tedi", "telemach", "tesco",
            "tezenis", "tfl", "the-alchemist", "the-sushi-co", "tortilla", "triglav",
            "trueqrcode", "tus", "univerza-mb", "vapiano", "vercel", "viator", "vueling",
            "wagamama", "wok-to-walk", "xiaomi", "zalando"
        }
    };
}

/// The file of each coin, its ticker and its name.
#[macro_export]
macro_rules! coin_logos {
    ($each:ident) => {
        $each! {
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
            "dydx" "DYDX" "dYdX"
        }
    };
}

macro_rules! rows {
    ($($name:literal $color:literal $width:literal),*) => { &[$(($name, $color, $width)),*] };
}
macro_rules! names {
    ($($name:literal),*) => { &[$($name),*] };
}
macro_rules! tickers {
    ($($file:literal $ticker:literal $name:literal),*) => { &[$(($file, $ticker, $name)),*] };
}

const SVG: &[(&str, u32, f32)] = svg_logos!(rows);
const PNG: &[&str] = png_logos!(names);
const TILES: &[&str] = tile_logos!(names);
const COINS: &[(&str, &str, &str)] = coin_logos!(tickers);
/// Logos that lie outside the merchant artwork.
const OTHER: &[(&str, u32, f32)] = &[
    ("otp", 0xffffff, 40.),
    ("revolut", 0xffffff, 40.),
    ("lang-schwarz", 0xffffff, 27.),
    ("trade-republic", 0xffffff, 34.),
];

/// How a logo lies on a tile of 40 by 40.
#[derive(Debug, PartialEq)]
pub struct Logo {
    pub name: &'static str,
    /// None for artwork that brings its own background.
    pub background: Option<u32>,
    pub width: f32,
    pub height: f32,
    pub vector: bool,
}

pub fn logo(name: &str) -> Option<Logo> {
    if let Some(&(name, color, width)) = SVG.iter().chain(OTHER).find(|row| row.0 == name) {
        return Some(Logo {
            name,
            background: Some(color),
            width,
            height: width,
            vector: true,
        });
    }
    if let Some(&name) = TILES.iter().find(|tile| **tile == name) {
        return Some(Logo {
            name,
            background: None,
            width: 40.,
            height: 40.,
            vector: false,
        });
    }
    let &name = PNG.iter().find(|png| **png == name)?;
    // Smaller than the tile, on the colour of the artwork. Matching the image
    // edges avoids a white halo under the antialiased corners.
    let (color, width, height) = match name {
        "grok" => (0x040404, 36., 36.),
        "buns" => (0x161719, 36., 33.5),
        "lush" => (0x080808, 32., 8.5),
        "bagsandmore" | "smashljubljana" => (0x000000, 40., 40.),
        "booking" => (0x003b95, 40., 40.),
        "disney" => (0xfaf9f6, 40., 40.),
        _ => (0xffffff, 40., 40.),
    };
    Some(Logo {
        name,
        background: Some(color),
        width,
        height,
        vector: false,
    })
}

/// The file and name of a coin, by its ticker.
pub fn coin(ticker: &str) -> Option<(&'static str, &'static str)> {
    let found = COINS.iter().find(|coin| coin.1 == ticker)?;
    Some((found.0, found.2))
}

/// The name of a known coin, else what the exchange calls it.
pub fn coin_name(ticker: &str) -> &str {
    coin(ticker).map_or(ticker, |(_, name)| name)
}

/// Up to two first letters.
pub fn initials(title: &str) -> Option<String> {
    let initials: String = title
        .split_whitespace()
        .filter_map(|s| s.chars().next())
        .filter(|c| c.is_alphabetic())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    (!initials.is_empty()).then_some(initials)
}

/// What one tile shows.
#[derive(Debug, PartialEq)]
pub enum Icon<'a> {
    Logo(&'static str),
    /// Letters on a tint of the category.
    Initials(String, &'a str),
    /// A line drawing from `symbol`, on no tile.
    Symbol(&'a str),
}

/// A company or a fund. Without a logo it gets its initials.
pub fn company_icon(name: &str) -> Icon<'static> {
    if let Some(logo) = merchant::company(name).filter(|l| logo(l).is_some()) {
        return Icon::Logo(logo);
    }
    initials(name).map_or(Icon::Symbol("Transfer"), |letters| {
        Icon::Initials(letters, "Other")
    })
}

/// Whoever was paid, or a bank by its id.
pub fn payee_icon<'a>(title: &str, category: &'a str) -> Icon<'a> {
    if let Some(found) = merchant::identify(title).and_then(|m| logo(m.logo)) {
        return Icon::Logo(found.name);
    }
    if title == "ATM withdrawal" {
        return Icon::Symbol("ATM");
    }
    let named = matches!(category, "Other" | "People") && !matches!(title, "Debit" | "Credit");
    named
        .then(|| initials(title))
        .flatten()
        .map_or(Icon::Symbol(category), |letters| {
            Icon::Initials(letters, category)
        })
}

/// The icon of a payment that is not a transfer between the user's own accounts.
/// Those have a `route`, which shows both ends.
pub fn payment_icon(e: &Transaction) -> Option<Icon<'_>> {
    Some(match e.mark {
        _ if e.route.is_some() => return None,
        Mark::Card => return None,
        Mark::Shares => company_icon(&e.label),
        Mark::Bank(name) => payee_icon(name, "Bank"),
        Mark::Payee => payee_icon(&e.name, &e.category),
    })
}

/// The line drawing of a category or control, as an SVG path of 24 by 24.
pub fn symbol(name: &str) -> &'static str {
    match name {
        "Groceries" => "M3 9h18l-2 11H5z M7 9l3-6 M17 9l-3-6 M9 13v3 M15 13v3",
        "Dining" => "M4 3v5q0 3 3 3t3-3V3 M7 3v18 M19 21V3q-5 3-5 11h5",
        "Transport" => "M4 11l2-6h12l2 6v8H4z M4 11h16 M7 15h1 M16 15h1 M6 19v2 M18 19v2",
        "Fuel" => {
            "M3 21h12 M5 21V4h9v17 M5 11h9 M14 13h2q1 0 1 1v3a2 2 0 0 0 4 0V8l-3-3 M21 9h-2v2h2"
        }
        "Shopping" => "M4 8h16l1 13H3z M9 10V6a3 3 0 0 1 6 0v4",
        "Taxes" => "M4 3h16v18l-4-2-4 2-4-2-4 2Z M9 15l6-8 M9 8h.1 M15 14h.1",
        "Bills" => "M5 3h14v18l-4-2-3 2-3-2-4 2z M9 8h6 M9 12h4",
        "Subscriptions" => "M3 11a9 9 0 0 1 16-5l2 3m0-5v5h-5 M21 13a9 9 0 0 1-16 5l-2-3m0 5v-5h5",
        "Travel" => "M3 10l7-1 1-6q1-2 2 0l1 6 7 1v3l-7-1-1 6 3 2v1H8v-1l3-2-1-6-7 1z",
        "Health" => "M9 3h6v6h6v6h-6v6H9v-6H3V9h6z",
        "Entertainment" => "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0 M10 8l6 4-6 4z",
        "ATM" => "M4 10H2V3H22V10H20 M5 7H19 M7 7V21H17V7 M10 15a2 2 0 1 0 4 0a2 2 0 1 0-4 0",
        "Cash" => "M2 5h20v14H2z M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0 M5 12h.2 M19 12h.2",
        "People" => {
            "M13 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0 M2 21v-1a6 6 0 0 1 6-6h2a6 6 0 0 1 6 6v1 M16 4a4 4 0 0 1 0 8 M18 14.500a6 6 0 0 1 4 5.500v1"
        }
        "Bank" => "M2 9l10-6 10 6H2 M5 12v6 M12 12v6 M19 12v6 M2 21h20",
        "Forward" => "M9 6l6 6-6 6",
        "Lock" => {
            "M7 10V7a5 5 0 1 1 10 0v3 M6 10h12q2 0 2 2v7q0 2-2 2H6q-2 0-2-2v-7q0-2 2-2 M12 14v3"
        }
        "Phone" => "M9 2.500h6q3 0 3 3v13q0 3-3 3H9q-3 0-3-3v-13q0-3 3-3 M10.700 18.500h2.600",
        "Fingerprint" => {
            "M6 19c1-2.2 1.4-4.5 1.4-7a4.6 4.6 0 0 1 9.2 0c0 2.6-.2 5-.9 7.4 M12 11.6c0 3.4-.4 6.2-1.6 9 M3.6 15.5c.4-1.3.6-2.3.6-3.5a7.8 7.8 0 0 1 13.3-5.5 M19.5 9.5c.4 2.2.4 4.6 0 7"
        }
        "Pin" => "M5 6h14q2 0 2 2v8q0 2-2 2H5q-2 0-2-2V8q0-2 2-2 M8 12h.1 M12 12h.1 M16 12h.1",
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_logo_has_its_file() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        for (name, ..) in SVG {
            assert!(
                assets.join(format!("merchants/{name}.svg")).is_file(),
                "{name}"
            );
        }
        for name in PNG.iter().chain(TILES) {
            assert!(
                assets.join(format!("merchants/{name}.png")).is_file(),
                "{name}"
            );
        }
        for (file, ..) in COINS {
            assert!(assets.join(format!("coins/{file}.svg")).is_file(), "{file}");
        }
    }

    #[test]
    fn a_payee_gets_a_logo_else_letters_else_its_category() {
        assert_eq!(payee_icon("Lidl", "Groceries"), Icon::Logo("lidl"));
        assert_eq!(
            payee_icon("Ana Novak", "People"),
            Icon::Initials("AN".into(), "People")
        );
        assert_eq!(payee_icon("Debit", "Other"), Icon::Symbol("Other"));
        assert_eq!(payee_icon("Some Cafe", "Dining"), Icon::Symbol("Dining"));
        assert_eq!(payee_icon("ATM withdrawal", "Cash"), Icon::Symbol("ATM"));
    }
}
