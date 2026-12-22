use super::*;

const OPEN: &[u8] = include_bytes!("../../fixtures/statement.pdf");
const LOCKED: &[u8] = include_bytes!("../../fixtures/statement-locked.pdf");

#[test]
fn reads_every_payment_from_a_pdf() {
    let s = read(OPEN, None).unwrap();
    assert_eq!(
        (s.from.to_string(), s.to.to_string()),
        ("2026-11-30".into(), "2026-12-31".into())
    );
    assert_eq!(s.rows.len(), 33);
    assert_eq!(
        s.opening + s.rows.iter().map(|r| r.cents).sum::<i64>(),
        s.closing
    );
    let rows = s
        .rows
        .iter()
        .take(9)
        .map(|r| (r.kind.as_str(), r.title.as_str(), r.cents))
        .collect::<Vec<_>>();
    assert_eq!(
        rows,
        [
            ("Interest", "Interest", 317),
            ("Purchase", "SPAR LJUBLJANA", -2345),
            ("Credit", "ANA PRIMER", 50000),
            (
                "Trade",
                "iShares III plc - iShares Core MSCI World UCITS ETF USD (Acc)",
                -5000
            ),
            ("Purchase", "KAVARNA PRIMER", -350),
            ("Purchase", "KAVARNA PRIMER", -350),
            ("Debit", "PRIMER ELEKTRIKA D.O.O.", -4210),
            ("Reward", "Saveback", 124),
            ("Refund", "SPAR LJUBLJANA", 799),
        ]
    );
    // Two equal coffees on one day are two payments.
    assert_ne!(s.rows[4].id, s.rows[5].id);
    assert!(
        s.rows[9]
            .title
            .ends_with("WRAPS OVER TWO LINES IN THE COLUMN")
    );
    // The account number is only kept as a hash.
    assert_eq!(s.rows[2].counterparty.as_ref().map(String::len), Some(64));
    assert!(!format!("{s:?}").contains("LT001234500000000001"));
}

#[test]
fn a_locked_statement_needs_its_password() {
    assert_eq!(read(LOCKED, None), Err(Problem::Locked));
    assert_eq!(read(LOCKED, Some("wrong")), Err(Problem::Locked));
    assert_eq!(read(LOCKED, Some("fixture")), read(OPEN, None));
}

#[test]
fn anything_doubtful_is_refused() {
    let pages = pdf::pages(OPEN, None).unwrap();
    let expected = parse(&pages).unwrap();
    let refused = |change: &dyn Fn(&mut Vec<Vec<Word>>)| {
        let mut pages = pages.clone();
        change(&mut pages);
        assert_ne!(pages, self::pdf::pages(OPEN, None).unwrap());
        match parse(&pages) {
            Err(Problem::Unreadable(reason)) => reason,
            other => panic!("{other:?}"),
        }
    };
    let swap = |from: &'static str, to: &'static str| {
        move |pages: &mut Vec<Vec<Word>>| {
            let word = pages.iter_mut().flatten().find(|w| w.text == from);
            word.unwrap().text = to.into();
        }
    };
    assert_eq!(
        refused(&swap("€23.45", "€23.46")),
        "The payments do not add up."
    );
    assert_eq!(
        refused(&swap("Card", "Mystery")),
        "“Mystery Transaction” is a new kind of payment."
    );
    refused(&|pages| {
        pages.pop();
    });
    refused(&|pages| pages[0].retain(|w| w.text != "€50.00"));
    // A date outside the statement means that a word was misread.
    refused(&|pages| {
        let year = pages[0].iter_mut().filter(|w| w.text == "2026").nth(3);
        year.unwrap().text = "2025".into();
    });
    let mut other = pages.clone();
    other
        .iter_mut()
        .flatten()
        .for_each(|w| w.text = w.text.replace("DESCRIPTION", "FUND"));
    assert_eq!(parse(&other), Err(Problem::NoStatement));
    assert_eq!(parse(&pages), Ok(expected));
    assert!(matches!(
        read(b"%PDF-1.7 broken", None),
        Err(Problem::Unreadable(_))
    ));
}

#[test]
fn amounts_are_exact() {
    for (text, cents) in [
        ("€1,234.56", 123456),
        ("1.234,56€", 123456),
        ("1.234.567,89€", 123456789),
        ("0.00€", 0),
        ("3010,00€", 301000),
        ("€-12.50", -1250),
        ("-€12.50", -1250),
    ] {
        assert_eq!(money(text), Some(cents), "{text}");
    }
    for text in [
        "1.234,56",
        "€",
        "€12",
        "€1.2",
        "1,234,56€",
        "€1,23.45",
        "x€1.00",
        "2024",
    ] {
        assert_eq!(money(text), None, "{text}");
    }
}

/// `MOMONI_STATEMENT_DIR=folder cargo test -- --ignored other_statements`
#[test]
#[ignore = "reads statements outside the repository"]
fn other_statements() {
    let dir = std::env::var("MOMONI_STATEMENT_DIR").unwrap();
    for file in std::fs::read_dir(dir).unwrap() {
        let file = file.unwrap().path();
        let data = std::fs::read(&file).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        match read(&data, None) {
            Ok(s) => {
                let mut kinds = std::collections::BTreeMap::<_, usize>::new();
                s.rows
                    .iter()
                    .for_each(|r| *kinds.entry(&r.kind).or_default() += 1);
                println!("{name}: {} payments {kinds:?}", s.rows.len());
            }
            Err(problem) => println!("{name}: {problem:?}"),
        }
    }
}
