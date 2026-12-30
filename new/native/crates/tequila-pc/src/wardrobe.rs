//! "Story Outfits & Gear" (`LARP_X_OUTFITS_LIST=1`): the suits the player's character wore in missions, kept in `my-outfits.json` ([`kept`]), and single
//! pieces of gear, bodysuits, uniforms and the title's own named outfits, to choose from and put on. A lock of the story's keeps nothing out, it is only
//! told; what is paid for is not in it ([`crate::outfits`]). This is what the list holds and what is chosen; [`crate::panels`] gives it the keys and pads, which the
//! game does not get meanwhile, and paints it; [`crate::outfits`] looks at the title for it; [`crate::dress`] puts the clothes on.
//!
//! It opens with F4, with a pad's combination (`outfits` in `LARP_PAD_HOTKEYS`), and, once its number is known, by itself with the title's own outfits
//! menu: `LARP_X_OUTFITS_MENU=<hash>`, or `<hash>=<state>` where only that state of the menu means open.
//!
//! The title's mission flag does not say whether a mission was passed or given up. A suit is entered when its mission has ended, either way: one entered
//! too much is a line in a list, one left out is lost. How many stories waited before and after is kept with it.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::achievements::page::{Go, date};
use crate::dress::{self, Answer, Piece};
use crate::panels::awards::Prompts;
use crate::panels::awards::outfits_list::{Entry, Line, ListView};

mod kept;
use kept::{Kept, hashes};
pub(crate) use kept::Part;

const TITLE: &str = "Story Outfits & Gear";
const OWN: &str = "My own clothes";
const LOCKED: &str = "locked";
const NO_SUITS: &str = "Outfits you wear in missions show up here once the mission is done.";
/// Entries a page (left and right).
const PAGE: usize = 8;

/// The kinds of gear in the list of known pieces: the word there, what one is called, its group.
const GEAR: [(&str, &str, &str); 11] = [
    ("fullsuit", "Full suit", "Full bodysuits"),
    ("jumpsuit", "Jumpsuit", "Full bodysuits"),
    ("bodysuit", "Bodysuit", "Bodysuits and swimwear"),
    ("uniform", "Uniform", "Uniforms"),
    ("gloves", "Gloves", "Gear: gloves"),
    ("armor", "Body armor", "Gear: vests"),
    ("vest", "Vest", "Gear: vests"),
    ("helmet", "Helmet", "Gear: helmets"),
    ("mask", "Tactical mask", "Gear: masks"),
    ("boots", "Tactical boots", "Gear: boots"),
    // (Its groups are [`NAMED_GROUPS`].)
    (NAMED, "Game outfit", ""),
];

/// The kind of the title's own named outfits: it has numbers for them, no names. So many to a group, for the buttons that go from group to group.
pub(crate) const NAMED: &str = "outfit";
const TO_A_GROUP: usize = 50;
const LAST_GROUP: usize = 100;
static NAMED_GROUPS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let name = |i: usize| if i < LAST_GROUP { format!("Game outfits {} to {}", i * TO_A_GROUP + 1, (i + 1) * TO_A_GROUP) } else { format!("Game outfits from {} on", i * TO_A_GROUP + 1) };
    (0..=LAST_GROUP).map(name).collect()
});

/// Something there is, whether it is offered or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Known {
    /// As in the list of known pieces, or [`NAMED`].
    pub(crate) kind: String,
    /// The piece's number, or that of the outfit's name.
    pub(crate) hash: u32,
    /// What is put on.
    pub(crate) part: Part,
    /// What is seen on the character then.
    pub(crate) pieces: BTreeSet<u32>,
    /// In place of the clothes, not over them.
    pub(crate) whole: bool,
    pub(crate) out: Option<Out>,
}

/// Why it is not offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Out {
    /// Made for the other one's body, or the title has no record of it.
    OtherBody,
    /// Bought, or part of an edition or a membership.
    Paid,
}

/// The list of known pieces, where the player has none beside `settings.ini`.
pub(crate) const KNOWN: &str = include_str!("wardrobe/gear-candidates.txt");

/// The names some of them have: lines `number name`.
const NAMES: &str = include_str!("wardrobe/names.txt");

fn names() -> BTreeMap<u32, &'static str> {
    let line = |line: &'static str| {
        let (hash, name) = line.split_once(' ')?;
        Some((u32::from_str_radix(hash, 16).ok()?, name.trim()))
    };
    NAMES.lines().filter_map(line).collect()
}

/// What can be chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    Own,
    /// By its pieces: its place in the list may change.
    Suit(BTreeSet<u32>),
    Gear(u32),
}

/// What [`crate::dress`] is to do.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Order {
    Own,
    Wear { name: String, parts: Vec<Part>, whole: bool },
}

/// A piece of gear that may be offered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    group: &'static str,
    name: String,
    hash: u32,
    /// A small mark: the title has it locked.
    about: &'static str,
    part: Part,
    pieces: BTreeSet<u32>,
    whole: bool,
}

/// What the title says of the known pieces, for the log and the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Census {
    offered: usize,
    /// Of those offered: locked, and those the title says nothing of.
    locked: usize,
    unsaid: usize,
    /// Left out: not for this body; paid for.
    other_body: usize,
    paid: usize,
}

/// What a mission left: suits by character, and the waiting stories before and after.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Worn {
    suits: Vec<(u32, Vec<Part>)>,
    waiting: [Option<u32>; 2],
}

/// Tells the suits of a mission from the character's own clothes.
#[derive(Default)]
struct Tracker {
    mission: bool,
    waiting: Option<u32>,
    /// What each character had on outside a mission last.
    own: BTreeMap<u32, BTreeSet<u32>>,
    worn: Vec<(u32, Vec<Part>)>,
    /// Of characters whose own clothes nobody saw yet: decided once they are seen outside a mission.
    unsure: Vec<(u32, Vec<Part>, [Option<u32>; 2])>,
}

