// Original copyright notices of the code this file ports or follows:
//   Companion Viewer, indra/newview/cvradartipline.cpp, cvradartipline.h,
//   app_settings/settings_per_account.xml (CVGreetingTipPatterns)
//     Copyright (C) 2026 Luna Witch
//     originally LGPL 2.1 only
// Translated to Rust and modified for this build from December 2026 on
// (dates in the Git history). LGPL 2.1 code is distributed here under
// GPL-3.0-or-later. See NOTICE.md.

//! What tip jars say about tips, kept for a minute so the money tracker can
//! name who really tipped. A jar owned by someone else (a club's) passes our
//! share on with llGiveMoney: the transaction then names the jar's owner
//! (the club's account, "Paid by an object") every time. The jar usually says or
//! IMs who tipped ("You received a L$ 200 tip from <agent link>."), and its
//! chat carries the owner's id, which is the transaction's payer: the two are
//! paired on that owner, the amount (when the line gives one) and the time.
//!
//! The patterns are a list of regular expressions per account, edited in the
//! money tracker's Tip Tracker window (`ui/money_tracker/tip_editor.rs`) and
//! kept in the account's `local_settings.json` (`tip_patterns`); without
//! one, Companion Viewer's defaults (CVGreetingTipPatterns). The first
//! capture group is the tipper, an agent link or a name written out.

use aurora_net::{ChatMessage, ChatSourceType, InstantMessage};
use regex::Regex;
use std::collections::{BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};
use uuid::Uuid;

/// How far apart a tip line and its transaction may come, either way.
pub const PAIR_WINDOW: Duration = Duration::from_secs(60);

/// At most this many lines are kept (a busy club's jars talk a lot).
const KEEP: usize = 64;

/// IM_FROM_TASK and IM_FROM_TASK_AS_ALERT: an object's llInstantMessage.
const FROM_TASK: [u8; 2] = [19, 31];

/// Companion Viewer's CVGreetingTipPatterns, the list of an account that
/// has not changed it.
pub const DEFAULT_PATTERNS: &[&str] = &[
    r"^You received a L\$ ?\d+ tip from (.+?)\s*\.?$",
    r"^(.+?) has just (tipped|donated)\b",
    r"^(.+?) has (tipped|donated)\b",
    r"^(.+?) just (tipped|donated)\b",
    r"^(.+?) (tipped|donated)\b",
    r"\bthank you so much,? (.+?),? for (the|your) (L\$ ?\d+ )?(tip|donation)\b",
    r"\bthanks so much,? (.+?),? for (the|your) (L\$ ?\d+ )?(tip|donation)\b",
    r"\bthank you,? (.+?),? for (the|your) (L\$ ?\d+ )?(tip|donation)\b",
    r"\bthanks,? (.+?),? for (the|your) (L\$ ?\d+ )?(tip|donation)\b",
    r"\btip of L\$ ?\d+ from (.+?)[.!]*$",
    r"\btip of \d+ from (.+?)[.!]*$",
    r"\bdonation of L\$ ?\d+ from (.+?)[.!]*$",
    r"\bdonation of \d+ from (.+?)[.!]*$",
];

/// A pattern as the tip lines use it: case ignored.
pub fn compile(pattern: &str) -> Result<Regex, regex::Error> {
    Regex::new(&format!("(?i){pattern}"))
}

static DEFAULTS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    DEFAULT_PATTERNS
        .iter()
        .map(|p| compile(p).expect("the built-in tip patterns compile"))
        .collect()
});

/// The key of the patterns in `local_settings.json`.
const PATTERNS_KEY: &str = "tip_patterns";

static AMOUNT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)L\$ ?(\d[\d,]*)|\b(?:tip|donation) of (\d[\d,]*)").expect("the amount pattern compiles"));

/// A line that looks about a tip, for the diagnostics of a missed one.
static TIPPISH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(tip|donat)").expect("the tip word pattern compiles"));

static AGENT_LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"secondlife:///app/agent/([0-9a-fA-F-]{36})/").expect("the agent link pattern compiles"));

/// Who a tip line says tipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tipper {
    /// An agent link: the name is looked up as any other.
    Resident(Uuid),
    /// A name written out, as the jar wrote it.
    Named(String),
}

#[derive(Clone, Debug, PartialEq)]
struct TipLine {
    /// Order of arrival, which names the line for [`Used`].
    serial: u64,
    owner: Uuid,
    amount: Option<i32>,
    tipper: Tipper,
    at: SystemTime,
}

