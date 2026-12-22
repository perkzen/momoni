//! Trade Republic payments from the statements it emails to Gmail.
use super::{Finance, Result};
use momoni_integrations::{
    gmail::{self, Email},
    statement::{self, Problem},
};
use momoni_storage::{Store, keychain};
use std::collections::{HashMap, HashSet};

pub use momoni_integrations::gmail::{LABEL, Login, REFUSED};

const GMAIL: &str = "gmail";
const BANK: &str = "trade-republic";
const NO_BANK: &str = "Connect Trade Republic first.";
const TWO_ACCOUNTS: &str = "Statements work with one Trade Republic account.";
const WRONG_PASSWORD: &str = "This password does not open the statements.";
const NOT_SAVED: &str = "Could not save the payments.";

type Id = (u32, u32);

#[derive(Default)]
pub struct Gmail {
    connected: bool,
    pub busy: bool,
    pub message: Option<&'static str>,
    /// What became of each email so far.
    emails: HashMap<Id, Outcome>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Imported,
    /// No document inside.
    Skipped,
    /// Google did not confirm that Trade Republic sent it.
    Unverified,
    /// A document that is not an account statement.
    OtherDocument,
    Locked,
    Unreadable,
}

impl Outcome {
    const ALL: [(Self, &'static str); 6] = [
        (Self::Imported, "imported"),
        (Self::Skipped, "skipped"),
        (Self::Unverified, "unverified"),
        (Self::OtherDocument, "other"),
        (Self::Locked, "locked"),
        (Self::Unreadable, "unreadable"),
    ];
    fn name(self) -> &'static str {
        Self::ALL.iter().find(|o| o.0 == self).unwrap().1
    }
}

impl Gmail {
    pub(super) fn restore(store: &Store) -> std::result::Result<Self, momoni_storage::Error> {
        let emails = store.statement_emails(BANK)?.into_iter();
        Ok(Self {
            connected: store.setting(GMAIL)?,
            emails: emails
                .filter_map(|(id, name)| Some((id, Outcome::ALL.iter().find(|o| o.1 == name)?.0)))
                .collect(),
            ..Self::default()
        })
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    fn any(&self, outcome: Outcome) -> bool {
        self.emails.values().any(|o| *o == outcome)
    }

    pub fn locked(&self) -> bool {
        self.connected && self.any(Outcome::Locked)
    }

    /// The most useful thing to know right now, in a few words.
    pub fn summary(&self) -> &'static str {
        if !self.connected {
            "Imports Trade Republic statements"
        } else if self.any(Outcome::Locked) {
            "Statements need their password"
        } else if self.any(Outcome::Unreadable) {
            "A statement could not be read"
        } else if self.any(Outcome::Imported) {
            "Trade Republic payments"
        } else if self.any(Outcome::OtherDocument) {
            "No account statement in these emails"
        } else if self.any(Outcome::Unverified) {
            "These emails could not be verified"
        } else {
            "No statements yet"
        }
    }
}

pub struct Job {
    /// None reads the saved one.
    login: Option<Login>,
    /// Opens statements that were locked so far.
    pdf_password: Option<String>,
    skip: HashSet<Id>,
}

struct Read {
    id: Id,
    outcome: Outcome,
    rows: Vec<momoni_core::Activity>,
}

pub struct Completion {
    /// Save this login, because it worked.
    save: Option<Vec<u8>>,
    /// The owner entered a new password for the statements.
    unlocking: bool,
    read: Vec<Read>,
    result: Result<()>,
}

fn sort(email: Email, password: Option<&str>) -> Read {
    let mut read = Read {
        id: email.id,
        outcome: Outcome::Skipped,
        rows: vec![],
    };
    if !email.genuine {
        read.outcome = Outcome::Unverified;
        return read;
    }
    let mut problems = vec![];
    for pdf in &email.pdfs {
        match statement::read(pdf, password) {
            Ok(statement) => read.rows.extend(statement.rows),
            Err(problem) => problems.push(problem),
        }
    }
    let has = |found: fn(&Problem) -> bool| problems.iter().any(found);
    read.outcome = if has(|p| matches!(p, Problem::Unreadable(_))) {
        Outcome::Unreadable
    } else if has(|p| *p == Problem::Locked) {
        Outcome::Locked
    } else if problems.len() < email.pdfs.len() {
        Outcome::Imported
    } else if !problems.is_empty() {
        Outcome::OtherDocument
    } else {
        Outcome::Skipped
    };
    read
}

impl Job {
    /// Run on a worker thread.
    pub fn run(self) -> Completion {
        self.run_with(
            |login, wanted, read| gmail::visit(login, wanted, read),
            || {
                serde_json::from_slice(&keychain::load_mail()?)
                    .map_err(|_| "Gmail sign-in missing. Disconnect and reconnect.")
            },
        )
    }

    fn run_with(
        self,
        visit: impl FnOnce(&Login, &dyn Fn(Id) -> bool, &mut dyn FnMut(Email)) -> Result<()>,
        saved: impl FnOnce() -> Result<Login>,
    ) -> Completion {
        let mut out = Completion {
            save: None,
            unlocking: self.pdf_password.is_some(),
            read: vec![],
            result: Ok(()),
        };
        let fresh = self.login.is_some() || self.pdf_password.is_some();
        let mut login = match self.login.map_or_else(saved, Ok) {
            Ok(login) => login,
            Err(error) => {
                out.result = Err(error);
                return out;
            }
        };
        if self.pdf_password.is_some() {
            login.pdf_password = self.pdf_password;
        }
        let password = login.pdf_password.clone();
        out.result = visit(&login, &|id| !self.skip.contains(&id), &mut |email| {
            out.read.push(sort(email, password.as_deref()))
        });
        // A missing label still means that the sign-in worked.
        if fresh && matches!(out.result, Ok(()) | Err(gmail::NO_LABEL)) {
            out.save = serde_json::to_vec(&login).ok();
        }
        out
    }
}