impl Tracker {
    /// One look: whether a mission is on, how many stories wait, who wears what (the same for two looks in a row).
    fn see(&mut self, mission: Option<bool>, waiting: Option<u32>, look: Option<(u32, &[Part])>) -> Vec<Worn> {
        let mut ended = Vec::new();
        let Some(mission) = mission else { return ended };
        if mission && !self.mission {
            (self.waiting, self.worn) = (waiting, Vec::new());
        }
        if !mission && self.mission {
            let both = [self.waiting, waiting];
            let all = std::mem::take(&mut self.worn);
            // (A suit without its mask for a while is no other one.)
            let part_of_another = |(who, parts): &(u32, Vec<Part>)| {
                let one = hashes(parts);
                all.iter().any(|(other, more)| other == who && hashes(more).len() > one.len() && one.is_subset(&hashes(more)))
            };
            let (sure, unsure): (Vec<_>, Vec<_>) = all.iter().filter(|suit| !part_of_another(suit)).cloned().partition(|(who, _)| self.own.contains_key(who));
            self.unsure.extend(unsure.into_iter().map(|(who, parts)| (who, parts, both)));
            if !sure.is_empty() {
                ended.push(Worn { suits: sure, waiting: both });
            }
        }
        // (In the look in which a mission ends the suit may still be on: that one counts for nothing.)
        let steady = mission == self.mission;
        self.mission = mission;
        let Some((who, parts)) = look.filter(|(_, parts)| !parts.is_empty()) else { return ended };
        let on = hashes(parts);
        if mission {
            let own = self.own.get(&who).is_some_and(|own| on.is_subset(own));
            if !own && !self.worn.iter().any(|(other, worn)| *other == who && hashes(worn) == on) {
                self.worn.push((who, parts.to_vec()));
            }
        } else if steady {
            for (_, parts, waiting) in self.unsure.extract_if(.., |(other, ..)| *other == who) {
                if !hashes(&parts).is_subset(&on) {
                    ended.push(Worn { suits: vec![(who, parts)], waiting });
                }
            }
            self.own.insert(who, on);
        }
        ended
    }
}

/// The title's outfits menu, which the list opens with.
#[derive(Debug, PartialEq, Eq)]
struct Menu {
    hash: u32,
    /// The state that means open; without one, any but the one it had when the player was first seen in the world.
    open: Option<u8>,
    rest: Option<Option<u8>>,
    was: bool,
}

impl Menu {
    fn of(set: &str) -> Option<Menu> {
        let (hash, open) = set.trim().split_once('=').map_or((set.trim(), None), |(hash, open)| (hash.trim(), Some(open.trim())));
        let hash = u32::from_str_radix(hash.trim_start_matches("0x"), 16).ok().filter(|h| *h != 0)?;
        let open = match open {
            Some(open) => Some(open.parse().ok()?),
            None => None,
        };
        Some(Menu { hash, open, rest: None, was: false })
    }

    /// Its state now (none: the title does not have it). Says whether it was just opened or closed.
    fn see(&mut self, state: Option<u8>, in_world: bool) -> Option<bool> {
        if self.rest.is_none() && !in_world {
            return None;
        }
        let rest = *self.rest.get_or_insert(state);
        let open = match self.open {
            Some(open) => state == Some(open),
            None => state.is_some() && state != rest,
        };
        (std::mem::replace(&mut self.was, open) != open).then_some(open)
    }
}

#[derive(Default)]
struct Wardrobe {
    /// Where the suits are kept; none: they are not written (the file could not be read).
    file: Option<PathBuf>,
    kept: Kept,
    /// Pieces that make a suit a "Full suit" or a "Uniform".
    kinds: BTreeMap<u32, &'static str>,
    tracker: Tracker,
    character: Option<u32>,
    /// What the character has on.
    on: BTreeSet<u32>,
    gear: Vec<Offer>,
    names: BTreeMap<u32, &'static str>,
    census: Option<Census>,
    /// Pieces of kept suits that are known to be paid for; and whether that is still to be found out (then no suit is in the list).
    paid: BTreeSet<u32>,
    unsure: bool,
    /// The chosen line: 0 is the own clothes, then the suits, then the gear.
    at: usize,
    /// What is on of ours.
    whole: Option<BTreeSet<u32>>,
    single: BTreeSet<u32>,
    /// What was asked for and is not answered yet.
    asked: Option<Pick>,
    /// ... and not said to [`crate::dress`] yet: the title's outfits menu is open, in which nobody can be dressed.
    waits: Option<Order>,
    refused: Option<&'static str>,
    pad: bool,
    /// The title's menu opened the list, and closes it too.
    by_menu: bool,
}

impl Wardrobe {
    fn suits(&self) -> impl Iterator<Item = &kept::Suit> {
        // (One that is not known to be paid for stays: the character had it on, by the game's own doing.)
        self.kept.suits.iter().filter(|s| Some(s.character) == self.character && !self.unsure && !s.parts.iter().any(|p| self.paid.contains(&p.hash)))
    }

    /// All that can be chosen, from top to bottom, with its group.
    fn picks(&self) -> Vec<(&'static str, Pick)> {
        let own = std::iter::once(("", Pick::Own));
        let suits = self.suits().map(|s| ("Story outfits", Pick::Suit(s.hashes())));
        own.chain(suits).chain(self.gear.iter().map(|g| (g.group, Pick::Gear(g.hash)))).collect()
    }

