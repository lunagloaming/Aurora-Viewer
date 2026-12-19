// Original copyright notices of the code this file ports or follows:
//   Companion Viewer, indra/newview/fsmoneylog.cpp, fsmoneylog.h
//     Copyright (C) 2026 Luna Witch
//     originally LGPL 2.1 only
// Translated to Rust and modified for this build from December 2026 on
// (dates in the Git history). LGPL 2.1 code is distributed here under
// GPL-3.0-or-later. See NOTICE.md.

//! The money log: every change of the L$ balance, one line each, appended to
//! a text file per account and grid, read by the Global Accountant app.
//! Port of Companion Viewer's FSMoneyLog, same format:
//!
//! ```text
//! # Every change of the L$ balance, written by the viewer. Tab-separated:
//! # time (UTC)<TAB>change<TAB>balance after<TAB>from or to<TAB>object or item<TAB>kind<TAB>key of from or to
//! # Account: jane_doe
//! 2026-11-20T18:04:11.52Z<TAB>+250<TAB>1250<TAB>Jane Doe (jane.doe)<TAB><TAB>payment<TAB><uuid>
//! ```
//!
//! The file is `<transcripts' default folder>/<agent id>/money_logs/<grid>/
//! money_log.txt`, beside the account's `chat_logs/<grid>/`. The `# Account:`
//! line names the account as the Legacy Viewer's folders do
//! (`<first_last>[.<grid>]`), so the app names it and merges its history with
//! the Legacy Viewer's logs. The first balance of a session is "balance at
//! login"; a line naming someone waits until their name is known (at most
//! [`NAME_WAIT`], then written without it).

use crate::world::names::NameScope;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The file's name in its folder (the app looks for it).
pub const FILE: &str = "money_log.txt";

/// How long a line waits for the name of who it names.
const NAME_WAIT: Duration = Duration::from_secs(60);

/// How many transaction ids are remembered: the simulator may send a reply
/// twice.
const RECENT: usize = 50;

#[derive(Debug, Clone)]
struct Transaction {
    other: Uuid,
    group: bool,
    change: i32,
    object: String,
    kind: String,
}

#[derive(Debug, Clone)]
struct Line {
    time: String,
    change: i32,
    balance: i32,
    other: Uuid,
    group: bool,
    object: String,
    kind: String,
    since: Instant,
}

#[derive(Default)]
pub struct MoneyLog {
    /// The account's file, None when off (no account, the demo, tests).
    file: Option<PathBuf>,
    /// The `# Account:` value written at the top of a new file.
    account: String,
    last_balance: Option<i32>,
    recent: std::collections::VecDeque<Uuid>,
    /// The transaction a MoneyBalanceReply named, waiting for its balance
    /// (`NetEvent::MoneyTransaction` comes before `NetEvent::Balance`).
    pending: Option<Transaction>,
    /// Lines waiting for a name, in arrival order.
    waiting: Vec<Line>,
}

/// The account's name as the Legacy Viewer's folders write it.
pub fn account_folder(first: &str, last: &str, grid: &str) -> String {
    let last = if last.trim().is_empty() { "Resident" } else { last };
    let base = format!("{first}_{last}").to_lowercase().replace(' ', "_");
    match grid {
        "agni" => base,
        "aditi" => format!("{base}.second_life_beta"),
        other => format!("{base}.{other}"),
    }
}

/// The file of `agent` on `grid` under the transcripts' default folder.
pub fn file_for(agent: Uuid, grid: &str) -> PathBuf {
    crate::settings::default_chat_log_dir()
        .join(agent.to_string())
        .join("money_logs")
        .join(crate::world::chat_log::names::clean_file_name(grid))
        .join(FILE)
}

fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c })
        .collect()
}

/// FSMoneyLog's kind_of (lltransactiontypes.h).
fn kind_of(kind: i32) -> String {
    use aurora_net::trans;
    match kind {
        trans::GIFT => "payment".into(),
        trans::PAY_OBJECT => "paid an object".into(),
        trans::OBJECT_PAYS => "paid by an object".into(),
        trans::OBJECT_SALE => "object sale".into(),
        trans::LAND_SALE => "land sale".into(),
        trans::LAND_PASS_SALE => "land pass".into(),
        trans::GROUP_CREATE => "group creation".into(),
        trans::GROUP_JOIN => "group join".into(),
        trans::GROUP_LAND_DEED => "land deed".into(),
        trans::UPLOAD_CHARGE => "upload".into(),
        trans::CLASSIFIED_CHARGE => "classified ad".into(),
        2003 => "parcel directory fee".into(),
        8001 => "land release".into(),
        10000..=10005 => "stipend".into(),
        other => format!("transaction type {other}"),
    }
}

