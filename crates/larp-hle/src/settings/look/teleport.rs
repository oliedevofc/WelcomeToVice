//! Welcome to Vice: the F1 menu's Teleport tab (the jumps are
//! `crate::travel`'s): its rows, what they show and what a press on them
//! does. As the Teleport page of our menu before (VIctory): the map's point,
//! the places known from the start, the user's own, back and up.

use super::super::menu::{CONFIRM, RESET, RIGHT};
use super::{Control, Item, Line, Section, Tab, t};
use crate::travel::{self, Place};

/// A row of the tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::settings) enum Row {
    /// The place under the cursor of the title's map.
    Map,
    /// One of `travel::KNOWN`.
    Known(usize),
    /// One of the user's own, kept.
    Slot(usize),
    /// Keeps where the player is as the first free one.
    Keep,
    /// Back where the player was before the last jump.
    Before,
    /// 3 m up.
    Lift,
}

/// The sections of the places known (indexes into `travel::KNOWN`).
const KNOWN_SECTIONS: [(&str, std::ops::Range<usize>); 4] = [
    ("look.section.travel_key_lento", 0..4),
    ("look.section.travel_shops", 4..10),
    ("look.section.travel_clothes", 10..15),
    ("look.section.travel_other", 15..17),
];

/// The tab as it stands: the user's places kept, room for another, a jump
/// to go back from.
pub(super) fn tab() -> Tab {
    let mut sections = vec![Section { title: "look.section.travel_map", items: vec![Item::Travel(Row::Map)] }];
    for (title, range) in KNOWN_SECTIONS {
        sections.push(Section { title, items: range.map(|i| Item::Travel(Row::Known(i))).collect() });
    }
    let mut mine: Vec<Item> = (0..travel::SLOTS).filter(|&i| travel::slot(i).is_some()).map(|i| Item::Travel(Row::Slot(i))).collect();
    if travel::free().is_some() {
        mine.push(Item::Travel(Row::Keep));
    }
    sections.push(Section { title: "look.section.travel_mine", items: mine });
    let mut jump = Vec::new();
    if travel::before().is_some() {
        jump.push(Item::Travel(Row::Before));
    }
    jump.push(Item::Travel(Row::Lift));
    sections.push(Section { title: "look.section.travel_jump", items: jump });
    Tab { name: "look.tab.travel", sections }
}

fn label(row: Row) -> String {
    match row {
        Row::Map => t("look.travel.map.label").to_owned(),
        Row::Known(i) => travel::KNOWN[i].0.to_owned(),
        Row::Slot(i) => travel::name(i),
        Row::Keep => t("look.travel.keep.label").to_owned(),
        Row::Before => t("look.travel.before.label").to_owned(),
        Row::Lift => t("look.travel.lift.label").to_owned(),
    }
}

/// A row as the list shows it: the distance to the place, from `here`.
pub(super) fn line(row: Row, here: Option<Place>) -> Line {
    let far = |to| travel::far(here, to);
    let value = match row {
        Row::Map => travel::map_point().map_or_else(|| t("look.travel.map.closed").to_owned(), far),
        Row::Known(i) => far(travel::KNOWN[i].1),
        Row::Slot(i) => travel::slot(i).map_or_else(String::new, far),
        Row::Keep => t("look.travel.keep.value").to_owned(),
        Row::Before => travel::before().map_or_else(String::new, far),
        Row::Lift => t("look.travel.lift.value").to_owned(),
    };
    let value = if value.is_empty() { "—".to_owned() } else { value };
    Line::Row { label: label(row), values: vec![value.clone()], value, control: Control::Choice, dim: here.is_none(), pending: false }
}

/// The help of the row picked: its title, its text, no values, its notes.
pub(super) fn help(row: Row, here: Option<Place>) -> (String, String, Vec<(String, bool)>, Vec<String>) {
    let about = match row {
        Row::Map => "look.travel.map.about",
        Row::Known(_) => "look.travel.known.about",
        Row::Slot(_) => "look.travel.slot.about",
        Row::Keep => "look.travel.keep.about",
        Row::Before => "look.travel.before.about",
        Row::Lift => "look.travel.lift.about",
    };
    let mut notes = Vec::new();
    if here.is_none() {
        notes.push(t("look.travel.no_player").to_owned());
    }
    notes.push(format!("\t{}", t("look.travel.still")));
    (label(row), t(about).to_owned(), Vec::new(), notes)
}

/// A press on the row: what to say (none: nothing done).
pub(super) fn act(row: Row, act: u32) -> Option<String> {
    let go = act & CONFIRM != 0;
    Some(match row {
        Row::Map if go => travel::jump_map(),
        Row::Known(i) if go => travel::jump(travel::KNOWN[i].1),
        Row::Slot(i) if go => travel::slot(i).map_or_else(String::new, travel::jump),
        Row::Slot(i) if act & RIGHT != 0 => travel::keep(i),
        Row::Slot(i) if act & RESET != 0 => {
            travel::clear(i);
            t("travel.say.cleared").to_owned()
        }
        Row::Keep if go => travel::free().map_or_else(|| t("travel.say.full").to_owned(), travel::keep),
        Row::Before if go => travel::before().map_or_else(|| t("travel.say.no_jump").to_owned(), travel::jump),
        Row::Lift if go => travel::lift(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sections name every place known, once each and in order.
    #[test]
    fn the_sections_cover_the_places() {
        let all: Vec<usize> = KNOWN_SECTIONS.iter().flat_map(|(_, r)| r.clone()).collect();
        assert_eq!(all, (0..travel::KNOWN.len()).collect::<Vec<_>>());
    }

    /// Without the title (a test) the rows show no distance, and a press
    /// that would jump says why it cannot.
    #[test]
    fn rows_without_the_title() {
        let Line::Row { value, dim, .. } = line(Row::Known(0), None) else { panic!("a row") };
        assert_eq!((value.as_str(), dim), ("—", true));
        assert_eq!(act(Row::Known(0), CONFIRM).as_deref(), Some(t("travel.say.no_player")));
        assert_eq!(act(Row::Known(0), RIGHT), None);
        assert_eq!(act(Row::Map, CONFIRM).as_deref(), Some(t("travel.say.open_map")));
        let tab = tab();
        assert_eq!(tab.sections.len(), 7);
        assert!(tab.sections.last().is_some_and(|s| s.items.contains(&Item::Travel(Row::Lift))));
    }
}