    fn is_on(&self, pick: &Pick) -> bool {
        match pick {
            Pick::Own => self.whole.is_none(),
            Pick::Suit(hashes) => self.whole.as_ref() == Some(hashes),
            Pick::Gear(hash) => self.single.contains(hash),
        }
    }

    /// The character has something else on: what of it is ours is seen anew.
    fn wears(&mut self, character: u32, on: BTreeSet<u32>) {
        if self.character == Some(character) && self.on == on {
            return;
        }
        let same = self.character.replace(character) == Some(character);
        if !same {
            (self.at, self.gear, self.census) = (0, Vec::new(), None);
            (self.asked, self.waits, self.refused) = (None, None, None);
        }
        let whole = self.kept_one_in(&on);
        // (An outfit of the title's that was put on from here: the title may have left out a piece of it that another one hides.)
        let last = self.whole.take().filter(|last| same && last.intersection(&on).count() * 2 >= last.len());
        self.whole = whole.or(last);
        self.on = on;
        self.single_is_seen();
    }

    /// The largest kept suit that is on, if there is one.
    fn kept_one_in(&self, on: &BTreeSet<u32>) -> Option<BTreeSet<u32>> {
        self.suits().map(kept::Suit::hashes).filter(|suit| suit.is_subset(on)).max_by_key(BTreeSet::len)
    }

    fn single_is_seen(&mut self) {
        let on = |g: &&Offer| g.pieces.is_subset(&self.on) || g.whole && self.whole.as_ref() == Some(&g.pieces);
        self.single = self.gear.iter().filter(on).map(|g| g.hash).collect();
    }

    /// See [`leave_out`].
    fn leave_out(&mut self, paid: impl Fn(u32) -> bool) {
        let before = self.picks().get(self.at).map(|p| p.1.clone());
        self.paid = self.kept.suits.iter().flat_map(|s| &s.parts).map(|p| p.hash).filter(|hash| paid(*hash)).collect();
        if std::mem::replace(&mut self.unsure, false) && self.whole.is_none() {
            self.whole = self.kept_one_in(&self.on);
        }
        // (The chosen line stays on what it was on.)
        self.at = self.picks().iter().position(|p| Some(&p.1) == before.as_ref()).unwrap_or(0);
    }

    /// Of all there is what may be offered. `unlocked`: whether the title has it unlocked (none: it does not say).
    fn offer(&mut self, known: &[Known], unlocked: impl Fn(u32) -> Option<bool>) {
        let (mut numbers, mut census, mut had, mut gear) = (BTreeMap::<&str, usize>::new(), Census::default(), BTreeSet::new(), Vec::new());
        for one in known {
            let Some((order, (_, name, group))) = GEAR.iter().enumerate().find(|(_, (word, ..))| one.kind.split('-').next() == Some(*word)) else { continue };
            // (Counted before anything is left out, so that a piece keeps its number.)
            let number = numbers.entry(&one.kind).or_default();
            *number += 1;
            match one.out {
                Some(Out::OtherBody) => census.other_body += 1,
                Some(Out::Paid) => census.paid += 1,
                None => {}
            }
            if one.out.is_some() || !had.insert(one.hash) {
                continue;
            }
            let lock = unlocked(one.hash);
            census.offered += 1;
            census.locked += usize::from(lock == Some(false));
            census.unsaid += usize::from(lock.is_none());
            let given = self.kept.gear_names.get(&one.hash).cloned().or_else(|| self.names.get(&one.hash).map(|name| (*name).to_owned()));
            let group = if one.kind == NAMED { NAMED_GROUPS[((*number - 1) / TO_A_GROUP).min(LAST_GROUP)].as_str() } else { *group };
            let name = given.unwrap_or_else(|| format!("{name} {number}"));
            let about = if lock == Some(false) { LOCKED } else { "" };
            gear.push((order, Offer { group, name, hash: one.hash, about, part: one.part, pieces: one.pieces.clone(), whole: one.whole }));
        }
        gear.sort_by_key(|(order, _)| *order);
        let gear: Vec<Offer> = gear.into_iter().map(|(_, g)| g).collect();
        if self.census.replace(census) != Some(census) {
            let Census { offered, locked, unsaid, other_body, paid } = census;
            tracing::info!("outfits: {offered} offered, of them {locked} locked and {unsaid} of which the title says nothing; left out: {other_body} that do not fit, {paid} that are paid for");
        }
        if self.gear != gear {
            self.keep_place(|w| w.gear = gear);
            self.single_is_seen();
        }
    }

    /// Changes the lists; the same entry stays chosen if it is still there.
    fn keep_place(&mut self, change: impl FnOnce(&mut Self)) {
        let chosen = self.picks().into_iter().nth(self.at).map(|(_, pick)| pick);
        change(self);
        let picks = self.picks();
        self.at = picks.iter().position(|(_, pick)| Some(pick) == chosen.as_ref()).unwrap_or(self.at.min(picks.len() - 1));
    }

    fn enter(&mut self, worn: &Worn, day: &str) -> bool {
        let mut entered = false;
        for (character, parts) in &worn.suits {
            let kinds = std::mem::take(&mut self.kinds);
            self.keep_place(|w| {
                if let Some(suit) = w.kept.enter(*character, day, worn.waiting, parts, |hash| kinds.get(&hash).copied()) {
                    tracing::info!("outfits: entered: {} ({} pieces), stories waiting {:?}", suit.name, parts.len(), worn.waiting);
                    entered = true;
                }
            });
            self.kinds = kinds;
        }
        entered
    }

