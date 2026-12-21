//! Local merchant aliases. Never send statement text to a logo provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Merchant {
    pub name: &'static str,
    pub logo: &'static str,
    pub category: &'static str,
}

pub fn identify(title: &str) -> Option<Merchant> {
    let normalized = title.to_lowercase().replace(['\'', '’'], "");
    let words = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    // Wallet prefixes identify a payment method, not the store.
    for (i, &word) in words.iter().enumerate() {
        let next = words.get(i + 1).copied().unwrap_or("");
        let (name, logo, category) = match word {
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
            "starbucks" => ("Starbucks", "starbucks", "Dining"),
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
            _ => continue,
        };
        return Some(Merchant {
            name,
            logo,
            category,
        });
    }
    None
}

pub fn display(title: &str) -> &str {
    identify(title).map_or(title, |m| m.name)
}

#[test]
fn matches_bank_descriptors_without_substring_matches() {
    for (raw, expected) in [
        ("NAKUP INTERSPAR LJ", "INTERSPAR"),
        ("APPLE PAY *SPAR 133", "SPAR"),
        ("Mc Donald's 97", "McDonald’s"),
        ("MCDONALD’S", "McDonald’s"),
        ("Petrol BS", "Petrol"),
        ("BS MOL SI", "MOL"),
        ("SHELL/123", "Shell"),
    ] {
        assert_eq!(display(raw), expected);
    }
    for raw in [
        "SPARKASSE",
        "MOLINO",
        "Google Pay",
        "SHELLFISH",
        "Apple Pay",
    ] {
        assert_eq!(identify(raw), None);
    }
}
