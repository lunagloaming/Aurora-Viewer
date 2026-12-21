//! Who really tipped, and whether they were thanked, for the money tracker's
//! rows (this build's own, not Firestorm's).
//!
//! A tip passed on by a jar someone else owns is recorded under the jar's
//! owner (`Paid by an object`), the same name row after row. A row like that,
//! still fresh, takes the tipper of a tip line the jar said about the same
//! time (`world::tip_lines`) and shows them instead, with their picture and
//! profile when the line linked them. The row's detail still names the jar.
//!
//! "Thanked" is a tick the user sets by hand on received rows, for the
//! session, like the list itself.

use super::{Party, Payment, party_name, trans};
use crate::world::World;
use crate::world::tip_lines::{PAIR_WINDOW, TipLines, Tipper, Used};
use std::collections::{HashMap, HashSet};
use std::time::SystemTime;
use uuid::Uuid;

#[derive(Default)]
pub struct Tips {
    /// The tipper found for a row (its serial).
    tippers: HashMap<u64, Tipper>,
    /// Rows ticked as thanked.
    thanked: HashSet<u64>,
    /// The tip lines paired already.
    used: Used,
}

/// Whether a row is a payment from an object of someone else's, which a
/// tip line can name: the owner's id, if so.
fn passed_on(x: &Payment) -> Option<Uuid> {
    if !x.received || x.kind != trans::OBJECT_PAYS {
        return None;
    }
    match x.party {
        Party::Resident(id) | Party::Group(id) => Some(id),
        Party::System => None,
    }
}

impl Tips {
    /// Give the fresh rows that need one the tipper of a tip line, once
    /// each; returns the residents found, for the name lookup.
    pub fn pair(&mut self, payments: &[Payment], lines: &TipLines, now: SystemTime) -> Vec<Uuid> {
        let mut found = Vec::new();
        for x in payments {
            let fresh = now.duration_since(x.time).map_or(true, |d| d <= PAIR_WINDOW);
            let Some(owner) = passed_on(x).filter(|_| fresh && !self.tippers.contains_key(&x.serial)) else {
                continue;
            };
            if let Some(tipper) = lines.find(owner, x.amount, x.time, &mut self.used) {
                if let Tipper::Resident(id) = tipper {
                    found.push(id);
                }
                self.tippers.insert(x.serial, tipper);
            }
        }
        found
    }

    /// Who the row names: the tipper when one was found.
    pub fn party(&self, x: &Payment) -> Party {
        match self.tippers.get(&x.serial) {
            Some(Tipper::Resident(id)) => Party::Resident(*id),
            _ => x.party,
        }
    }

    /// The row's name: the tipper's when one was found.
    pub fn name(&self, world: &World, x: &Payment) -> String {
        match self.tippers.get(&x.serial) {
            Some(Tipper::Resident(id)) => world.social.display_name_of(id),
            Some(Tipper::Named(name)) => name.clone(),
            None => party_name(world, x),
        }
    }

    pub fn thanked(&self, serial: u64) -> bool {
        self.thanked.contains(&serial)
    }

    pub fn set_thanked(&mut self, serial: u64, on: bool) {
        if on {
            self.thanked.insert(serial);
        } else {
            self.thanked.remove(&serial);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const CLUB: Uuid = Uuid::from_u128(0xC1);
    const FAN: Uuid = Uuid::from_u128(0xF1);

    fn at(s: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_790_000_000 + s)
    }

    fn rows() -> super::super::Tracker {
        let mut t = super::super::Tracker::default();
        t.push(at(0), Party::Resident(CLUB), true, 200, trans::OBJECT_PAYS, "Club - tip jar");
        // our own jar: the payer is the tipper already
        t.push(at(1), Party::Resident(FAN), true, 200, trans::PAY_OBJECT, "My tip jar");
        t.push(at(2), Party::Resident(CLUB), true, 300, trans::OBJECT_PAYS, "Club - tip jar");
        t
    }

    #[test]
    fn a_passed_on_tip_takes_the_tipper_of_its_line() {
        let t = rows();
        let mut lines = TipLines::default();
        let link = format!("You received a L$ 200 tip from secondlife:///app/agent/{FAN}/about.");
        lines.heard(CLUB, &link, at(3));
        lines.heard(CLUB, "Ada Sample tipped L$300!", at(4));
        let mut tips = Tips::default();
        assert_eq!(tips.pair(t.payments(), &lines, at(5)), [FAN]);
        let p = t.payments();
        assert_eq!(tips.party(&p[0]), Party::Resident(FAN));
        assert_eq!(tips.tippers.get(&p[1].serial), None);
        assert_eq!(tips.tippers.get(&p[2].serial), Some(&Tipper::Named("Ada Sample".into())));
        // the line was used: a second pass finds nothing more
        assert!(tips.pair(p, &lines, at(6)).is_empty());
    }

    /// "<agent link> tipped L$120." from the club's jar names the resident
    /// on the L$ 120 the club's jar passed on, in place of the club.
    #[test]
    fn a_line_opening_with_an_agent_link_names_the_resident_of_the_row() {
        let mut t = super::super::Tracker::default();
        t.push(at(0), Party::Resident(CLUB), true, 120, trans::OBJECT_PAYS, "Club - tip jar");
        let mut lines = TipLines::default();
        lines.heard(CLUB, &format!("secondlife:///app/agent/{FAN}/about tipped L$120."), at(1));
        let mut tips = Tips::default();
        // the resident's name is wanted, to show it
        assert_eq!(tips.pair(t.payments(), &lines, at(2)), [FAN]);
        assert_eq!(tips.party(&t.payments()[0]), Party::Resident(FAN));
    }

    #[test]
    fn a_line_that_comes_later_still_names_a_fresh_row_but_not_an_old_one() {
        let t = rows();
        let mut tips = Tips::default();
        let mut lines = TipLines::default();
        assert!(tips.pair(t.payments(), &lines, at(1)).is_empty());
        lines.heard(CLUB, "Ada Sample tipped L$200!", at(20));
        tips.pair(t.payments(), &lines, at(20));
        assert_eq!(tips.tippers.get(&0), Some(&Tipper::Named("Ada Sample".into())));
        lines.heard(CLUB, "Bo Sample tipped L$300!", at(300));
        tips.pair(t.payments(), &lines, at(300));
        assert_eq!(tips.tippers.get(&2), None);
    }

    #[test]
    fn thanked_is_a_tick_per_row() {
        let mut tips = Tips::default();
        tips.set_thanked(3, true);
        assert!(tips.thanked(3) && !tips.thanked(4));
        tips.set_thanked(3, false);
        assert!(!tips.thanked(3));
    }
}
