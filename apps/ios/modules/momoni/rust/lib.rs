//! Momoni's Rust for the app: hands each call to `momoni-mobile` and turns what
//! it answers into the types of `module.contract`.
use super::api::{self, Context, Operations};
use momoni_mobile::{App, Look, types as t};
use std::path::{Path, PathBuf};

/// Made on the first call, which says where the app may keep its files.
#[derive(Default)]
pub struct Provider {
    app: Option<App>,
}

impl Provider {
    fn app(&mut self, context: &Context) -> Result<&mut App, String> {
        let app = match self.app.take() {
            Some(app) => app,
            None => App::saved(context.data_dir()?, pictures(context.data_dir()?)?),
        };
        Ok(self.app.insert(app))
    }
}

/// What the screens name `app:/cache/patterns/…`. The system may empty this
/// folder, and then the patterns are drawn again. The module's own folder is in
/// `Library/Application Support/modules`.
fn pictures(dir: &Path) -> Result<PathBuf, String> {
    let library = dir.ancestors().nth(3).ok_or("No folder for pictures.")?;
    Ok(library.join("Caches/cache/patterns"))
}

fn named(file: String) -> String {
    if file.is_empty() {
        file
    } else {
        format!("app:/cache/patterns/{file}")
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The same fields on both sides. `lists` and `parts` hold records of their own.
macro_rules! same {
    ($name:ident { $($field:ident),* } parts { $($part:ident),* } lists { $($list:ident),* }) => {
        impl From<t::$name> for api::$name {
            fn from(v: t::$name) -> Self {
                Self {
                    $($field: v.$field,)*
                    $($part: v.$part.into(),)*
                    $($list: v.$list.into_iter().map(Into::into).collect(),)*
                }
            }
        }
    };
}

same!(Icon { image, ground, width, height, drawing, letters, tint } parts {} lists {});
same!(Figure { whole, cents } parts {} lists {});
same!(Pick { value, label } parts {} lists {});
same!(Choice { value, label } parts { icon } lists {});
same!(Part { key, name, value, percent, color, fraction, drawing } parts {} lists {});
same!(Line { key, name, below, value, note, tone } parts { icon } lists {});
same!(Row { key, moved, unbooked, title, note, amount, tone, account } parts { icon, origin } lists {});
same!(Tick { key, y, label } parts {} lists {});
same!(Reading { key, x, y, date } parts { amount } lists {});
same!(Chart { shown, width, height, line, area, dot_x, dot_y, grid, first, step } parts {} lists { ticks, dates, readings });
same!(Change { percent, way, tone, against } parts {} lists {});
same!(Days { width, height, past, today, ahead } parts {} lists {});
same!(Blank { title, detail, button, scene } parts { days } lists {});
same!(Overview { net_shown, net_note, binance_note, cash_shown, cash_name, difference, since, period, activity, nothing_spent, recent_note }
    parts { blank, net, cash, chart, spent, spent_change, quiet, recent_empty }
    lists { assets, periods, accounts, categories, slices, investments, upcoming, recent });
same!(Status { revision, busy, locked, locking, face, digits, wait, epoch, lock_error, appearance, pattern, glass, error, linked, can_refresh, asked } parts {} lists {});
same!(Reply { ok, message } parts {} lists {});
same!(Settings { open, filled, copied, copying, copy_answers, copy_error, pin, face, version } parts {} lists { troubles });
same!(Transactions { account, month, category, range, more, notice, part } parts { blank, nothing } lists { accounts, months, categories, days });
same!(Dated { key, name } parts {} lists { rows });
same!(CalendarDay { key, label, name, able, end, before, after } parts {} lists {});
same!(CalendarMonth { key, label, name, able } parts {} lists {});
same!(Week { key } parts {} lists { days });
same!(Calendar { title, year, month, previous, next, previous_year, next_year } parts {} lists { weeks, months });
same!(Detail { key, title, below, amount, sent, pending, category } parts { icon } lists { categories });
same!(Gain { amount, percent, way, tone } parts {} lists {});
same!(MonthLead { positive, came_rest, went_rest, rate, dial_lit, dial_rest } parts { net } lists { came, went, legend });
same!(Day { key, label, told, open, height } parts {} lists { parts });
same!(Daily { height, slot } parts {} lists { ticks, days });
same!(Ribbon { key, path, color } parts {} lists {});
same!(Rail { key, x, y, height, color } parts {} lists {});
same!(Tag { key, top, height, name, below, more, stacked, open } parts { icon, second } lists {});
same!(Flow { shown, width, height, label_left, merchant_left } parts {} lists { ribbons, rails, categories, merchants });
same!(Share { key, name, percent, value, color, fraction, open } parts { icon } lists {});
same!(Charge { key, name, change, way, tone, below, when, when_note, value, per, open } parts { icon } lists {});
same!(Charges { key, title, summary, monthly } parts {} lists { items });
same!(Spending { notice, account, month, month_short, previous, next, path, back, lead_shown, nothing, chart, count, more }
    parts { blank, empty, lead, total, change, quiet, daily, flow }
    lists { accounts, months, crumbs, categories, merchants, charges, rows });
same!(Stake { key, name, below, value, share, color, fraction } parts { icon, gain } lists {});
same!(InvestAccount { key, name, below, share, rest, note } parts { icon, value } lists { bar, lines });
same!(Investments { total_shown, known, without, binance_note, put_in, cash, ring_shares, ring_coins, ring_inr, ring_cash, count, noun, message }
    parts { blank, total, gain }
    lists { accounts });

impl Operations for Provider {
    fn status(&mut self, context: &Context, args: api::StatusArgs) -> Result<api::Status, String> {
        let today = chrono::Local::now().date_naive();
        let mut status = self.app(context)?.status(now(), today);
        status.asked = args.tick;
        Ok(status.into())
    }

    fn overview(
        &mut self,
        context: &Context,
        args: api::OverviewArgs,
    ) -> Result<api::Overview, String> {
        Ok(self.app(context)?.overview(&args.period, args.width).into())
    }

    fn transactions(
        &mut self,
        context: &Context,
        args: api::TransactionsArgs,
    ) -> Result<api::Transactions, String> {
        let query = momoni_mobile::Query {
            account: &args.account,
            month: &args.month,
            category: &args.category,
            search: &args.search,
            from: &args.from,
            to: &args.to,
            part: &args.part,
        };
        Ok(self
            .app(context)?
            .transactions(&query, args.shown as usize)
            .into())
    }

    fn calendar(
        &mut self,
        context: &Context,
        args: api::CalendarArgs,
    ) -> Result<api::Calendar, String> {
        Ok(self
            .app(context)?
            .calendar(&args.month, &args.from, &args.to)
            .into())
    }

    fn payment(
        &mut self,
        context: &Context,
        args: api::PaymentArgs,
    ) -> Result<api::Detail, String> {
        Ok(self.app(context)?.payment(&args.key).into())
    }

    fn categorize(
        &mut self,
        context: &Context,
        args: api::CategorizeArgs,
    ) -> Result<api::Reply, String> {
        Ok(self
            .app(context)?
            .categorize(&args.key, &args.category)
            .into())
    }

    fn spending(
        &mut self,
        context: &Context,
        args: api::SpendingArgs,
    ) -> Result<api::Spending, String> {
        let look = Look {
            account: &args.account,
            month: &args.month,
            path: &args.path,
        };
        let shown = args.shown.max(0.) as usize;
        Ok(self.app(context)?.spending(&look, args.width, shown).into())
    }

    fn investments(
        &mut self,
        context: &Context,
        _: api::InvestmentsArgs,
    ) -> Result<api::Investments, String> {
        Ok(self.app(context)?.investments().into())
    }

    fn settings(
        &mut self,
        context: &Context,
        _: api::SettingsArgs,
    ) -> Result<api::Settings, String> {
        Ok(self.app(context)?.settings().into())
    }

    fn copy_from_mac(
        &mut self,
        context: &Context,
        args: api::CopyFromMacArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.copy_from_mac(&args.code).into())
    }

    fn cancel_copy(
        &mut self,
        context: &Context,
        _: api::CancelCopyArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.cancel_copy().into())
    }

    fn erase(&mut self, context: &Context, _: api::EraseArgs) -> Result<api::Reply, String> {
        Ok(self.app(context)?.erase().into())
    }

    fn set_appearance(
        &mut self,
        context: &Context,
        args: api::SetAppearanceArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.set_appearance(&args.choice).into())
    }

    fn backdrop(
        &mut self,
        context: &Context,
        args: api::BackdropArgs,
    ) -> Result<api::Paper, String> {
        let light = args.scheme != "dark";
        let app = self.app(context)?;
        let paper = app.backdrop(light, args.width, args.height);
        Ok(api::Paper {
            page: named(paper.page),
            glass: named(paper.glass),
        })
    }

    fn patterns(
        &mut self,
        context: &Context,
        args: api::PatternsArgs,
    ) -> Result<Vec<api::Swatch>, String> {
        let light = args.scheme != "dark";
        let swatches = self
            .app(context)?
            .patterns(light, args.width, args.height)
            .into_iter();
        Ok(swatches
            .map(|swatch| api::Swatch {
                name: swatch.name,
                image: named(swatch.image),
            })
            .collect())
    }

    fn set_pattern(
        &mut self,
        context: &Context,
        args: api::SetPatternArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.set_pattern(&args.choice).into())
    }

    fn set_glass(
        &mut self,
        context: &Context,
        args: api::SetGlassArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.set_glass(args.on).into())
    }

    fn set_pin(&mut self, context: &Context, args: api::SetPinArgs) -> Result<api::Reply, String> {
        Ok(self
            .app(context)?
            .set_pin(&args.old, &args.next, now())
            .into())
    }

    fn check_pin(
        &mut self,
        context: &Context,
        args: api::CheckPinArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.check_pin(&args.pin, now()).into())
    }

    fn remove_pin(
        &mut self,
        context: &Context,
        args: api::RemovePinArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.remove_pin(&args.pin, now()).into())
    }

    fn set_face(
        &mut self,
        context: &Context,
        args: api::SetFaceArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.set_face(args.on).into())
    }

    fn refresh(&mut self, context: &Context, _: api::RefreshArgs) -> Result<api::Reply, String> {
        Ok(self.app(context)?.refresh().into())
    }

    fn unlock(&mut self, context: &Context, args: api::UnlockArgs) -> Result<api::Reply, String> {
        Ok(self.app(context)?.unlock(&args.pin, now()).into())
    }

    fn face_unlocked(
        &mut self,
        context: &Context,
        args: api::FaceUnlockedArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.face_unlocked(args.epoch as u64).into())
    }

    fn forgot_pin(
        &mut self,
        context: &Context,
        args: api::ForgotPinArgs,
    ) -> Result<api::Reply, String> {
        Ok(self.app(context)?.forgot_pin(args.epoch as u64).into())
    }

    fn lock_now(&mut self, context: &Context, _: api::LockNowArgs) -> Result<api::Reply, String> {
        Ok(self.app(context)?.lock_now().into())
    }
}
