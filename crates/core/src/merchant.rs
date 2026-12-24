//! Local merchant aliases. Never send statement text to a logo provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merchant {
    pub name: &'static str,
    pub logo: &'static str,
    pub category: &'static str,
}

/// The logo of a company whose shares are held. A company is not a shop, so
/// this gives no name or category.
pub fn company(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    name.split(|c: char| !c.is_alphanumeric())
        .find_map(|word| match word {
            "anthropic" => Some("anthropic"),
            "nvidia" => Some("nvidia"),
            "tsmc" => Some("tsmc"),
            "disney" => Some("disney"),
            "vanguard" => Some("vanguard"),
            "ishares" => Some("ishares"),
            _ => None,
        })
        .or_else(|| identify(&name).map(|m| m.logo))
}

pub fn identify(title: &str) -> Option<Merchant> {
    let normalized = title.to_lowercase().replace(['\'', '’'], "");
    let words = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    // These two only leave a reference number on the statement.
    match words.as_slice() {
        [code, "2102" | "2107", "maribor"]
            if code.len() == 5 && code.bytes().all(|b| b.is_ascii_digit()) =>
        {
            return Some(Merchant {
                name: "Pošta Slovenije",
                logo: "posta",
                category: "Other",
            });
        }
        [code] if code.len() == 16 && code.starts_with("thy0000000") && code.is_ascii() => {
            return Some(Merchant {
                name: "Turkish Airlines",
                logo: "turkish-airlines",
                category: "Travel",
            });
        }
        _ => {}
    }
    // Wallet prefixes identify a payment method, not the store.
    for (i, &word) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or("");
        let (name, logo, category) = match word {
            "porsche" if next == "maribor" => ("Porsche Maribor", "pia", "Transport"),
            "porsche" if next == "inter" && words.get(i + 2) == Some(&"auto") => {
                ("Porsche Inter Auto", "pia", "Transport")
            }
            "lekarna" if matches!(next, "springer" | "špringer") => {
                ("Lekarna Špringer", "springer", "Health")
            }
            "loccitane" => ("L’Occitane", "loccitane", "Shopping"),
            "l" if next == "occitane" => ("L’Occitane", "loccitane", "Shopping"),
            "kiko" if matches!(next, "mb" | "milano" | "europark") => {
                ("KIKO Milano", "kiko", "Shopping")
            }
            "billa" => ("BILLA", "billa", "Groceries"),
            "bipa" => ("BIPA", "bipa", "Shopping"),
            "buns"
                if matches!(
                    &words[i + 1..],
                    ["and", "much", "more", ..] | ["and", "more", ..] | ["more", ..]
                ) =>
            {
                ("Buns and More", "buns", "Dining")
            }
            "lush" if next == "international" || words.len() == 1 => ("LUSH", "lush", "Shopping"),
            "furs" if i == 0 => ("FURS", "furs", "Taxes"),
            "finančna" | "financna" if next == "uprava" => ("FURS", "furs", "Taxes"),
            "cf" if next == "fitness" => ("Shape House", "shape-house", "Health"),
            "shape" if next == "house" => ("Shape House", "shape-house", "Health"),
            "dream" if next == "gym" => ("Dream Gym", "dream-gym", "Health"),
            // The company that runs the gym.
            "sd" if next == "drim" && words.get(i + 2) == Some(&"tim") => {
                ("Dream Gym", "dream-gym", "Health")
            }
            "vevericka" | "veverička" => ("Veverička", "vevericka", "Entertainment"),
            "trade" if next == "republic" => ("Trade Republic", "trade-republic", "Transfer"),
            "hetzner" => ("Hetzner", "hetzner", "Subscriptions"),
            "easypark" => ("EasyPark", "easypark", "Transport"),
            "ryanair" => ("Ryanair", "ryanair", "Travel"),
            "proteini" if next == "si" => ("Proteini.si", "proteini", "Shopping"),
            "mimovrste" => ("Mimovrste", "mimovrste", "Shopping"),
            "mueller" | "müller" => ("Müller", "mueller", "Shopping"),
            "notino" => ("Notino", "notino", "Shopping"),
            "gymshark" => ("Gymshark", "gymshark", "Shopping"),
            "zara" => ("Zara", "zara", "Shopping"),
            "hm" if next.starts_with("si") || words.len() == 1 => ("H&M", "hm", "Shopping"),
            "h" if next == "m" => ("H&M", "hm", "Shopping"),
            "interspar" => ("INTERSPAR", "spar", "Groceries"),
            "spar" | "eurospar" => ("SPAR", "spar", "Groceries"),
            "hofer" => ("Hofer", "hofer", "Groceries"),
            "lidl" => ("Lidl", "lidl", "Groceries"),
            "mercator" => ("Mercator", "mercator", "Groceries"),
            "petrol" => ("Petrol", "petrol", "Fuel"),
            "mol" => ("MOL", "mol", "Fuel"),
            "shell" => ("Shell", "shell", "Fuel"),
            "mcdonalds" | "mcdonald" | "mcd" => ("McDonald’s", "mcdonalds", "Dining"),
            "mc" if matches!(next, "donalds" | "donald") => ("McDonald’s", "mcdonalds", "Dining"),
            // The company that runs the restaurants in Slovenia.
            "alpe" if next == "panon" => ("McDonald’s", "mcdonalds", "Dining"),
            "starbucks" => ("Starbucks", "starbucks", "Dining"),
            "paketomat" if next == "lan" || words.len() == 1 => {
                ("Paketomat", "paketomat", "Shopping")
            }
            "s" if next == "sushi" => ("S Sushi", "s-sushi", "Dining"),
            "wolt" => ("Wolt", "wolt", "Dining"),
            "dm" => ("dm", "dm", "Shopping"),
            "ikea" => ("IKEA", "ikea", "Shopping"),
            "openai" | "chatgpt" => ("OpenAI", "openai", "Subscriptions"),
            "spotify" => ("Spotify", "spotify", "Subscriptions"),
            "netflix" => ("Netflix", "netflix", "Subscriptions"),
            "apple" if next != "pay" => (
                "Apple",
                "apple",
                if matches!(next, "com" | "icloud" | "music") {
                    "Subscriptions"
                } else {
                    "Shopping"
                },
            ),
            "google" if next != "pay" => ("Google", "google", "Subscriptions"),
            _ => match &words[i..] {
                ["pro", "92", ..]
                | ["pro92", ..]
                | ["1001", "dar", ..]
                | ["1001dar", ..]
                | ["tisoč", "in", "en", "dar", ..] => ("1001 Dar", "1001dar", "Shopping"),
                ["patricks", "pub", ..] => ("Patrick’s Pub", "patricks", "Dining"),
                ["pošta", "slovenije", ..] => ("Pošta Slovenije", "posta", "Other"),
                ["turkish", "airlines", ..] => ("Turkish Airlines", "turkish-airlines", "Travel"),
                ["apple", "pay", "top", "up", ..] => ("Apple Pay top-up", "apple", "Transfer"),
                ["whsmith", ..] | ["wh", "smith", ..] => ("WHSmith", "whsmith", "Shopping"),
                ["dhiffushi", "inn", ..] => ("Dhiffushi Inn", "dhiffushi", "Travel"),
                ["aanu", "restaurant", ..] => ("Aanu Restaurant & Bar", "stone", "Dining"),
                ["prokarting", ..] => ("Prokarting", "prokarting", "Entertainment"),
                // The name Momoni gives the INR at the end of a transfer.
                ["otp", "inr"] => ("OTP INR", "otp", "Transfer"),
                ["otp", "banka", ..] => ("OTP banka", "otp", "Bank"),
                ["revolut", ..] => ("Revolut", "revolut", "Bank"),
                ["atelier", "rebul", ..] => ("Atelier Rebul", "atelierrebul", "Shopping"),
                ["bags", "more", ..] | ["bags", "and", "more", ..] => {
                    ("Bags & More", "bagsandmore", "Shopping")
                }
                ["big", "bang", ..] => ("Big Bang", "bigbang", "Shopping"),
                ["continente", ..] => ("Continente", "continente", "Groceries"),
                ["cafe", "co", ..] | ["café", "co", ..] => ("café+co", "cafeplusco", "Dining"),
                ["gls", ..]
                | ["general", "logistic", "syste", ..]
                | ["general", "logistics", "systems", ..] => ("GLS", "gls-group", "Shopping"),
                ["grok", ..] => ("Grok", "grok", "Subscriptions"),
                ["booking", "com", ..] => ("Booking.com", "booking", "Travel"),
                ["jack", "joe", ..] | ["jack", "and", "joe", ..] => {
                    ("Jack & Joe", "jackandjoe", "Dining")
                }
                ["kfc", ..] => ("KFC", "kfc", "Dining"),
                ["normal", "loule", ..] | ["normal"] => ("NORMAL", "normal", "Shopping"),
                ["pohorska", "kavarna", ..] => ("Pohorska Kavarna", "pohorska-kavarna", "Dining"),
                ["panda", "parken", ..] => ("Panda Parken", "pandaparken", "Transport"),
                ["pingo", "doce", ..] => ("Pingo Doce", "pingodoce", "Groceries"),
                ["smash", "ljubljana", ..] => ("Smash Ljubljana", "smashljubljana", "Dining"),
                ["merkur", ..] => ("Merkur", "merkur", "Shopping"),
                ["stuk", "org", ..]
                | ["štuk", ..]
                | ["zavod", "studentska", "komun", ..]
                | ["zavod", "študentska", "komuna", ..] => ("ŠTUK", "stuk", "Entertainment"),
                ["yauya", "patisserie", ..] => ("Yauya Patisserie", "yauya", "Dining"),
                ["parakeetai", ..] => ("ParakeetAI", "parakeet-ai", "Subscriptions"),
                ["rudnidis", ..] | ["e", "leclerc", ..] => ("E.Leclerc", "e-leclerc", "Groceries"),
                _ => continue,
            },
        };
        return Some(Merchant {
            name,
            logo,
            category,
        });
    }
    None
}