/// The tip lines heard lately, oldest first.
#[derive(Default)]
pub struct TipLines {
    lines: VecDeque<TipLine>,
    next: u64,
    /// Diagnostics in the viewer's log: on when the account's
    /// `local_settings.json` says `"debug_tips": true` (see [`TipLines::login`]).
    pub debug: bool,
    /// The account's own patterns, as written and compiled; None: the defaults.
    patterns: Option<(Vec<String>, Vec<Regex>)>,
    /// The account's `local_settings.json`, once logged in.
    file: Option<PathBuf>,
}

/// The lines one reader (the money tracker, the money log) has paired
/// already: each reader pairs a line with one payment, and both see it.
#[derive(Default)]
pub struct Used(BTreeSet<u64>);

/// The tipper and the amount a line names, when it reads as a tip.
pub fn read_tip(line: &str, patterns: &[Regex]) -> Option<(Tipper, Option<i32>)> {
    let line = line.trim();
    let found = patterns.iter().find_map(|re| re.captures(line))?;
    let tipper = found.get(1).map_or(found[0].trim(), |m| m.as_str().trim());
    let tipper = match AGENT_LINK.captures(tipper).and_then(|c| Uuid::parse_str(&c[1]).ok()) {
        Some(id) => Tipper::Resident(id),
        // "Name Resident" is the user name "name"
        None => Tipper::Named(tipper.strip_suffix(" Resident").unwrap_or(tipper).to_owned()),
    };
    if tipper == Tipper::Named(String::new()) {
        return None;
    }
    let amount = AMOUNT.captures(line).and_then(|c| {
        let digits = c.get(1).or_else(|| c.get(2))?.as_str().replace(',', "");
        digits.parse().ok()
    });
    Some((tipper, amount))
}

/// The account's `local_settings.json`, this build's own per-account
/// switches, as a JSON object (empty when missing or unreadable).
fn read_local(file: &std::path::Path) -> serde_json::Map<String, serde_json::Value> {
    let Ok(text) = std::fs::read_to_string(file) else {
        return Default::default();
    };
    match serde_json::from_str(&text) {
        Ok(serde_json::Value::Object(map)) => map,
        Ok(_) | Err(_) => {
            log::warn!("tips: {} is not a JSON object", file.display());
            Default::default()
        }
    }
}

impl TipLines {
    /// A new session of `agent`: the lines heard go; the debug switch and
    /// the patterns are read from the account's `local_settings.json`.
    pub fn login(&mut self, agent: Uuid) {
        let file = crate::settings::default_chat_log_dir()
            .join(agent.to_string())
            .join("local_settings.json");
        let local = read_local(&file);
        let patterns = local.get(PATTERNS_KEY).and_then(|v| v.as_array()).map(|list| {
            let lines: Vec<String> = list.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
            let compiled = lines
                .iter()
                .filter_map(|p| compile(p).inspect_err(|e| log::warn!("tips: pattern {p:?} skipped: {e}")).ok())
                .collect();
            (lines, compiled)
        });
        *self = Self {
            debug: local.get("debug_tips").and_then(|v| v.as_bool()).unwrap_or(false),
            patterns,
            file: Some(file),
            ..Self::default()
        };
        if self.debug {
            log::info!(
                "tips: diagnostics on, {} patterns",
                if self.patterns.is_some() { "the account's" } else { "the default" }
            );
        }
    }

    /// The patterns in use, compiled.
    fn patterns(&self) -> &[Regex] {
        self.patterns.as_ref().map_or(&DEFAULTS, |(_, compiled)| compiled)
    }

    /// The patterns in use, as written.
    pub fn pattern_lines(&self) -> Vec<String> {
        match &self.patterns {
            Some((lines, _)) => lines.clone(),
            None => DEFAULT_PATTERNS.iter().map(|p| (*p).to_owned()).collect(),
        }
    }

    /// Whether patterns can be saved: an account is logged in.
    pub fn can_save(&self) -> bool {
        self.file.is_some()
    }

    /// Use these patterns (every one compiles) and save them in the
    /// account's `local_settings.json`; the defaults, or none, take the
    /// account back to the defaults.
    pub fn set_patterns(&mut self, lines: Vec<String>) -> Result<(), String> {
        let compiled = lines
            .iter()
            .map(|p| compile(p))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        let is_default = lines.is_empty() || lines.iter().map(String::as_str).eq(DEFAULT_PATTERNS.iter().copied());
        self.patterns = (!is_default).then(|| (lines.clone(), compiled));
        let Some(file) = &self.file else {
            return Ok(());
        };
        let mut local = read_local(file);
        if is_default {
            local.remove(PATTERNS_KEY);
        } else {
            local.insert(PATTERNS_KEY.into(), lines.into());
        }
        let text = serde_json::to_string_pretty(&local).map_err(|e| e.to_string())?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(file, text + "\n").map_err(|e| format!("{}: {e}", file.display()))
    }

