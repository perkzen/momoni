//! Read a Trade Republic account statement. Every line shows the balance after
//! it, so a statement is used only when each line and all totals add up.
mod pdf;
mod row;
use chrono::NaiveDate;
use momoni_core::Activity;
use pdf::Word;

#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// Another kind of document, such as a trade confirmation.
    NoStatement,
    Locked,
    Unreadable(String),
}

fn unreadable<T>(reason: &str) -> Result<T, Problem> {
    Err(Problem::Unreadable(reason.into()))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub opening: i64,
    pub closing: i64,
    /// In the order they were booked.
    pub rows: Vec<Activity>,
}

pub fn read(data: &[u8], password: Option<&str>) -> Result<Statement, Problem> {
    parse(&pdf::pages(data, password)?)
}

/// Amounts use either `1.234,56 €` or `€1,234.56`, sometimes in one document.
fn money(text: &str) -> Option<i64> {
    let sign = |s: &str| s.starts_with(['-', '−']);
    let bare = text.trim_start_matches(['-', '−', '+']);
    let number = bare.strip_prefix('€').or_else(|| bare.strip_suffix('€'))?;
    let negative = sign(text) || sign(number);
    let number = number.trim_start_matches(['-', '−', '+']);
    let split = number.len().checked_sub(3)?;
    let (whole, cents) = (number.get(..split)?, number.get(split..)?);
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    if !cents.starts_with(['.', ',']) || !digits(&cents[1..]) {
        return None;
    }
    // The separator between thousands is never the one before the cents.
    let group = if cents.starts_with('.') { ',' } else { '.' };
    let mut groups = whole.split(group);
    let first = groups.next()?;
    let rest = groups.collect::<Vec<_>>();
    if !digits(first)
        || !rest.iter().all(|g| g.len() == 3 && digits(g))
        || (!rest.is_empty() && first.len() > 3)
    {
        return None;
    }
    let value = format!("{first}{}{}", rest.concat(), &cents[1..])
        .parse::<i64>()
        .ok()?;
    Some(if negative { -value } else { value })
}

/// Words on one line from left to right. A loose euro sign joins its number.
fn lines(words: &[Word]) -> Vec<Vec<Word>> {
    let mut words = words.to_vec();
    words.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut lines: Vec<Vec<Word>> = vec![];
    for word in words {
        match lines.last_mut() {
            Some(line) if word.y - line[0].y < word.height.min(line[0].height) * 0.4 => {
                line.push(word)
            }
            _ => lines.push(vec![word]),
        }
    }
    for line in &mut lines {
        line.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut joined: Vec<Word> = vec![];
        for word in line.drain(..) {
            match joined.last_mut() {
                Some(last)
                    if (word.text == "€") != (last.text == "€")
                        && money(&last.text).is_none()
                        && money(&format!("{}{}", last.text, word.text)).is_some() =>
                {
                    last.text += &word.text
                }
                _ => joined.push(word),
            }
        }
        *line = joined;
    }
    lines
}

/// Where the columns of the transaction table start.
struct Columns {
    y: f64,
    kind: f64,
    description: f64,
    amounts: f64,
}

fn header(line: &[Word]) -> Option<Columns> {
    const NAMES: &[[&str; 3]] = &[
        ["DATE", "TYPE", "DESCRIPTION"],
        ["DATUM", "TYP", "BESCHREIBUNG"],
        ["DATA", "TIPO", "DESCRIZIONE"],
        ["FECHA", "TIPO", "DESCRIPCIÓN"],
    ];
    let [date, kind, description, amounts, _, ..] = line else {
        return None;
    };
    NAMES
        .iter()
        .any(|n| *n == [&date.text, &kind.text, &description.text].map(|s| s.as_str()))
        .then_some(Columns {
            y: date.y,
            kind: kind.x,
            description: description.x,
            amounts: amounts.x,
        })
}

/// The two amounts that end every transaction.
struct Anchor {
    y: f64,
    amount: i64,
    balance: i64,
}

fn anchor(line: &[Word], columns: &Columns) -> Option<Anchor> {
    let [.., amount, balance] = line else {
        return None;
    };
    if line[0].y <= columns.y || amount.x <= columns.description {
        return None;
    }
    Some(Anchor {
        y: amount.y,
        amount: money(&amount.text)?,
        balance: money(&balance.text)?,
    })
}

fn parse(pages: &[Vec<Word>]) -> Result<Statement, Problem> {
    let pages = pages.iter().map(|p| lines(p)).collect::<Vec<_>>();
    let all = pages.iter().flatten().collect::<Vec<_>>();
    let Some(table) = all.iter().position(|l| header(l).is_some()) else {
        return Err(Problem::NoStatement);
    };
    let mut summaries = all[..table].iter().filter_map(|line| {
        let amounts = line.iter().filter_map(|w| money(&w.text));
        <[i64; 4]>::try_from(amounts.collect::<Vec<_>>()).ok()
    });
    let (Some([opening, money_in, money_out, closing]), None) =
        (summaries.next(), summaries.next())
    else {
        return unreadable("The totals could not be read.");
    };
    let Some((from, to)) = all[..table].iter().find_map(|line| row::period(line)) else {
        return unreadable("The dates could not be read.");
    };
    let mut left = (money_in, money_out);
    let mut balance = opening;
    let mut rows = vec![];
    for page in &pages {
        let Some((start, columns)) = page
            .iter()
            .enumerate()
            .find_map(|(i, line)| Some((i, header(line)?)))
        else {
            continue;
        };
        let mut anchors = vec![];
        let mut signed = vec![];
        for item in page[start + 1..].iter().filter_map(|l| anchor(l, &columns)) {
            // The tables after the last transaction have amounts too.
            if left == (0, 0) {
                break;
            }
            let cents = if balance.checked_add(item.amount) == Some(item.balance) {
                left.0 -= item.amount;
                item.amount
            } else if balance.checked_sub(item.amount) == Some(item.balance) {
                left.1 -= item.amount;
                -item.amount
            } else {
                return unreadable("The payments do not add up.");
            };
            balance = item.balance;
            signed.push(cents);
            anchors.push(item.y);
        }
        let words = page[start + 1..].iter().flatten().collect::<Vec<_>>();
        rows.extend(row::read(&words, &columns, &anchors, &signed, (from, to))?);
    }
    if left != (0, 0) || balance != closing {
        return unreadable("The payments do not add up.");
    }
    row::number(&mut rows);
    Ok(Statement {
        from,
        to,
        opening,
        closing,
        rows,
    })
}

#[cfg(test)]
mod tests;