/// Words a bank writes about a card payment before it knows the shop.
const CARD_WORDS: &[&str] = &[
    "pos",
    "terminal",
    "nakup",
    "placilo",
    "plačilo",
    "kartica",
    "kartice",
    "kartico",
    "karta",
    "card",
    "debit",
    "purchase",
    "payment",
    "visa",
    "mastercard",
    "maestro",
    "rezervacija",
    "avtorizacija",
    "pending",
    "eur",
    "ref",
];

/// Statement text that names no shop, such as "POS terminal".
pub fn is_nameless(title: &str) -> bool {
    identify(title).is_none()
        && !title
            .to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .any(|w| w.chars().count() > 2 && !CARD_WORDS.contains(&w))
}

/// What OTP calls every card payment that it has not booked.
pub fn is_card_payment(title: &str) -> bool {
    title.trim().eq_ignore_ascii_case("POS terminal")
}

pub fn display(title: &str) -> &str {
    if is_card_payment(title) {
        return "Card payment";
    }

    identify(title).map_or(title, |m| m.name)
}

#[test]
fn a_card_terminal_is_not_a_shop() {
    assert_eq!(display("POS terminal"), "Card payment");
    for raw in ["POS terminal", "NAKUP 23.12.2026", "Visa 1234 EUR", ""] {
        assert!(is_nameless(raw), "{raw}");
    }
    for raw in ["POS HOFER", "NAKUP 23.12. PEKARNA", "H&M"] {
        assert!(!is_nameless(raw), "{raw}");
    }
}