    /// Does what the player wants of the list; what is to be put on is for the caller.
    fn go(&mut self, what: Go, pad: bool) -> Option<Order> {
        self.pad = pad;
        let picks = self.picks();
        let last = picks.len() - 1;
        let begins = |i: &usize| *i == 0 || picks[*i].0 != picks[*i - 1].0;
        self.at = match what {
            Go::Up => self.at.saturating_sub(1),
            Go::Down => self.at + 1,
            Go::PageBefore => self.at.saturating_sub(PAGE),
            Go::PageAfter => self.at + PAGE,
            Go::TabBefore => (0..self.at.min(last)).rev().find(begins).unwrap_or(0),
            Go::TabAfter => (self.at + 1..=last).find(begins).unwrap_or(self.at),
            Go::Pin | Go::Back => self.at,
        }
        .min(last);
        // (What only waits for the menu can still be changed.)
        if what != Go::Pin || self.asked.is_some() && self.waits.is_none() {
            return None;
        }
        let pick = picks[self.at].1.clone();
        let order = match &pick {
            Pick::Own => Order::Own,
            Pick::Suit(hashes) => {
                let suit = self.suits().find(|s| s.hashes() == *hashes)?;
                Order::Wear { name: suit.name.clone(), parts: suit.parts.clone(), whole: true }
            }
            Pick::Gear(hash) => {
                let offer = self.gear.iter().find(|g| g.hash == *hash)?;
                // (So that what has only a number can be given a name later.)
                tracing::info!("outfits: asked for: {} = {hash:08x}, {:08x} variant {:08x}, {} pieces", offer.name, offer.part.hash, offer.part.numbers[1], offer.pieces.len());
                Order::Wear { name: offer.name.clone(), parts: vec![offer.part], whole: offer.whole }
            }
        };
        (self.asked, self.refused) = (Some(pick), None);
        Some(order)
    }

    /// What became of what was asked for.
    fn heard(&mut self, answer: Answer) {
        let done = match answer {
            Answer::Waiting => return,
            Answer::Refused(why) => {
                self.refused = Some(why);
                tracing::info!("outfits: refused: {why}");
                self.asked = None;
                return;
            }
            Answer::Worn | Answer::Own => self.asked.take(),
        };
        match done {
            Some(Pick::Own) => (self.whole, self.single) = (None, BTreeSet::new()),
            Some(Pick::Suit(hashes)) => (self.whole, self.single) = (Some(hashes), BTreeSet::new()),
            Some(Pick::Gear(hash)) if self.gear.iter().any(|g| g.hash == hash && g.whole) => {
                self.whole = self.gear.iter().find(|g| g.hash == hash).map(|g| g.pieces.clone());
                self.single = BTreeSet::from([hash]);
            }
            Some(Pick::Gear(hash)) => {
                // (One of a kind: the one before is off.)
                let group = |of: u32| self.gear.iter().find(|g| g.hash == of).map(|g| g.group);
                let mine = group(hash);
                self.single = self.single.iter().copied().filter(|other| group(*other) != mine).chain([hash]).collect();
            }
            None => {}
        }
    }

    fn view(&self) -> ListView {
        let picks = self.picks();
        let entry = |i: usize, name: &str, about: &str| Entry { name: name.to_owned(), about: about.to_owned(), on: self.is_on(&picks[i].1), chosen: i == self.at };
        let (mut lines, mut chosen, mut i) = (Vec::new(), 0, 1);
        lines.push(Line::Heading("Story outfits".to_owned()));
        for suit in self.suits() {
            chosen = if i == self.at { lines.len() } else { chosen };
            lines.push(Line::Entry(entry(i, &suit.name, &suit.day)));
            i += 1;
        }
        if i == 1 {
            // (It takes two lines, and one stays free.)
            let words = if self.unsure { "The game has not said yet which of them may be worn." } else { NO_SUITS };
            lines.extend([Line::Words(words.to_owned()), Line::Words(String::new())]);
        }
        let mut group = "";
        for gear in &self.gear {
            if std::mem::replace(&mut group, gear.group) != gear.group {
                lines.push(Line::Heading(gear.group.to_owned()));
            }
            chosen = if i == self.at { lines.len() } else { chosen };
            lines.push(Line::Entry(entry(i, &gear.name, gear.about)));
            i += 1;
        }
        if self.gear.is_empty() {
            lines.push(Line::Heading("Gear".to_owned()));
            let words = match self.census {
                None => "The game has not said yet which clothes there are.",
                Some(_) => "None of the known pieces fits this character.",
            };
            lines.push(Line::Words(words.to_owned()));
        }
        let (note, refused) = match (self.refused, &self.asked, &self.file) {
            (Some(why), ..) => (format!("Not put on: {why}"), true),
            (None, Some(_), _) if self.waits.is_some() => ("It goes on as soon as you leave the game's outfits menu.".to_owned(), false),
            (None, Some(Pick::Own), _) => ("Your own clothes are coming back ...".to_owned(), false),
            (None, Some(_), _) => ("Putting it on ...".to_owned(), false),
            (None, None, None) => ("my-outfits.json cannot be read: new outfits are not kept in this run.".to_owned(), true),
            _ => (String::new(), false),
        };
        ListView {
            title: TITLE.to_owned(),
            own: entry(0, OWN, ""),
            lines,
            line: chosen,
            counter: if self.at == 0 { String::new() } else { format!("{} / {}", self.at, picks.len() - 1) },
            note,
            refused,
            prompts: match tequila_input::last_pad_used() {
                _ if !self.pad => Prompts::Keys,
                Some(true) => Prompts::PlayStation,
                _ => Prompts::Xbox,
            },
        }
    }
}