    /// Nearby chat: an object's line may be a tip jar's.
    pub fn chat(&mut self, c: &ChatMessage) {
        if c.source_type == ChatSourceType::Object {
            self.heard(c.owner_id, &c.message, SystemTime::now());
        }
    }

    /// An instant message: an object's (from its owner's id) may be a tip
    /// jar's.
    pub fn im(&mut self, im: &InstantMessage) {
        if FROM_TASK.contains(&im.dialog) && !im.offline {
            self.heard(im.from_agent_id, &im.message, SystemTime::now());
        }
    }

    /// A line from an object owned by `owner`, heard at `at`.
    pub fn heard(&mut self, owner: Uuid, text: &str, at: SystemTime) {
        if owner.is_nil() {
            return;
        }
        let Some((tipper, amount)) = read_tip(text, self.patterns()) else {
            // a jar's line the patterns miss: a new format to add
            if self.debug && TIPPISH.is_match(text) {
                log::info!("tips: not read as a tip, from an object of {owner}: {text:?}");
            }
            return;
        };
        if self.debug {
            log::info!(
                "tips: line {} from an object of {owner}: {tipper:?}, L$ {amount:?}: {text:?}",
                self.next
            );
        }
        self.forget(at);
        if self.lines.len() >= KEEP {
            self.lines.pop_front();
        }
        self.lines.push_back(TipLine {
            serial: self.next,
            owner,
            amount,
            tipper,
            at,
        });
        self.next += 1;
    }

    /// The tipper of L$ `amount` paid at `at` by an object of `owner`: the
    /// oldest line that fits and that this reader has not used yet.
    pub fn find(&self, owner: Uuid, amount: i32, at: SystemTime, used: &mut Used) -> Option<Tipper> {
        let near = |t: SystemTime| {
            let gap = t.duration_since(at).or_else(|_| at.duration_since(t)).unwrap_or_default();
            gap <= PAIR_WINDOW
        };
        // the lines forgotten are no longer worth remembering
        if let Some(oldest) = self.lines.front() {
            used.0.retain(|&n| n >= oldest.serial);
        }
        let line = self
            .lines
            .iter()
            .find(|l| l.owner == owner && l.amount.is_none_or(|a| a == amount) && near(l.at) && !used.0.contains(&l.serial));
        let line = line?;
        used.0.insert(line.serial);
        if self.debug {
            log::info!("tips: L$ {amount} paid by an object of {owner} paired with line {}", line.serial);
        }
        Some(line.tipper.clone())
    }