#[test]
fn matches_bank_descriptors_without_substring_matches() {
    for (raw, expected) in [
        ("CF Fitness d.o.o.", "Shape House"),
        ("CF FITNESS", "Shape House"),
        ("HM SI0205", "H&M"),
        ("MUeLLER MARIBOR", "Müller"),
        ("Hetzner Online GmbH", "Hetzner"),
        ("Trade Republic Bank", "Trade Republic"),
        ("NAKUP INTERSPAR LJ", "INTERSPAR"),
        ("APPLE PAY *SPAR 133", "SPAR"),
        ("Mc Donald's 97", "McDonald’s"),
        ("MCDONALD’S", "McDonald’s"),
        ("Alpe Panon PE MS", "McDonald’s"),
        ("ALPE-PANON D.O.O.", "McDonald’s"),
        ("SumUp  *SD DRIM TIM", "Dream Gym"),
        ("Dream Gym", "Dream Gym"),
        ("NYX*VEVERICKA", "Veverička"),
        ("Veverička", "Veverička"),
        ("Petrol BS", "Petrol"),
        ("BS MOL SI", "MOL"),
        ("SHELL/123", "Shell"),
    ] {
        assert_eq!(display(raw), expected);
    }
    for raw in [
        "THY",
        "SumUp  *SD",
        "DRIM TIM",
        "12345-2107 Ljubljana",
        "12345-2101 MARIBOR",
        "SPARKASSE",
        "MOLINO",
        "Google Pay",
        "SHELLFISH",
        "Apple Pay",
    ] {
        assert_eq!(identify(raw), None);
    }
}