static OPEN: AtomicBool = AtomicBool::new(false);
/// Somebody looks at the title for the list.
static BEGAN: AtomicBool = AtomicBool::new(false);
static WARDROBE: LazyLock<Mutex<Wardrobe>> = LazyLock::new(Mutex::default);
static MENU: LazyLock<Mutex<Option<Menu>>> = LazyLock::new(|| {
    let set = std::env::var("LARP_X_OUTFITS_MENU").unwrap_or_default();
    let menu = Menu::of(&set);
    if menu.is_none() && !matches!(set.trim(), "" | "0" | "off") {
        tracing::warn!("outfits: LARP_X_OUTFITS_MENU: `{set}` is no hash of a menu (<hash> or <hash>=<state>)");
    }
    Mutex::new(menu)
});

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The player wants the list.
pub(crate) fn wanted() -> bool {
    std::env::var("LARP_X_OUTFITS_LIST").is_ok_and(|v| v.trim() == "1")
}

/// Reads what was kept. `known`: the known pieces, kind and hash.
pub(crate) fn begin(home: &Path, known: &[(String, u32)]) {
    let file = home.join("my-outfits.json");
    let mut w = lock(&WARDROBE);
    match Kept::read(&file) {
        Ok(kept) => {
            tracing::info!("outfits: {} story outfits are kept in {}", kept.suits.len(), file.display());
            (w.kept, w.file) = (kept, Some(file));
        }
        Err(why) => tracing::warn!("outfits: nothing is kept in this run: {why}"),
    }
    let kind = |(kind, hash): &(String, u32)| match kind.split('-').next()? {
        "fullsuit" => Some((*hash, "Full suit")),
        "uniform" => Some((*hash, "Uniform")),
        _ => None,
    };
    w.unsure = true;
    w.kinds = known.iter().filter_map(kind).collect();
    w.names = names();
    BEGAN.store(true, Relaxed);
}

/// Hears what became of what was asked for. True: it was refused.
fn hear() -> bool {
    let asked = {
        let w = lock(&WARDROBE);
        w.asked.is_some() && w.waits.is_none()
    };
    if !asked {
        return false;
    }
    let answer = dress::answer();
    let mut w = lock(&WARDROBE);
    w.heard(answer);
    w.refused.is_some()
}

/// One look at the title, about once a second.
pub(crate) fn seen(mission: Option<bool>, waiting: Option<u32>, look: Option<(u32, Vec<Part>)>) {
    // (With the list closed nobody else would hear of a refusal.)
    if !is_open() && hear() {
        let why = lock(&WARDROBE).refused.take().unwrap_or_default();
        crate::panels::brief(&format!("Not put on: {why}"));
    }
    let mut w = lock(&WARDROBE);
    let ended = w.tracker.see(mission, waiting, look.as_ref().map(|(who, parts)| (*who, &**parts)));
    if let Some((who, parts)) = &look {
        w.wears(*who, hashes(parts));
    }
    if ended.is_empty() {
        return;
    }
    let day = date(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()));
    let mut entered = false;
    for worn in &ended {
        entered |= w.enter(worn, &day);
    }
    if let Some(file) = w.file.clone().filter(|_| entered) {
        let kept = w.kept.clone();
        drop(w);
        if let Err(e) = kept.write(&file) {
            tracing::warn!("outfits: {} is not written: {e}", file.display());
        }
    }
}

/// Suits with a piece that is paid for are not in the list.
pub(crate) fn leave_out(paid: impl Fn(u32) -> bool) {
    lock(&WARDROBE).leave_out(paid);
}

/// All there is for the character that is played, and which of it the title has unlocked.
pub(crate) fn offer(known: &[Known], unlocked: impl Fn(u32) -> Option<bool>) {
    // (Asked before the list is locked: whoever paints it waits for that.)
    let locks: BTreeMap<u32, Option<bool>> = known.iter().filter(|one| one.out.is_none()).map(|one| (one.hash, unlocked(one.hash))).collect();
    lock(&WARDROBE).offer(known, |hash| locks.get(&hash).copied().flatten());
}

/// The hash of the title's outfits menu, if the player has said it.
pub(crate) fn menu() -> Option<u32> {
    lock(&MENU).as_ref().map(|m| m.hash)
}

/// The state of that menu now; none: the title does not have it.
pub(crate) fn menu_is(state: Option<u8>, in_world: bool) {
    let turned = lock(&MENU).as_mut().and_then(|m| m.see(state, in_world));
    match turned {
        Some(true) if !is_open() && !crate::panels::open() => open(true),
        Some(false) if is_open() && lock(&WARDROBE).by_menu => close(),
        _ => {}
    }
    if turned == Some(false) {
        let order = lock(&WARDROBE).waits.take();
        order.into_iter().for_each(give);
    }
}

pub(crate) fn is_open() -> bool {
    OPEN.load(Relaxed)
}

/// Whether there is a list to open.
pub(crate) fn there_is_one() -> bool {
    BEGAN.load(Relaxed)
}

fn open(by_menu: bool) {
    if !there_is_one() || !crate::panels::there_are_any() {
        return;
    }
    {
        let mut w = lock(&WARDROBE);
        (w.by_menu, w.refused, w.pad) = (by_menu, None, tequila_input::last_pad_used().is_some());
    }
    OPEN.store(true, Relaxed);
    tracing::info!("outfits: the list is open{}", if by_menu { ", with the title's menu" } else { "" });
    crate::panels::page_changed();
}

fn close() {
    OPEN.store(false, Relaxed);
    tracing::info!("outfits: the list is closed");
    crate::panels::page_changed();
}

/// Opens the list, or closes it again: the player's key for it.
pub(crate) fn turn() {
    if is_open() {
        return close();
    }
    match dress::not_now() {
        Some(why) => crate::panels::brief(&format!("Story Outfits & Gear: not now ({why})")),
        None => open(false),
    }
}

