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
        // The company that runs e-Študentski Servis.
        ["šs" | "ss", "d", "o", "o"] | ["e", "študentski" | "studentski", "servis"] => {
            return Some(Merchant {
                name: "e-Študentski Servis",
                logo: "studentski-servis",
                category: "Other",
            });
        }
        _ => {}
    }
    // Some brands are also first names or common words. Those need more proof.
    let alone = words.len() == 1;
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
                    ["and", "much", "more", ..] | ["and", "more" | "morewl", ..] | ["more", ..]
                ) =>
            {
                ("Buns and More", "buns", "Dining")
            }
            "lush" if matches!(next, "international" | "vosendorf") || words.len() == 1 => {
                ("LUSH", "lush", "Shopping")
            }
            "furs" if i == 0 => ("FURS", "furs", "Taxes"),
            "finančna" | "financna" if next == "uprava" => ("FURS", "furs", "Taxes"),
            "cf" if next == "fitness" => ("Shape House", "shape-house", "Health"),
            "shape" if next == "house" => ("Shape House", "shape-house", "Health"),
            "dream" if next == "gym" => ("Dream Gym", "dream-gym", "Health"),
            // The company that runs the gym.
            "sd" if next == "drim" && words.get(i + 2) == Some(&"tim") => {
                ("Dream Gym", "dream-gym", "Health")
            }
            "športno" | "sportno"
                if matches!(next, "društvo" | "drustvo")
                    && matches!(words.get(i + 2), Some(&("drim" | "dri"))) =>
            {
                ("Dream Gym", "dream-gym", "Health")
            }
            "bunkergym" => ("Bunker Gym", "bunkergym", "Health"),
            "bunker" if next == "gym" => ("Bunker Gym", "bunkergym", "Health"),
            "clever" if next == "fit" => ("clever fit", "clever-fit", "Health"),
            "myprotein" => ("Myprotein", "myprotein", "Shopping"),
            "telemach" => ("Telemach", "telemach", "Bills"),
            "gen" if i == 0 && next == "i" => ("GEN-I", "gen-i", "Bills"),
            "staninvest" => ("Staninvest", "staninvest", "Bills"),
            "snaga" if alone || i > 0 && words[i - 1] == "podjetje" => ("Snaga", "snaga", "Bills"),
            "marprom" | "marpromdoo" => ("Marprom", "marprom", "Transport"),
            "arriva" => ("Arriva", "arriva", "Transport"),
            "tfl" => ("Transport for London", "tfl", "Transport"),
            "transport" if next == "for" && words.get(i + 2) == Some(&"london") => {
                ("Transport for London", "tfl", "Transport")
            }
            "freenow" => ("FREENOW", "freenow", "Transport"),
            "drivalia" => ("Drivalia", "drivalia", "Transport"),
            "dars" => ("DARS", "dars", "Transport"),
            "azm" if i == 0 => ("Autocesta Zagreb–Macelj", "azm", "Transport"),
            "autocesta" if next == "zagreb" => ("Autocesta Zagreb–Macelj", "azm", "Transport"),
            "eni" if alone || i == 0 && next.bytes().all(|b| b.is_ascii_digit()) => {
                ("Eni", "eni", "Fuel")
            }
            "etihad" | "etihadair" => ("Etihad Airways", "etihad", "Travel"),
            "vueling" => ("Vueling", "vueling", "Travel"),
            "airalo" => ("Airalo", "airalo", "Travel"),
            "viator" => ("Viator", "viator", "Travel"),
            "headout" => ("Headout", "headout", "Travel"),
            "cursor" if alone || next == "ai" => ("Cursor", "cursor", "Subscriptions"),
            "claude" if alone || next == "ai" => ("Claude", "claude", "Subscriptions"),
            "vercel" => ("Vercel", "vercel", "Subscriptions"),
            "aws" => ("AWS", "aws", "Subscriptions"),
            "parallels" => ("Parallels", "parallels", "Subscriptions"),
            "namecheap" => ("Namecheap", "namecheap", "Subscriptions"),
            "name" if next == "cheap" => ("Namecheap", "namecheap", "Subscriptions"),
            "trueqrcode" => ("TrueQRCode", "trueqrcode", "Subscriptions"),
            "riot" if alone || next == "games" => ("Riot Games", "riot", "Entertainment"),
            "eventim" => ("Eventim", "eventim", "Entertainment"),
            "loterija" if next == "slovenije" => {
                ("Loterija Slovenije", "loterija", "Entertainment")
            }
            "amazon" => ("Amazon", "amazon", "Shopping"),
            "zalando" => ("Zalando", "zalando", "Shopping"),
            "zala" if next == "ndo" => ("Zalando", "zalando", "Shopping"),
            // A name as well, so it needs the number of the shop.
            "tedi" if alone || i > 0 && words[i - 1].bytes().all(|b| b.is_ascii_digit()) => {
                ("TEDi", "tedi", "Shopping")
            }
            "jysk" => ("JYSK", "jysk", "Shopping"),
            "bauhaus" => ("BAUHAUS", "bauhaus", "Shopping"),
            "moemax" | "mömax" => ("mömax", "moemax", "Shopping"),
            "harveynorman" => ("Harvey Norman", "harvey-norman", "Shopping"),
            "harvey" if next == "norman" => ("Harvey Norman", "harvey-norman", "Shopping"),
            "xiaomi" => ("Xiaomi", "xiaomi", "Shopping"),
            "stradivarius" => ("Stradivarius", "stradivarius", "Shopping"),
            "sinsay" => ("Sinsay", "sinsay", "Shopping"),
            "tezenis" => ("Tezenis", "tezenis", "Shopping"),
            "swarovski" => ("Swarovski", "swarovski", "Shopping"),
            "sephora" => ("Sephora", "sephora", "Shopping"),
            "douglas" if alone || next == "maribor" => ("Douglas", "douglas", "Shopping"),
            "marks" if next == "spencer" => ("Marks & Spencer", "marks-spencer", "Shopping"),
            "muji" => ("MUJI", "muji", "Shopping"),
            "dfyne" => ("DFYNE", "dfyne", "Shopping"),
            "stylevana" => ("Stylevana", "stylevana", "Shopping"),
            "ksisters" => ("Ksisters", "ksisters", "Shopping"),
            "alehop" => ("ALE-HOP", "ale-hop", "Shopping"),
            "ale" if next == "hop" => ("ALE-HOP", "ale-hop", "Shopping"),
            "barca" if next == "store" => ("Barça Store", "barca-store", "Shopping"),
            "barça" if next == "store" => ("Barça Store", "barca-store", "Shopping"),
            "avolta" | "wdfg" => ("Avolta", "avolta", "Shopping"),
            "heinemann" if next == "duty" || i > 0 && words[i - 1] == "free" => {
                ("Heinemann Duty Free", "heinemann", "Shopping")
            }
            "relay" if alone || i == 0 && matches!(next, "arrival" | "plaza") => {
                ("RELAY", "relay", "Shopping")
            }
            "gmt" if alone || next == "pe" => ("GMT", "gmt", "Shopping"),
            "eurospin" => ("Eurospin", "eurospin", "Groceries"),
            "tuš" | "tus" if alone || matches!(next, "express" | "supermarket" | "market") => {
                ("Tuš", "tus", "Groceries")
            }
            "aldi" => ("ALDI", "aldi", "Groceries"),
            "tesco" => ("Tesco", "tesco", "Groceries"),
            "mercadona" => ("Mercadona", "mercadona", "Groceries"),
            "conad" => ("Conad", "conad", "Groceries"),
            "carrefour" => ("Carrefour", "carrefour", "Groceries"),
            "condis" => ("Condis", "condis", "Groceries"),
            "crai" if alone => ("CRAI", "crai", "Groceries"),
            "franck" if alone || next == "d" => ("Franck", "franck", "Dining"),
            "chutys" => ("Chuty’s", "chutys", "Dining"),
            "fudo" if alone => ("Fudo", "fudo", "Dining"),
            "costa" if next == "coffee" => ("Costa Coffee", "costa", "Dining"),
            "wagamama" => ("wagamama", "wagamama", "Dining"),
            "vapiano" => ("Vapiano", "vapiano", "Dining"),
            "tortilla" if alone || next == "greenwich" => ("Tortilla", "tortilla", "Dining"),
            "sorbillo" => ("Gino Sorbillo", "sorbillo", "Dining"),
            "centimeter" => ("Centimeter", "centimeter", "Dining"),
            "anomaly" if alone => ("Anomaly", "anomaly", "Subscriptions"),
            // The company that runs the restaurant.
            "gtr" if next == "d" => ("Casa del Nonno", "casa-del-nonno", "Dining"),
            "cacao" if alone || next == "ljubljana" => ("Cacao", "cacao", "Dining"),
            "parktherme" => ("Parktherme Bad Radkersburg", "parktherme", "Entertainment"),
            "turkish" if next.starts_with("airl") => {
                ("Turkish Airlines", "turkish-airlines", "Travel")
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
                ["pošta", "slovenije", ..] | ["posta", "2101" | "2107", "maribor"] => {
                    ("Pošta Slovenije", "posta", "Other")
                }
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
                ["big", "bang", ..] | ["bigbang", ..] => ("Big Bang", "bigbang", "Shopping"),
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
                ["digitale", "vignette", ..] | ["asfinag", ..] => {
                    ("ASFINAG", "asfinag", "Transport")
                }
                ["autocesta", "a3", ..] | ["hrvatske", "autoceste", ..] => {
                    ("Hrvatske autoceste", "hac", "Transport")
                }
                ["np", "krka", ..] => ("NP Krka", "np-krka", "Travel"),
                ["moderna", "galerija", ..] => {
                    ("Moderna galerija", "moderna-galerija", "Entertainment")
                }
                ["automatic", "servis", ..] => ("Automatic Servis", "automatic-servis", "Dining"),
                ["burger", "king", ..] => ("Burger King", "burger-king", "Dining"),
                ["burger", "house", "lenart", ..] | ["burger", "house"] => {
                    ("Burger House", "burger-house", "Dining")
                }
                ["casa", "del", "nonno", ..] => ("Casa del Nonno", "casa-del-nonno", "Dining"),
                ["five", "guys", ..] => ("Five Guys", "five-guys", "Dining"),
                ["bens", "cookies", ..] => ("Ben’s Cookies", "bens-cookies", "Dining"),
                ["wok", "to", "walk", ..] => ("Wok to Walk", "wok-to-walk", "Dining"),
                ["the", "sushi", "co", ..] => ("The Sushi Co", "the-sushi-co", "Dining"),
                ["the", "alchemist"] => ("The Alchemist", "the-alchemist", "Dining"),
                ["zavarovalnica", "triglav", ..] => ("Zavarovalnica Triglav", "triglav", "Bills"),
                ["univerza", "v", "mariboru", ..] => {
                    ("Univerza v Mariboru", "univerza-mb", "Other")
                }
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

#[test]
fn brands_from_statements_keep_their_logo_under_their_own_name() {
    for (raw, logo, category) in [
        ("GEN-I, D.O.O.", "gen-i", "Bills"),
        ("TELEMACH SLOVENIJA D.O.O.", "telemach", "Bills"),
        ("STANINVEST D.O.O.", "staninvest", "Bills"),
        ("JAVNO PODJETJE SNAGA, D.O.O.", "snaga", "Bills"),
        ("ZAVAROVALNICA TRIGLAV", "triglav", "Bills"),
        ("ŠS D.O.O.", "studentski-servis", "Other"),
        ("SS D.O.O.", "studentski-servis", "Other"),
        ("UNIVERZA V MARIBORU", "univerza-mb", "Other"),
        ("POSTA 2101 MARIBOR", "posta", "Other"),
        ("ŠPORTNO DRUŠTVO DRIM TIM", "dream-gym", "Health"),
        ("SPORTNO DRUSTVO DRI", "dream-gym", "Health"),
        ("Clever-Fit-Maribor", "clever-fit", "Health"),
        ("BUNKERGYM", "bunkergym", "Health"),
        ("JAVNO PODJETJE MARPROM D.O.O.", "marprom", "Transport"),
        ("Nyx*marpromdoo", "marprom", "Transport"),
        ("IJPP.ARRIVA.SI", "arriva", "Transport"),
        ("Tfl Travel Ch", "tfl", "Transport"),
        ("FREENOW* ABC-2", "freenow", "Transport"),
        ("EVINJETA.DARS.SI", "dars", "Transport"),
        ("AZM ZAPRESIC", "azm", "Transport"),
        ("Digitale Vignette", "asfinag", "Transport"),
        ("Autocesta A3 Bregana", "hac", "Transport"),
        ("DRIVALIA BARCELONA", "drivalia", "Transport"),
        ("Eni 1234", "eni", "Fuel"),
        ("ETIHADAIR 1234567890", "etihad", "Travel"),
        ("VUELING AIRLINES", "vueling", "Travel"),
        ("TURKISH AIRL000000012X", "turkish-airlines", "Travel"),
        ("NP KRKA SKRADIN 10", "np-krka", "Travel"),
        ("Viator *it-1234", "viator", "Travel"),
        ("Www.headout.com", "headout", "Travel"),
        ("Airalo", "airalo", "Travel"),
        ("Cursor, Ai Powered Ide", "cursor", "Subscriptions"),
        ("Claude.ai Subscription", "claude", "Subscriptions"),
        ("Aws Emea", "aws", "Subscriptions"),
        ("NAME-CHEAP.COM* ABCDEF", "namecheap", "Subscriptions"),
        ("CBA*Parallels", "parallels", "Subscriptions"),
        ("Vercel Domains", "vercel", "Subscriptions"),
        ("Trueqrcode.com", "trueqrcode", "Subscriptions"),
        ("Riot*", "riot", "Entertainment"),
        ("Eventim.si", "eventim", "Entertainment"),
        ("Loterija Slovenije, d.d.", "loterija", "Entertainment"),
        ("Moderna-galerija", "moderna-galerija", "Entertainment"),
        ("Parktherme Gasteservic", "parktherme", "Entertainment"),
        ("Www.amazon.* AB12", "amazon", "Shopping"),
        ("Zala ndo Pay", "zalando", "Shopping"),
        ("MyProtein", "myprotein", "Shopping"),
        ("1234 TEDi Lenart", "tedi", "Shopping"),
        ("Jysk D.o.o.", "jysk", "Shopping"),
        ("Bauhaus D.o.o., K.d. 9", "bauhaus", "Shopping"),
        ("MOEMAX MARIBOR", "moemax", "Shopping"),
        ("HARVEYNORMAN.SI", "harvey-norman", "Shopping"),
        ("XIAOMI STORE EUROPARK", "xiaomi", "Shopping"),
        ("Stradivarius.com", "stradivarius", "Shopping"),
        // LPP is the owner of Sinsay here, not the buses in Ljubljana.
        ("LPP SINSAY 1234567", "sinsay", "Shopping"),
        ("Tezenis", "tezenis", "Shopping"),
        ("Swarovski PE Maribor", "swarovski", "Shopping"),
        ("SEPHORA COSMETICOS", "sephora", "Shopping"),
        ("Douglas Maribor", "douglas", "Shopping"),
        ("Marks&spencer Plc Sf", "marks-spencer", "Shopping"),
        ("Muji Oxford Street", "muji", "Shopping"),
        ("Sp Dfyne", "dfyne", "Shopping"),
        ("Pyn*stylevana", "stylevana", "Shopping"),
        ("Ksisters S.r.o.", "ksisters", "Shopping"),
        ("ALEHOP 420 LANZAROTE H", "ale-hop", "Shopping"),
        ("Barca Store Canaletes", "barca-store", "Shopping"),
        ("Avolta LANZAROTE DF CA", "avolta", "Shopping"),
        ("Duty Free Heinemann", "heinemann", "Shopping"),
        ("Relay Plaza T1 T2", "relay", "Shopping"),
        ("GMT PE G.RADGONA", "gmt", "Shopping"),
        ("Lush Vosendorf", "lush", "Shopping"),
        ("WWW.BIGBANG.SI", "bigbang", "Shopping"),
        ("EUROSPIN MARIBOR", "eurospin", "Groceries"),
        ("TUS EXPRESS CELJE", "tus", "Groceries"),
        ("ALDI PLAYA HONDA", "aldi", "Groceries"),
        ("Tesco Stores 1234", "tesco", "Groceries"),
        ("MERCADONA VALTERRA", "mercadona", "Groceries"),
        ("CONAD", "conad", "Groceries"),
        ("CARREFOUR SORRENTO", "carrefour", "Groceries"),
        ("Condis", "condis", "Groceries"),
        ("CRAI", "crai", "Groceries"),
        ("Automatic Servis D.o.o", "automatic-servis", "Dining"),
        ("Int*franck D.d.", "franck", "Dining"),
        ("Buns and MoreWL ToM", "buns", "Dining"),
        ("Burger King LOM 2", "burger-king", "Dining"),
        ("Burger House Lenart", "burger-house", "Dining"),
        ("CHUTYS", "chutys", "Dining"),
        ("FUDO", "fudo", "Dining"),
        ("Costa Coffee", "costa", "Dining"),
        ("Wagamama Limited 123", "wagamama", "Dining"),
        ("Vapiano Gran Via", "vapiano", "Dining"),
        ("Tortilla Greenwich", "tortilla", "Dining"),
        ("GINO SORBILLO ANTICA .", "sorbillo", "Dining"),
        ("CENTIMETER PUNSCH", "centimeter", "Dining"),
        ("Cacao Ljubljana Center", "cacao", "Dining"),
        ("Five Guys Canary Wharf", "five-guys", "Dining"),
        ("Ben's Cookies", "bens-cookies", "Dining"),
        ("wok to walk", "wok-to-walk", "Dining"),
        ("THE SUSHI CO", "the-sushi-co", "Dining"),
        ("THE ALCHEMIST", "the-alchemist", "Dining"),
        ("GTR, d.o.o.", "casa-del-nonno", "Dining"),
        ("Gtr D.o.o.", "casa-del-nonno", "Dining"),
        ("Anomaly", "anomaly", "Subscriptions"),
    ] {
        let found = identify(raw).unwrap_or_else(|| panic!("{raw}"));
        assert_eq!((found.logo, found.category), (logo, category), "{raw}");
        assert_eq!(identify(found.name), Some(found), "{raw}");
    }
    for raw in [
        "ANA TEDI",
        "FRANCK N.",
        "CLAUDE N.",
        "DOUGLAS N.",
        "RIOT CLUB",
        "SMOOTHIE CACAO BAR",
        "BURGER HOUSE BERLIN",
        "LPP LJUBLJANA",
        "AVTO KRKA",
        "ENI KOVAC",
        "SS TRANSPORT",
        "GTR RACING",
        "ANOMALY BAR",
    ] {
        assert_eq!(identify(raw), None, "{raw}");
    }
}