#[test]
fn slovenian_descriptors_keep_their_logo_after_normalization() {
    for (title, name, logo, category) in [
        (
            "PORSCHE INTER AUTO D.O.O.",
            "Porsche Inter Auto",
            "pia",
            "Transport",
        ),
        ("LEKARNA SPRINGER", "Lekarna Špringer", "springer", "Health"),
        ("L OCCITANE", "L’Occitane", "loccitane", "Shopping"),
        ("KIKO MB EUROPARK", "KIKO Milano", "kiko", "Shopping"),
        ("BILLA DANKT 001", "BILLA", "billa", "Groceries"),
        ("BIPA DANKT 002", "BIPA", "bipa", "Shopping"),
        ("PAKETOMAT LAN", "Paketomat", "paketomat", "Shopping"),
        ("PORSCHE MARIBOR", "Porsche Maribor", "pia", "Transport"),
        ("S SUSHI", "S Sushi", "s-sushi", "Dining"),
        ("S-Sushi", "S Sushi", "s-sushi", "Dining"),
        ("BUNS AND MUCH MORE", "Buns and More", "buns", "Dining"),
        ("LUSH INTERNATIONAL DOO", "LUSH", "lush", "Shopping"),
        (
            "FINANCNA UPRAVA REPUBLIKE SLOVENIJE",
            "FURS",
            "furs",
            "Taxes",
        ),
        ("Finančna uprava RS", "FURS", "furs", "Taxes"),
    ] {
        let expected = Some(Merchant {
            name,
            logo,
            category,
        });
        assert_eq!(identify(title), expected);
        assert_eq!(identify(name), expected);
    }
    assert_eq!(identify("Buns Bakery"), None);
    assert_eq!(identify("Lush Gardens"), None);
}

#[test]
fn additional_brands_match_statement_and_display_names() {
    for (raw, name) in [
        ("PRO-92 D.O.O.", "1001 Dar"),
        ("pro 92 doo", "1001 Dar"),
        ("Patrick's Pub", "Patrick’s Pub"),
        ("12345-2107 MARIBOR", "Pošta Slovenije"),
        ("12345-2102 MARIBOR", "Pošta Slovenije"),
        ("Thy0000000abc123", "Turkish Airlines"),
        ("Apple Pay Top-Up by *1234", "Apple Pay top-up"),
        ("WHSmith", "WHSmith"),
        ("Aanu Restaurant & Bar", "Aanu Restaurant & Bar"),
        ("Dhiffushi Inn Sea View", "Dhiffushi Inn"),
        ("PROKARTING D.O.O.", "Prokarting"),
        ("OTP BANKA D.D.", "OTP banka"),
        ("Revolut**1234*", "Revolut"),
        ("ZAVOD STUDENTSKA KOMUN", "ŠTUK"),
        ("JACK&JOE LIMBUS", "Jack & Joe"),
        ("Hotel at Booking.com", "Booking.com"),
        ("atelier rebul", "Atelier Rebul"),
        ("bags more", "Bags & More"),
        ("big bang", "Big Bang"),
        ("continente", "Continente"),
        ("cafe co", "café+co"),
        ("gls", "GLS"),
        ("grok", "Grok"),
        ("booking com", "Booking.com"),
        ("jack joe", "Jack & Joe"),
        ("kfc", "KFC"),
        ("normal loule", "NORMAL"),
        ("pohorska kavarna", "Pohorska Kavarna"),
        ("panda parken", "Panda Parken"),
        ("pingo doce", "Pingo Doce"),
        ("smash ljubljana", "Smash Ljubljana"),
        ("merkur", "Merkur"),
        ("stuk org", "ŠTUK"),
        ("yauya patisserie", "Yauya Patisserie"),
        ("PARAKEETAI d.o.o.", "ParakeetAI"),
        ("rudnidis", "E.Leclerc"),
    ] {
        assert_eq!(display(raw), name);
        assert_eq!(identify(raw), identify(name), "{name}");
    }
}

#[test]
fn companies_have_a_logo_without_becoming_shops() {
    for (name, logo) in [
        ("Anthropic", "anthropic"),
        ("NVIDIA", "nvidia"),
        ("TSMC (ADR)", "tsmc"),
        ("Walt Disney", "disney"),
        ("Apple", "apple"),
        ("Vanguard S&P 500 (VUAA)", "vanguard"),
        ("iShares Core MSCI World", "ishares"),
    ] {
        assert_eq!(company(name), Some(logo));
    }
    assert_eq!(company("Core MSCI World"), None);
    assert_eq!(identify("NVIDIA"), None);
}