impl Finance {
    pub fn gmail(&self) -> &Gmail {
        &self.gmail
    }

    /// The bank whose only account the statements belong to.
    fn statement_account(&self) -> Result<usize> {
        let bank = self.banks.iter().position(|b| b.id == BANK);
        let bank = bank.ok_or(NO_BANK)?;
        match self.links[bank].accounts.len() {
            0 => Err(NO_BANK),
            1 => Ok(bank),
            _ => Err(TWO_ACCOUNTS),
        }
    }

    pub fn connect_gmail(&mut self, login: Result<Login>) -> Option<Job> {
        let refused = self.gmail.message == Some(REFUSED);
        if self.gmail.busy || (self.gmail.connected && !refused) {
            return None;
        }
        let login = login.and_then(|l| self.statement_account().map(|_| l));
        match login {
            Ok(login) => Some(self.gmail_job(Some(login), None, |_| false)),
            Err(error) => {
                self.gmail.message = Some(error);
                None
            }
        }
    }

    pub fn unlock_statements(&mut self, password: String) -> Option<Job> {
        if self.gmail.busy || !self.gmail.connected || password.is_empty() {
            return None;
        }
        Some(self.gmail_job(None, Some(password), |o| o == Outcome::Locked))
    }

    /// Look for new statements. `retry` also reads again whatever was not
    /// imported, because an update may understand it now.
    pub fn check_gmail(&mut self, retry: bool) -> Option<Job> {
        if self.gmail.busy || !self.gmail.connected || self.statement_account().is_err() {
            return None;
        }
        // A refused password stays refused. Trying it again could block it.
        if !retry && self.gmail.message == Some(REFUSED) {
            return None;
        }
        Some(self.gmail_job(None, None, |o| retry && o != Outcome::Imported))
    }

    fn gmail_job(
        &mut self,
        login: Option<Login>,
        pdf_password: Option<String>,
        again: impl Fn(Outcome) -> bool,
    ) -> Job {
        self.gmail.busy = true;
        self.gmail.message = None;
        let emails = self.gmail.emails.iter();
        Job {
            login,
            pdf_password,
            skip: emails
                .filter(|(_, o)| !again(**o))
                .map(|(id, _)| *id)
                .collect(),
        }
    }

    /// Returns whether new payments arrived.
    pub fn finish_gmail(&mut self, completion: Completion) -> bool {
        self.gmail.busy = false;
        self.gmail.message = completion.result.err();
        // A password that opened nothing must not replace one that works.
        let opened = completion.read.iter().any(|r| {
            r.outcome != Outcome::Locked && self.gmail.emails.get(&r.id) == Some(&Outcome::Locked)
        });
        let wrong = completion.unlocking && !opened;
        if wrong && self.gmail.message.is_none() {
            self.gmail.message = Some(WRONG_PASSWORD);
        }
        if let Some(login) = completion.save.filter(|_| !wrong) {
            let saved = if self.persistent {
                keychain::save_mail(&login).and_then(|()| {
                    let on = self.store.set_setting(GMAIL, true);
                    on.map_err(|_| "Could not save your changes.")
                })
            } else {
                Ok(())
            };
            if let Err(error) = saved {
                self.gmail.message = Some(error);
                return false;
            }
            self.gmail.connected = true;
        }
        // Trade Republic may have been disconnected in the meantime.
        let Ok(bank) = self.statement_account() else {
            return false;
        };
        let mut arrived = false;
        for read in completion.read {
            let name = read.outcome.name();
            if self
                .store
                .add_statement(BANK, 0, read.id, name, &read.rows)
                .is_err()
            {
                self.gmail.message = Some(NOT_SAVED);
                break;
            }
            arrived |= !read.rows.is_empty();
            self.gmail.emails.insert(read.id, read.outcome);
        }
        if arrived {
            match self.store.statements(BANK, 0) {
                Ok(rows) => self.links[bank].accounts[0].statements = rows,
                Err(_) => self.gmail.message = Some(NOT_SAVED),
            }
            self.activity_revision += 1;
            self.detect_inr();
        }
        arrived
    }

    /// Stops reading the mailbox. Payments stay with Trade Republic.
    pub fn disconnect_gmail(&mut self) {
        if self.gmail.busy {
            return;
        }
        let removed = if self.persistent {
            keychain::remove_mail().and_then(|()| {
                self.store
                    .set_setting(GMAIL, false)
                    .and_then(|()| self.store.forget_emails(BANK))
                    .map_err(|_| "Could not save your changes.")
            })
        } else {
            Ok(())
        };
        match removed {
            Ok(()) => self.gmail = Gmail::default(),
            Err(error) => self.gmail.message = Some(error),
        }
    }

    /// Disconnecting Trade Republic removes its payments, so its emails count
    /// as unread again.
    pub(super) fn reset_statements(&mut self, bank: &str) {
        if bank == BANK {
            self.gmail.emails.clear();
        }
    }
}

#[cfg(test)]
mod tests;
