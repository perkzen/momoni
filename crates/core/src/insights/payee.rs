//! Recognize private people and cash machines from bank statement text.
use crate::{Activity, merchant};
use std::borrow::Cow;

// Words that make a multi-word payee with an account number an organization.
const ORGANIZATION: &[&str] = &[
    "ag",
    "agency",
    "association",
    "bank",
    "banka",
    "center",
    "club",
    "company",
    "dd",
    "doo",
    "društvo",
    "drustvo",
    "fakulteta",
    "fitness",
    "fundacija",
    "gmbh",
    "group",
    "hotel",
    "inc",
    "klub",
    "kmetija",
    "limited",
    "llc",
    "ltd",
    "ministrstvo",
    "občina",
    "obcina",
    "online",
    "payments",
    "podjetje",
    "republika",
    "restaurant",
    "restavracija",
    "salon",
    "servis",
    "services",
    "shop",
    "sklad",
    "slovenija",
    "slovenije",
    "sola",
    "šola",
    "solutions",
    "sp",
    "store",
    "studio",
    "trgovina",
    "uab",
    "univerza",
    "uprava",
    "zavarovalnica",
    "zavod",
    "zveza",
];

/// Peer payments either shorten the surname ("ANA N.") or carry the other
/// person's account. Card purchases always have neither.
pub(super) fn is_person(a: &Activity) -> bool {
    if a.mcc.is_some() || merchant::identify(&a.title).is_some() {
        return false;
    }
    let words = a.title.split_whitespace().collect::<Vec<_>>();
    let name = |w: &str| {
        w.chars().count() > 1
            && w.chars().all(|c| c.is_alphabetic() || c == '-')
            && !ORGANIZATION.contains(&w.to_lowercase().as_str())
    };
    if let Some((last, first)) = words.split_last()
        && matches!(first.len(), 1 | 2)
        && first.iter().all(|w| name(w))
        && last
            .strip_suffix('.')
            .is_some_and(|s| s.chars().count() == 1 && s.chars().all(char::is_alphabetic))
    {
        return true;
    }
    a.counterparty.is_some() && (2..=4).contains(&words.len()) && words.iter().all(|w| name(w))
}

/// OTP banka books its own cash machines as a bare terminal code. Require
/// whole tens as well, because machines cannot pay out anything else.
pub(super) fn is_atm(a: &Activity) -> bool {
    let code = a.title.trim();
    a.cents < 0
        && a.cents % 1000 == 0
        && a.counterparty.is_none()
        && code.len() == 5
        && code.starts_with("249")
        && code.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Same words in any order and case, so "NOVAK ANA" equals "Ana Novak".
/// A single word is too weak to identify the account holder.
pub fn name_key(title: &str) -> Option<Vec<String>> {
    let mut words = title
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    words.sort_unstable();
    (words.len() > 1).then_some(words)
}

/// Statements often shout. Keep known brands, short codes and mixed case.
pub fn pretty(name: &str) -> Cow<'_, str> {
    if name.split_whitespace().count() < 2
        || name.chars().any(char::is_lowercase)
        || !name.chars().any(char::is_alphabetic)
        || merchant::identify(name).is_some()
    {
        return Cow::Borrowed(name);
    }
    let words = name.split_whitespace().map(|word| {
        if word.chars().count() < 3 || word.chars().any(|c| c.is_ascii_digit()) {
            return word.to_owned();
        }
        let mut start = true;
        word.chars()
            .flat_map(|c| {
                let upper = start;
                start = !c.is_alphabetic();
                if upper {
                    c.to_uppercase().collect::<Vec<_>>()
                } else {
                    c.to_lowercase().collect()
                }
            })
            .collect()
    });
    Cow::Owned(words.collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(title: &str, cents: i64, account: bool) -> Activity {
        Activity {
            title: title.into(),
            cents,
            counterparty: account.then(|| "hash".into()),
            ..Default::default()
        }
    }

    #[test]
    fn people_need_a_shortened_surname_or_an_account() {
        for (title, account) in [
            ("ANA N.", false),
            ("Ana Marija Š.", false),
            ("Ana Novak", true),
            ("NOVAK KOVAČ ANA", true),
        ] {
            assert!(is_person(&row(title, -100, account)), "{title}");
        }
        for (title, account) in [
            ("Ana Novak", false),
            ("Ana", true),
            ("Športno društvo Primer", true),
            ("Primer d.o.o.", true),
            ("Hetzner Online", true),
            ("Lokal 7", true),
        ] {
            assert!(!is_person(&row(title, -100, account)), "{title}");
        }
        let card = Activity {
            mcc: Some(5812),
            ..row("ANA N.", -100, false)
        };
        assert!(!is_person(&card));
    }

    #[test]
    fn cash_machine_codes_need_a_whole_note_amount() {
        assert!(is_atm(&row("24900", -2000, false)));
        assert!(!is_atm(&row("24900", -2050, false)));
        assert!(!is_atm(&row("24900", 2000, false)));
        assert!(!is_atm(&row("12345", -2000, false)));
    }

    #[test]
    fn names_match_in_any_order_and_lose_their_capitals() {
        assert_eq!(name_key("NOVAK ANA"), name_key("Ana  Novak"));
        assert_eq!(name_key("Ana"), None);
        assert_eq!(pretty("NOVAK-KOVAČ ANA"), "Novak-Kovač Ana");
        assert_eq!(pretty("ANA N."), "Ana N.");
        for same in ["INTERSPAR", "BIG BANG", "Ana Novak", "12345", "AB 12"] {
            assert_eq!(pretty(same), same);
        }
    }
}