/// Does what the player wants, with a pad or a key.
pub(crate) fn go(what: Go, pad: bool) {
    if what == Go::Back {
        return close();
    }
    let in_menu = lock(&MENU).as_ref().is_some_and(|m| m.was);
    let order = {
        let mut w = lock(&WARDROBE);
        match w.go(what, pad) {
            Some(order) if in_menu => {
                w.waits = Some(order);
                None
            }
            order => order,
        }
    };
    order.into_iter().for_each(give);
}

/// (Never with a lock: how long that takes is not ours to say.)
fn give(order: Order) {
    match order {
        Order::Own => dress::own_clothes(),
        Order::Wear { name, parts, whole } => {
            let pieces: Vec<Piece> = parts.iter().map(|p| Piece { hash: p.hash, numbers: p.numbers }).collect();
            dress::wear(&name, &pieces, whole);
        }
    }
}

/// The list as it is to be painted; none while it is not open.
pub(crate) fn shown() -> Option<ListView> {
    if !is_open() {
        return None;
    }
    hear();
    let view = lock(&WARDROBE).view();
    Some(view)
}

/// One of a kind, as [`crate::outfits`] would hand it over.
#[cfg(test)]
fn one(kind: &str, hash: u32) -> Known {
    Known { kind: kind.to_owned(), hash, part: Part { hash, numbers: [0; 3] }, pieces: BTreeSet::from([hash]), whole: false, out: None }
}