impl MoneyLog {
    /// A new session of `agent` on `grid` (`chat_log::grid_name`); an empty
    /// grid turns the log off.
    pub fn login(&mut self, agent: Uuid, first: &str, last: &str, grid: &str) {
        *self = Self::default();
        if agent.is_nil() || grid.is_empty() {
            return;
        }
        self.file = Some(file_for(agent, grid));
        self.account = account_folder(first, last, grid);
    }

    /// A money event of `agent`'s session: a MoneyBalanceReply's transaction
    /// (`NetEvent::MoneyTransaction`, which comes first) or its balance.
    pub fn on_event(&mut self, agent: Uuid, ev: &aurora_net::NetEvent) {
        match ev {
            aurora_net::NetEvent::MoneyTransaction {
                id,
                success,
                kind,
                source,
                source_group,
                dest,
                dest_group,
                amount,
                item,
                ..
            } => self.transaction(
                agent,
                *id,
                *success,
                *kind,
                (*source, *source_group),
                (*dest, *dest_group),
                *amount,
                item,
            ),
            aurora_net::NetEvent::Balance(balance) => self.balance(*balance),
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn transaction(
        &mut self,
        agent: Uuid,
        id: Uuid,
        success: bool,
        kind: i32,
        (source, source_group): (Uuid, bool),
        (dest, dest_group): (Uuid, bool),
        amount: i32,
        item: &str,
    ) {
        if self.file.is_none() {
            return;
        }
        if !id.is_nil() {
            if self.recent.contains(&id) {
                return;
            }
            self.recent.push_back(id);
            if self.recent.len() > RECENT {
                self.recent.pop_front();
            }
        }
        if !success || (source.is_nil() && dest.is_nil()) {
            return;
        }
        let you_paid = source == agent;
        let (other, group) = if you_paid { (dest, dest_group) } else { (source, source_group) };
        // a payment's description is "Payment" unless the payer typed one
        let object = if kind == aurora_net::trans::GIFT && item == "Payment" {
            String::new()
        } else {
            item.to_owned()
        };
        self.pending = Some(Transaction {
            other,
            group,
            change: if you_paid { -amount } else { amount },
            object,
            kind: kind_of(kind),
        });
    }

    fn balance(&mut self, balance: i32) {
        if self.file.is_none() {
            return;
        }
        let first = self.last_balance.is_none();
        let change = self.last_balance.map_or(0, |last| balance - last);
        self.last_balance = Some(balance);
        let line = match self.pending.take() {
            Some(t) => Line {
                time: String::new(),
                change: t.change,
                balance,
                other: t.other,
                group: t.group,
                object: t.object,
                kind: t.kind,
                since: Instant::now(),
            },
            None if first => Line {
                time: String::new(),
                change: 0,
                balance,
                other: Uuid::nil(),
                group: false,
                object: String::new(),
                kind: "balance at login".into(),
                since: Instant::now(),
            },
            // a balance refresh with nothing new
            None if change == 0 => return,
            None => Line {
                time: String::new(),
                change,
                balance,
                other: Uuid::nil(),
                group: false,
                object: String::new(),
                kind: "balance changed".into(),
                since: Instant::now(),
            },
        };
        let time = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        self.waiting.push(Line { time, ..line });
    }

    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    fn write(&self, lines: &[(Line, String)], currency: &str) {
        let Some(file) = &self.file else {
            return;
        };
        if let Some(dir) = file.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            log::warn!("money log: cannot create {}: {e}", dir.display());
            return;
        }
        let is_new = !file.exists();
        let mut text = String::new();
        if is_new {
            text.push_str(&format!(
                "# Every change of the {currency} balance, written by the viewer. Tab-separated:\n\
                 # time (UTC)\tchange\tbalance after\tfrom or to\tobject or item\tkind\tkey of from or to\n\
                 # Account: {}\n",
                self.account
            ));
        }
        for (l, name) in lines {
            let key = if l.other.is_nil() { String::new() } else { l.other.to_string() };
            text.push_str(&format!(
                "{}\t{}{}\t{}\t{}\t{}\t{}\t{}\n",
                l.time,
                if l.change > 0 { "+" } else { "" },
                l.change,
                l.balance,
                clean(name),
                clean(&l.object),
                l.kind,
                key
            ));
        }
        let result = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
            .and_then(|mut f| f.write_all(text.as_bytes()));
        if let Err(e) = result {
            log::warn!("money log: cannot write {}: {e}", file.display());
        }
    }
}

impl super::World {
    /// Write the money log's lines whose names are known (or waited for long
    /// enough), in order: a line never overtakes an earlier one.
    pub fn poll_money_log(&mut self) {
        if !self.money_log.is_waiting() {
            return;
        }
        let waiting = std::mem::take(&mut self.money_log.waiting);
        let mut ready = Vec::new();
        let mut rest = Vec::new();
        for line in waiting {
            if !rest.is_empty() {
                rest.push(line);
                continue;
            }
            let name = if line.other.is_nil() {
                Some(String::new())
            } else if line.group {
                let name = crate::ui::chat::app_link_group_name(self, line.other);
                (name != "…").then_some(name)
            } else {
                let name = self.social.avatar_names.complete_in(NameScope::World, &line.other);
                if name.is_none() {
                    self.social.want_name(line.other);
                }
                name
            };
            match name {
                Some(name) => ready.push((line, name)),
                None if line.since.elapsed() >= NAME_WAIT => ready.push((line, String::new())),
                None => rest.push(line),
            }
        }
        self.money_log.waiting = rest;
        if !ready.is_empty() {
            self.money_log.write(&ready, &self.grid_currency);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_folders_like_the_legacy_viewer() {
        assert_eq!(account_folder("Jane", "Doe", "agni"), "jane_doe");
        assert_eq!(account_folder("jane", "Resident", "agni"), "jane_resident");
        assert_eq!(account_folder("jane", "", "agni"), "jane_resident");
        assert_eq!(account_folder("Jane", "Doe", "aditi"), "jane_doe.second_life_beta");
        assert_eq!(account_folder("Jane", "Doe", "custom_example_org"), "jane_doe.custom_example_org");
    }

    #[test]
    fn kinds_like_fsmoneylog() {
        assert_eq!(kind_of(aurora_net::trans::GIFT), "payment");
        assert_eq!(kind_of(10003), "stipend");
        assert_eq!(kind_of(42), "transaction type 42");
    }

    #[test]
    fn transactions_take_their_own_amount_and_repeats_are_dropped() {
        let me = Uuid::from_u128(1);
        let them = Uuid::from_u128(2);
        let id = Uuid::from_u128(3);
        let mut log = MoneyLog::default();
        log.login(me, "Jane", "Doe", "agni");
        log.balance(100);
        log.transaction(me, id, true, aurora_net::trans::GIFT, (them, false), (me, false), 25, "Payment");
        log.balance(125);
        log.transaction(me, id, true, aurora_net::trans::GIFT, (them, false), (me, false), 25, "Payment");
        log.balance(125);
        log.balance(125);
        let kinds: Vec<_> = log.waiting.iter().map(|l| (l.kind.as_str(), l.change, l.balance)).collect();
        assert_eq!(kinds, vec![("balance at login", 0, 100), ("payment", 25, 125)]);
        assert_eq!(log.waiting[1].other, them);
        assert!(log.waiting[1].object.is_empty());
    }

    #[test]
    fn a_payment_made_is_negative_and_other_changes_are_logged() {
        let me = Uuid::from_u128(1);
        let them = Uuid::from_u128(2);
        let mut log = MoneyLog::default();
        log.login(me, "Jane", "Doe", "agni");
        log.balance(100);
        log.transaction(
            me,
            Uuid::from_u128(9),
            true,
            aurora_net::trans::PAY_OBJECT,
            (me, false),
            (them, false),
            10,
            "Vendor",
        );
        log.balance(90);
        log.balance(80);
        let lines: Vec<_> = log.waiting.iter().map(|l| (l.kind.as_str(), l.change)).collect();
        assert_eq!(
            lines,
            vec![("balance at login", 0), ("paid an object", -10), ("balance changed", -10)]
        );
        assert_eq!(log.waiting[1].object, "Vendor");
    }

    #[test]
    fn off_without_an_account_or_grid() {
        let mut log = MoneyLog::default();
        log.login(Uuid::nil(), "Jane", "Doe", "agni");
        log.balance(100);
        assert!(!log.is_waiting());
        log.login(Uuid::from_u128(1), "Jane", "Doe", "");
        log.balance(100);
        assert!(!log.is_waiting());
    }
}
