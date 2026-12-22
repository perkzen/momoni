use super::*;
use crate::{AccountSnapshot, BANKS};

const OPEN: &[u8] = include_bytes!("../../../integrations/fixtures/statement.pdf");
const LOCKED: &[u8] = include_bytes!("../../../integrations/fixtures/statement-locked.pdf");

fn login() -> Login {
    Login::new("maja@example.com", "abcdefghijklmnop").unwrap()
}
fn bank(id: &str) -> usize {
    BANKS.iter().position(|b| b.id == id).unwrap()
}
fn finance() -> Finance {
    let mut f = Finance::default();
    f.links[bank(BANK)]
        .accounts
        .push(AccountSnapshot::default());
    f
}
/// Runs a job against a mailbox with these emails.
fn run(job: Job, mailbox: &[(u32, bool, &[u8])]) -> Completion {
    job.run_with(
        |_, wanted, read| {
            for (uid, genuine, pdf) in mailbox.iter().filter(|m| wanted((7, m.0))) {
                read(Email {
                    id: (7, *uid),
                    genuine: *genuine,
                    pdfs: vec![pdf.to_vec()],
                });
            }
            Ok(())
        },
        || Ok(login()),
    )
}

#[test]
fn statements_reach_spending_once() {
    let mut f = finance();
    assert!(f.check_gmail(true).is_none(), "off until it is connected");
    let mailbox = [(1, true, OPEN), (2, true, OPEN)];
    let job = f.connect_gmail(Ok(login())).unwrap();
    assert!(f.connect_gmail(Ok(login())).is_none(), "one at a time");
    let revision = f.activity_revision();
    assert!(f.finish_gmail(run(job, &mailbox)));
    assert_ne!(f.activity_revision(), revision);
    assert_eq!(f.links[bank(BANK)].accounts[0].statements.len(), 33);

    let entries = f.entries();
    assert_eq!(entries.len(), 33);
    let category = |title: &str, cents: i64| {
        let found = entries
            .iter()
            .find(|e| e.row.title.starts_with(title) && e.row.cents == cents);
        found.unwrap().category
    };
    assert_eq!(category("SPAR", -2345), "Groceries");
    assert_eq!(category("SPAR", 799), "Refund");
    assert_eq!(category("iShares", -5000), "Transfer");
    assert_eq!(category("Interest", 317), "Income");
    assert_eq!(category("Saveback", 124), "Income");
    assert_eq!(category("ANA PRIMER", 50000), "People");
    drop(entries);

    // Nothing is read twice.
    let job = f.check_gmail(false).unwrap();
    let done = run(job, &mailbox);
    assert!(done.read.is_empty());
    assert!(!f.finish_gmail(done));
    // Another refresh of the balance keeps the payments.
    f.update_balances(bank(BANK), vec![]);
    assert_eq!(f.entries().len(), 33);
    f.disconnect_gmail();
    assert!(!f.gmail().connected());
    assert_eq!(f.entries().len(), 33);
    f.clear(bank(BANK));
    assert!(f.entries().is_empty());
}

#[test]
fn a_transfer_from_a_linked_account_is_not_income() {
    let mut f = finance();
    let job = f.connect_gmail(Ok(login())).unwrap();
    f.finish_gmail(run(job, &[(1, true, OPEN)]));
    let rows = &f.links[bank(BANK)].accounts[0].statements;
    let sender = rows.iter().find(|r| r.title == "ANA PRIMER").unwrap();
    let identity = sender.counterparty.clone();
    f.links[bank("revolut")].accounts.push(AccountSnapshot {
        identity,
        ..Default::default()
    });
    let entries = f.entries();
    let moved = entries
        .iter()
        .find(|e| e.row.title == "ANA PRIMER")
        .unwrap();
    assert_eq!(moved.category, "Transfer");
    let route = moved.route.unwrap();
    assert_eq!((route.from, route.to), ("revolut", BANK));
}

#[test]
fn locked_statements_wait_for_their_password() {
    let mut f = finance();
    let mailbox = [(1, true, LOCKED)];
    let job = f.connect_gmail(Ok(login())).unwrap();
    assert!(!f.finish_gmail(run(job, &mailbox)));
    assert!(f.gmail().locked());
    let job = f.check_gmail(false).unwrap();
    assert!(
        run(job, &mailbox).read.is_empty(),
        "not tried again without a password"
    );
    f.gmail.busy = false;
    let job = f.unlock_statements("wrong".into()).unwrap();
    assert!(!f.finish_gmail(run(job, &mailbox)));
    assert!(f.gmail().locked());
    assert_eq!(f.gmail().message, Some(WRONG_PASSWORD));
    let job = f.unlock_statements("fixture".into()).unwrap();
    let done = run(job, &mailbox);
    let saved: Login = serde_json::from_slice(done.save.as_ref().unwrap()).unwrap();
    assert_eq!(saved.pdf_password.as_deref(), Some("fixture"));
    assert!(f.finish_gmail(done));
    assert!(!f.gmail().locked());
}

#[test]
fn problems_are_visible_and_change_nothing() {
    let mut f = Finance::default();
    assert!(f.connect_gmail(Ok(login())).is_none());
    assert_eq!(f.gmail().message, Some(NO_BANK));

    let mut f = finance();
    let refused = |job: Job, error| job.run_with(|_, _, _| Err(error), || Ok(login()));
    let job = f.connect_gmail(Ok(login())).unwrap();
    f.finish_gmail(refused(job, REFUSED));
    assert!(!f.gmail().connected(), "a wrong password is not saved");
    let job = f.connect_gmail(Ok(login())).unwrap();
    f.finish_gmail(refused(job, gmail::NO_LABEL));
    assert!(f.gmail().connected());
    assert_eq!(f.gmail().message, Some(gmail::NO_LABEL));

    let job = f.check_gmail(false).unwrap();
    assert!(!f.finish_gmail(run(job, &[(1, false, OPEN)])));
    assert_eq!(f.gmail().summary(), "These emails could not be verified");
    let skipped = f.check_gmail(false).unwrap().skip.len();
    f.gmail.busy = false;
    let again = f.check_gmail(true).unwrap().skip.len();
    f.gmail.busy = false;
    assert_eq!((skipped, again), (1, 0), "Check now reads it again");
    let job = f.check_gmail(false).unwrap();
    f.finish_gmail(run(job, &[(2, true, b"%PDF-1.7 broken")]));
    assert_eq!(f.gmail().summary(), "A statement could not be read");
    assert!(f.entries().is_empty());
    let mailbox: [(u32, bool, &[u8]); 1] = [(2, true, OPEN)];
    let job = f.check_gmail(false).unwrap();
    assert!(!f.finish_gmail(run(job, &mailbox)));
    let job = f.check_gmail(true).unwrap();
    assert!(f.finish_gmail(run(job, &mailbox)), "an update may read it");

    let job = f.check_gmail(false).unwrap();
    f.finish_gmail(refused(job, REFUSED));
    assert!(f.check_gmail(false).is_none());
    assert!(f.check_gmail(true).is_some());
}