/// Lists to look at (for a test that paints them): some suits and gear, a refusal, an empty one.
#[cfg(test)]
pub(crate) fn some_to_look_at() -> [ListView; 3] {
    let mut known: Vec<Known> = crate::outfits::candidates(KNOWN).iter().map(|(kind, hash)| one(kind, *hash)).collect();
    known.extend((1..=120).map(|i| one(NAMED, i)));
    let mut w = Wardrobe { file: Some(PathBuf::new()), pad: true, names: names(), ..Default::default() };
    w.wears(1, BTreeSet::from([1]));
    let mut empty = w.view();
    empty.prompts = Prompts::Keys;
    w.kinds = BTreeMap::from([(10, "Full suit"), (12, "Uniform")]);
    let part = |hash| Part { hash, numbers: [0; 3] };
    for hash in 10..15 {
        w.enter(&Worn { suits: vec![(1, vec![part(hash), part(1)])], waiting: [None; 2] }, "2026-12-28");
    }
    w.offer(&known, |hash| Some(hash % 2 == 0));
    w.go(Go::Down, true);
    let _ = w.go(Go::Pin, true);
    w.heard(Answer::Worn);
    let mut full = w.view();
    full.prompts = Prompts::Xbox;
    (0..6).for_each(|_| _ = w.go(Go::Down, true));
    let _ = w.go(Go::Pin, true);
    w.heard(Answer::Refused("a mission is on"));
    let mut refused = w.view();
    refused.prompts = Prompts::PlayStation;
    [full, refused, empty]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(hashes: &[u32]) -> Vec<Part> {
        hashes.iter().map(|&hash| Part { hash, numbers: [0; 3] }).collect()
    }

    fn seen(t: &mut Tracker, mission: bool, waiting: u32, who: u32, on: &[u32]) -> Vec<Worn> {
        t.see(Some(mission), Some(waiting), Some((who, &parts(on))))
    }

    #[test]
    fn a_suit_is_entered_once_its_mission_has_ended() {
        let mut t = Tracker::default();
        assert!(seen(&mut t, false, 5, 1, &[1, 2]).is_empty());
        for on in [&[1, 2][..], &[1], &[7, 8, 9], &[7, 8], &[7, 8, 9]] {
            assert!(seen(&mut t, true, 5, 1, on).is_empty(), "nothing before its end");
        }
        // (The suit is still on as it ends; the own clothes come later.)
        assert_eq!(seen(&mut t, false, 4, 1, &[7, 8, 9]), [Worn { suits: vec![(1, parts(&[7, 8, 9]))], waiting: [Some(5), Some(4)] }]);
        assert!(seen(&mut t, false, 4, 1, &[1, 2]).is_empty());
        assert!(seen(&mut t, true, 4, 1, &[1, 2]).is_empty() && seen(&mut t, false, 4, 1, &[1, 2]).is_empty(), "own clothes in a mission are no suit");
    }

    #[test]
    fn a_character_first_seen_in_a_mission_is_decided_afterwards() {
        let mut t = Tracker::default();
        seen(&mut t, true, 5, 1, &[1, 2]);
        seen(&mut t, true, 5, 2, &[7]);
        assert!(seen(&mut t, false, 5, 2, &[7]).is_empty());
        assert_eq!(seen(&mut t, false, 5, 2, &[3]), [Worn { suits: vec![(2, parts(&[7]))], waiting: [Some(5); 2] }]);
        assert!(seen(&mut t, false, 5, 1, &[1, 2, 3]).is_empty(), "those were the own ones");
        assert!(t.unsure.is_empty());
        // What cannot be read changes nothing.
        assert!(t.see(None, None, None).is_empty() && t.see(Some(true), None, None).is_empty() && t.see(None, None, None).is_empty() && t.mission);
    }

    fn some() -> Wardrobe {
        let mut w = Wardrobe { file: Some(PathBuf::new()), ..Default::default() };
        w.wears(1, BTreeSet::from([1, 2]));
        w.enter(&Worn { suits: vec![(1, parts(&[7, 8])), (2, parts(&[9])), (1, parts(&[6]))], waiting: [None; 2] }, "2026-12-28");
        w.offer(&there(), says);
        w
    }

    /// Boots, gloves, a suit, and two outfits of the title's: 30 of three pieces, 31 of one.
    fn there() -> Vec<Known> {
        let mut known: Vec<Known> = [("boots-m", 20), ("gloves-m", 21), ("gloves-m", 22), ("gloves-m", 23), ("gloves-m", 24), ("fullsuit-m", 25), ("gloves-f", 26)].map(|(kind, hash)| one(kind, hash)).to_vec();
        known[2].out = Some(Out::Paid);
        known[6].out = Some(Out::OtherBody);
        known.push(Known { part: Part { hash: 40, numbers: [40, 3, 0] }, pieces: BTreeSet::from([41, 42, 43]), whole: true, ..one(NAMED, 30) });
        known.push(Known { part: Part { hash: 44, numbers: [44, 0, 0] }, pieces: BTreeSet::from([44]), ..one(NAMED, 31) });
        known
    }

    fn says(hash: u32) -> Option<bool> {
        match hash {
            21 => Some(false),
            23 | 30 | 31 => None,
            _ => Some(true),
        }
    }

    #[test]
    fn a_kept_suit_with_a_piece_that_is_paid_for_is_not_in_the_list() {
        let mut w = some();
        let suits = |w: &Wardrobe| w.suits().map(|s| s.hashes()).collect::<Vec<_>>();
        let all = suits(&w);
        assert!(!all.is_empty(), "the made-up list has suits");
        let bad = *all[0].iter().next().unwrap();
        w.at = w.picks().len() - 1;
        let chosen = w.picks()[w.at].1.clone();
        w.leave_out(|hash| hash == bad);
        assert_eq!(suits(&w), all.iter().filter(|s| !s.contains(&bad)).cloned().collect::<Vec<_>>());
        assert_eq!(w.picks()[w.at].1, chosen, "the chosen line stays on what it was on");
        assert_eq!(w.kept.suits.iter().filter(|s| s.hashes().contains(&bad)).count(), all.iter().filter(|s| s.contains(&bad)).count(), "nothing is thrown away");
        w.leave_out(|_| false);
        assert_eq!(suits(&w), all);
        // As long as nobody knows what is paid for, none is there.
        w.unsure = true;
        assert!(suits(&w).is_empty());
        w.leave_out(|_| false);
        assert_eq!(suits(&w), all);
    }

    #[test]
    fn a_lock_is_told_and_keeps_nothing_out_and_what_is_paid_for_is_not_there() {
        let mut w = some();
        let names = |w: &Wardrobe| w.gear.iter().map(|g| (g.name.clone(), g.hash, g.about)).collect::<Vec<_>>();
        let want = [("Full suit 1", 25, ""), ("Gloves 1", 21, LOCKED), ("Gloves 3", 23, ""), ("Gloves 4", 24, ""), ("Tactical boots 1", 20, ""), ("Game outfit 1", 30, ""), ("Game outfit 2", 31, "")];
        assert_eq!(names(&w), want.map(|(name, hash, about)| (name.to_owned(), hash, about)));
        assert_eq!(w.census, Some(Census { offered: 7, locked: 1, unsaid: 3, other_body: 1, paid: 1 }));
        assert!(w.view().lines.iter().any(|l| matches!(l, Line::Entry(e) if e.name == "Gloves 1" && e.about == LOCKED)));
        // A name: the player's own before one that is known.
        w.names = BTreeMap::from([(21, "Black Gloves"), (23, "Red Gloves")]);
        w.kept.gear_names.insert(23, "Mine".into());
        w.offer(&there(), says);
        assert_eq!(names(&w)[1..3], [("Black Gloves".to_owned(), 21, LOCKED), ("Mine".to_owned(), 23, "")]);
    }

    #[test]
    fn many_outfits_come_in_groups() {
        let mut w = Wardrobe { file: Some(PathBuf::new()), ..Default::default() };
        w.wears(1, BTreeSet::from([1]));
        let known: Vec<Known> = (1..=700).map(|i| one(NAMED, i)).collect();
        w.offer(&known, |_| None);
        let mut at = |what| {
            assert_eq!(w.go(what, true), None);
            w.at
        };
        assert_eq!([at(Go::TabAfter), at(Go::TabAfter), at(Go::TabAfter), at(Go::TabBefore)], [1, 51, 101, 51]);
        for _ in 0..20 {
            at(Go::TabAfter);
        }
        assert_eq!((w.at, w.gear[w.at - 1].group, w.gear[0].group), (651, "Game outfits 651 to 700", "Game outfits 1 to 50"));
        let many: Vec<Known> = (1..=6000).map(|i| one(NAMED, i)).collect();
        w.offer(&many, |_| None);
        assert_eq!(w.gear[5999].group, "Game outfits from 5001 on");
    }

    #[test]
    fn the_names_that_are_known_can_be_read() {
        let (names, known) = (names(), crate::outfits::candidates(KNOWN));
        assert!(names.values().all(|name| !name.is_empty() && name.len() < 60));
        assert!(names.keys().all(|hash| known.iter().any(|(_, k)| k == hash)), "none for a piece that is not in the list");
        let kinds: BTreeSet<&str> = known.iter().map(|(kind, _)| kind.split('-').next().unwrap()).collect();
        assert!(kinds.iter().all(|kind| GEAR.iter().any(|(word, ..)| word == kind)), "{kinds:?}");
    }

    #[test]
    fn it_is_gone_through_from_the_own_clothes_to_the_last_piece() {
        // 0 the own ones, 1 and 2 suits, 3 the full suit, 4 to 6 gloves, 7 boots, 8 and 9 outfits.
        let mut w = some();
        let mut at = |what| {
            assert_eq!(w.go(what, true), None);
            w.at
        };
        assert_eq!([at(Go::Up), at(Go::Down), at(Go::TabAfter), at(Go::TabAfter), at(Go::TabAfter)], [0, 1, 3, 4, 7]);
        assert_eq!([at(Go::TabAfter), at(Go::TabAfter), at(Go::Down), at(Go::Down)], [8, 8, 9, 9]);
        assert_eq!([at(Go::TabBefore), at(Go::TabBefore), at(Go::TabBefore), at(Go::PageAfter), at(Go::PageBefore)], [8, 7, 4, 9, 1]);
        // Another character has other suits, and begins at the top.
        w.at = 2;
        w.wears(2, BTreeSet::from([4]));
        assert_eq!((w.at, w.picks().len()), (0, 2));
    }

    #[test]
    fn the_present_choice_is_marked_and_a_refusal_changes_nothing() {
        let mut w = some();
        let marked = |w: &Wardrobe| w.picks().iter().enumerate().filter(|(_, (_, pick))| w.is_on(pick)).map(|(i, _)| i).collect::<Vec<_>>();
        assert_eq!(marked(&w), [0]);
        w.at = 1;
        let suit = Order::Wear { name: "Story outfit 1".into(), parts: parts(&[7, 8]), whole: true };
        assert_eq!(w.go(Go::Pin, false), Some(suit.clone()));
        assert_eq!(w.go(Go::Pin, false), None, "one at a time");
        w.heard(Answer::Waiting);
        assert!(w.view().note.starts_with("Putting"));
        w.heard(Answer::Refused("a mission is on"));
        assert_eq!((marked(&w), w.view().note.as_str(), w.view().refused), (vec![0], "Not put on: a mission is on", true));
        assert_eq!(w.go(Go::Pin, false), Some(suit));
        w.heard(Answer::Worn);
        assert_eq!((marked(&w), w.view().note.as_str()), (vec![1], ""));
        // Gloves over the suit: one of a kind.
        for (at, on) in [(5, [1, 5]), (6, [1, 6])] {
            w.at = at;
            assert!(w.go(Go::Pin, false).is_some_and(|order| matches!(order, Order::Wear { whole: false, .. })));
            w.heard(Answer::Worn);
            assert_eq!(marked(&w), on);
        }
        // What is really on counts, once it is seen.
        w.wears(1, BTreeSet::from([1, 2, 23]));
        assert_eq!(marked(&w), [0, 5]);
        w.at = 0;
        assert_eq!(w.go(Go::Pin, false), Some(Order::Own));
        w.heard(Answer::Own);
        assert_eq!(marked(&w), [0]);
    }

    #[test]
    fn an_outfit_of_the_titles_goes_on_whole_or_over_the_clothes() {
        let mut w = some();
        let marked = |w: &Wardrobe| w.picks().iter().enumerate().filter(|(_, (_, pick))| w.is_on(pick)).map(|(i, _)| i).collect::<Vec<_>>();
        w.at = 8;
        let order = w.go(Go::Pin, false);
        assert_eq!(order, Some(Order::Wear { name: "Game outfit 1".into(), parts: vec![Part { hash: 40, numbers: [40, 3, 0] }], whole: true }));
        w.heard(Answer::Worn);
        assert_eq!(marked(&w), [8]);
        // The title left a piece of it out; it is still this one. Half of it and less is not.
        w.wears(1, BTreeSet::from([41, 42]));
        assert_eq!(marked(&w), [8]);
        w.wears(1, BTreeSet::from([41, 2]));
        assert_eq!(marked(&w), [0]);
        // Clothes that are like one of the title's outfits by themselves are still the own ones.
        w.wears(1, BTreeSet::from([41, 42, 43, 2]));
        assert_eq!(marked(&w), [0, 8]);
        w.at = 9;
        assert!(matches!(w.go(Go::Pin, false), Some(Order::Wear { whole: false, .. })));
    }

    #[test]
    fn what_is_chosen_in_the_titles_menu_waits_and_can_be_changed() {
        let mut w = some();
        w.at = 1;
        w.waits = w.go(Go::Pin, false);
        assert!(w.waits.is_some() && w.view().note.contains("leave the game's outfits menu"));
        w.at = 0;
        w.waits = w.go(Go::Pin, false);
        assert_eq!((w.waits.clone(), w.asked.clone()), (Some(Order::Own), Some(Pick::Own)));
        // Another character has asked for nothing.
        w.wears(2, BTreeSet::from([4]));
        assert_eq!((w.waits, w.asked), (None, None));
    }

    #[test]
    fn an_empty_list_says_so() {
        let mut w = Wardrobe::default();
        assert_eq!(w.go(Go::Down, false), None);
        let view = w.view();
        assert!(view.own.on && view.own.chosen && view.lines.contains(&Line::Words(NO_SUITS.into())));
        assert!(view.refused, "and that nothing is kept");
        w.file = Some(PathBuf::new());
        w.offer(&[Known { out: Some(Out::OtherBody), ..one("gloves-m", 5) }], |_| None);
        assert!(w.gear.is_empty() && !w.view().refused);
        assert!(w.view().lines.iter().any(|l| matches!(l, Line::Words(words) if words.contains("None of the known pieces"))));
    }

    #[test]
    fn the_list_opens_with_the_titles_menu() {
        assert_eq!([Menu::of(""), Menu::of("0"), Menu::of("xyz"), Menu::of("12ab=x")], [None, None, None, None]);
        let mut any = Menu::of(" 0x12AB ").unwrap();
        assert_eq!((any.hash, any.open), (0x12ab, None));
        assert_eq!(any.see(Some(3), false), None, "still loading");
        let turns = [Some(1), Some(1), Some(2), Some(2), Some(1), None].map(|state| any.see(state, true));
        assert_eq!(turns, [None, None, Some(true), None, Some(false), None]);
        let mut one = Menu::of("12ab=4").unwrap();
        assert_eq!([Some(4), Some(2), None].map(|state| one.see(state, true)), [Some(true), Some(false), None]);
    }
}