    /// Drop the lines too old to pair with anything coming now.
    fn forget(&mut self, now: SystemTime) {
        let stale = |l: &TipLine| now.duration_since(l.at).is_ok_and(|d| d > PAIR_WINDOW * 2);
        while self.lines.front().is_some_and(stale) {
            self.lines.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLUB: Uuid = Uuid::from_u128(0xC1);
    const FAN: &str = "bd055e88-2073-4425-9d5e-443c916a5f56";

    fn at(s: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000 + s)
    }

    #[test]
    fn the_common_jars_read_as_tips() {
        let fan = Uuid::parse_str(FAN).unwrap();
        assert_eq!(
            read_tip(
                &format!("You received a L$ 200 tip from secondlife:///app/agent/{FAN}/about."),
                &DEFAULTS
            ),
            Some((Tipper::Resident(fan), Some(200)))
        );
        assert_eq!(
            read_tip("Moth (Moth Sample) tipped L$50!", &DEFAULTS),
            Some((Tipper::Named("Moth (Moth Sample)".into()), Some(50)))
        );
        assert_eq!(
            read_tip("Wren Resident has just tipped the DJ", &DEFAULTS),
            Some((Tipper::Named("Wren".into()), None))
        );
        assert_eq!(
            read_tip("Thank you so much, Ada Sample, for the L$500 tip!", &DEFAULTS),
            Some((Tipper::Named("Ada Sample".into()), Some(500)))
        );
        assert_eq!(
            read_tip("Thanks for the donation of 75 from Ada Sample.", &DEFAULTS),
            Some((Tipper::Named("Ada Sample".into()), Some(75)))
        );
    }

    /// "<agent link> tipped L$120.", which a viewer shows as "Display Name
    /// (user.name) tipped L$120.": the link is the tipper, whatever its
    /// ending, written bare or with a label.
    #[test]
    fn a_line_opening_with_an_agent_link_names_that_resident() {
        let fan = Uuid::parse_str(FAN).unwrap();
        for ending in ["about", "inspect", "displayname", "completename", "username"] {
            assert_eq!(
                read_tip(&format!("secondlife:///app/agent/{FAN}/{ending} tipped L$120."), &DEFAULTS),
                Some((Tipper::Resident(fan), Some(120))),
                "{ending}"
            );
        }
        assert_eq!(
            read_tip(
                &format!("[secondlife:///app/agent/{FAN}/about Ada Sample] tipped L$120."),
                &DEFAULTS
            ),
            Some((Tipper::Resident(fan), Some(120)))
        );
        // the id may come in capitals
        assert_eq!(
            read_tip(
                &format!("secondlife:///app/agent/{}/about tipped L$120.", FAN.to_uppercase()),
                &DEFAULTS
            ),
            Some((Tipper::Resident(fan), Some(120)))
        );
    }

    #[test]
    fn other_lines_are_not_tips() {
        assert_eq!(read_tip("Ada Sample tipped L$1,000!", &DEFAULTS).and_then(|t| t.1), Some(1000));
        assert_eq!(read_tip("New visitors:", &DEFAULTS), None);
        assert_eq!(read_tip("Thanks for that RAD tip!", &DEFAULTS), None);
        assert_eq!(read_tip("Ada Sample, thank you for tipping the club", &DEFAULTS), None);
    }

    #[test]
    fn a_line_pairs_with_its_owner_amount_and_time_once() {
        let mut t = TipLines::default();
        t.heard(CLUB, "Ada Sample tipped L$100!", at(10));
        let (mut used, mut other_reader) = (Used::default(), Used::default());
        // another owner's jar, another amount, too late: no
        assert_eq!(t.find(Uuid::from_u128(0xC2), 100, at(10), &mut used), None);
        assert_eq!(t.find(CLUB, 250, at(10), &mut used), None);
        assert_eq!(t.find(CLUB, 100, at(200), &mut used), None);
        // the payment may come before the line: either way
        assert_eq!(t.find(CLUB, 100, at(0), &mut used), Some(Tipper::Named("Ada Sample".into())));
        assert_eq!(t.find(CLUB, 100, at(10), &mut used), None);
        // another reader still has it
        assert_eq!(
            t.find(CLUB, 100, at(0), &mut other_reader),
            Some(Tipper::Named("Ada Sample".into()))
        );
    }

    #[test]
    fn a_line_without_an_amount_fits_any_and_the_oldest_goes_first() {
        let mut t = TipLines::default();
        t.heard(CLUB, "Ada Sample has just tipped", at(0));
        t.heard(CLUB, "Bo Sample has just tipped", at(5));
        let mut used = Used::default();
        assert_eq!(t.find(CLUB, 40, at(6), &mut used), Some(Tipper::Named("Ada Sample".into())));
        assert_eq!(t.find(CLUB, 90, at(6), &mut used), Some(Tipper::Named("Bo Sample".into())));
    }

    #[test]
    fn old_lines_are_forgotten_and_the_list_stays_short() {
        let mut t = TipLines::default();
        t.heard(CLUB, "Ada Sample tipped L$1", at(0));
        t.heard(CLUB, "Bo Sample tipped L$2", at(1000));
        assert_eq!(t.lines.len(), 1);
        for n in 0..200 {
            t.heard(CLUB, "Bo Sample tipped L$2", at(1000 + n % 10));
        }
        assert_eq!(t.lines.len(), KEEP);
        // no owner: nothing to pair with
        t.heard(Uuid::nil(), "Bo Sample tipped L$3", at(1000));
        assert!(t.lines.iter().all(|l| l.amount == Some(2)));
    }

    #[test]
    fn an_accounts_patterns_replace_the_defaults_and_are_saved() {
        let dir = std::env::temp_dir().join(format!("aurora-tip-patterns-{}", std::process::id()));
        let file = dir.join("local_settings.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&file, r#"{"debug_tips": true}"#).unwrap();
        let mut t = TipLines {
            file: Some(file.clone()),
            ..TipLines::default()
        };
        // a pattern that does not compile: nothing changes
        assert!(t.set_patterns(vec!["(".into()]).is_err());
        assert_eq!(t.pattern_lines().len(), DEFAULT_PATTERNS.len());
        t.set_patterns(vec![r"^(.+?) fed the jar".into()]).unwrap();
        t.heard(CLUB, "Ada Sample fed the jar L$5", at(0));
        t.heard(CLUB, "Bo Sample tipped L$5", at(0));
        assert_eq!(t.lines.len(), 1);
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["debug_tips"], true);
        assert_eq!(saved[PATTERNS_KEY][0], r"^(.+?) fed the jar");
        // the defaults again: the key goes
        t.set_patterns(Vec::new()).unwrap();
        let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert!(saved.get(PATTERNS_KEY).is_none() && saved["debug_tips"] == true);
        assert_eq!(t.pattern_lines().len(), DEFAULT_PATTERNS.len());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
