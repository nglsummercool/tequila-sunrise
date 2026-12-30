//! `my-outfits.json`, beside `achievements.json`: the suits worn in missions, by character, and names of the player's own.
//!
//! The file is the player's to edit while the game is closed: `name` of an entry, and `gear_names` (hash: name) for single pieces. It is written anew
//! and put in the place of the old one, of which one copy stays (`my-outfits.json.old`). One that is broken is put aside and the list begins anew; one
//! that cannot be read is never written over.
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;

use crate::achievements::json::{self, Value};

/// So many suits at most, of all characters together.
pub(super) const MOST: usize = 60;
/// No file of ours is larger.
const LARGEST: u64 = 1 << 20;
/// Letters of a name.
const LETTERS: usize = 40;
/// Pieces of one suit (the title's own bound for a person).
const PIECES: usize = 256;
/// The words of the names we give; a number follows.
const WORDS: [&str; 3] = ["Full suit", "Uniform", "Story outfit"];

/// A piece as the title keeps it: its hash, and three numbers beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Part {
    pub(crate) hash: u32,
    pub(crate) numbers: [u32; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Suit {
    pub(super) name: String,
    pub(super) character: u32,
    pub(super) day: String,
    /// How many mission stories waited when its mission began and when it ended: a hint whether that was passed or given up, no more.
    pub(super) waiting: [Option<u32>; 2],
    pub(super) parts: Vec<Part>,
}

impl Suit {
    pub(super) fn hashes(&self) -> BTreeSet<u32> {
        hashes(&self.parts)
    }
}

pub(super) fn hashes(parts: &[Part]) -> BTreeSet<u32> {
    parts.iter().map(|p| p.hash).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Kept {
    /// The oldest first.
    pub(super) suits: Vec<Suit>,
    pub(super) gear_names: BTreeMap<u32, String>,
}

/// A name as it can be shown; none if nothing is left of it.
fn clean(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(LETTERS).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The number in a name that we gave.
fn given(name: &str, word: &str) -> Option<u32> {
    name.strip_prefix(word)?.strip_prefix(' ')?.parse().ok()
}

fn hex(text: &str) -> Option<u32> {
    u32::from_str_radix(text, 16).ok()
}

fn string(value: Option<&Value>) -> Option<&str> {
    match value {
        Some(Value::Str(text)) => Some(text),
        _ => None,
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Kept {
    /// Enters a suit; none if it is there already or there is no room. `kind`: what the list of known pieces says of one.
    pub(super) fn enter(&mut self, character: u32, day: &str, waiting: [Option<u32>; 2], parts: &[Part], kind: impl Fn(u32) -> Option<&'static str>) -> Option<&Suit> {
        let new = hashes(parts);
        if new.is_empty() || parts.len() > PIECES || self.suits.iter().any(|s| s.character == character && s.hashes() == new) {
            return None;
        }
        if self.suits.len() >= MOST {
            // (The oldest that the player gave no name goes; if all have one, all stay.)
            let oldest = self.suits.iter().position(|s| WORDS.iter().any(|word| given(&s.name, word).is_some()))?;
            self.suits.remove(oldest);
        }
        let word = WORDS[..2].iter().find(|word| parts.iter().any(|p| kind(p.hash) == Some(**word))).unwrap_or(&WORDS[2]);
        let number = self.suits.iter().filter(|s| s.character == character).filter_map(|s| given(&s.name, word)).max().unwrap_or(0).saturating_add(1);
        self.suits.push(Suit { name: format!("{word} {number}"), character, day: day.to_owned(), waiting, parts: parts.to_vec() });
        self.suits.last()
    }

    fn text(&self) -> String {
        let suit = |s: &Suit| {
            let pieces: Vec<String> = s.parts.iter().map(|Part { hash, numbers: [a, b, c] }| format!("\"{hash:08x} {a:x} {b:x} {c:x}\"")).collect();
            let [before, after] = s.waiting.map(|n| n.map_or("null".to_owned(), |n| n.to_string()));
            format!(
                "    {{ \"name\": {}, \"character\": \"{:08x}\", \"day\": {}, \"stories_waiting\": [{before}, {after}],\n      \"pieces\": [{}] }}",
                quoted(&s.name), s.character, quoted(&s.day), pieces.join(", ")
            )
        };
        let suits: Vec<String> = self.suits.iter().map(suit).collect();
        let suits = if suits.is_empty() { "[]".to_owned() } else { format!("[\n{}\n  ]", suits.join(",\n")) };
        let names: Vec<String> = self.gear_names.iter().map(|(hash, name)| format!("    \"{hash:08x}\": {}", quoted(name))).collect();
        let names = if names.is_empty() { "{}".to_owned() } else { format!("{{\n{}\n  }}", names.join(",\n")) };
        let about = "While the game is closed you may change every name here, and give gear names of your own: gear_names, the number of the piece: the name.";
        format!("{{\n  \"schema\": 1,\n  \"about\": {},\n  \"outfits\": {suits},\n  \"gear_names\": {names}\n}}\n", quoted(about))
    }

    /// What the file says, and how many of its entries make no sense and are left out.
    fn of(text: &str) -> Option<(Kept, usize)> {
        let root = json::parse(text.trim_start_matches('\u{feff}')).ok()?;
        let root = root.as_object()?;
        if root.get("schema")?.as_i64() != Some(1) {
            return None;
        }
        let Value::Array(all) = root.get("outfits")? else { return None };
        let mut kept = Kept::default();
        for (i, value) in all.iter().enumerate() {
            let suit = suit(value, i + 1).filter(|new| !kept.suits.iter().any(|s| s.character == new.character && s.hashes() == new.hashes()));
            kept.suits.extend(suit.filter(|_| kept.suits.len() < MOST));
        }
        if let Some(names) = root.get("gear_names").and_then(Value::as_object) {
            kept.gear_names = names.iter().filter_map(|(hash, name)| Some((hex(hash)?, clean(string(Some(name))?)?))).take(1000).collect();
        }
        let left_out = all.len() - kept.suits.len();
        Some((kept, left_out))
    }

    pub(super) fn read(file: &Path) -> Result<Kept, String> {
        let bytes = match std::fs::metadata(file).and_then(|m| if m.len() > LARGEST { Ok(Vec::new()) } else { std::fs::read(file) }) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Kept::default()),
            // (It would be written over.)
            Err(e) => return Err(format!("{}: {e}", file.display())),
        };
        if let Some((kept, left_out)) = std::str::from_utf8(&bytes).ok().and_then(Kept::of) {
            if left_out > 0 {
                tracing::warn!("outfits: {left_out} entries of {} make no sense, are there twice or are too many, and are left out", file.display());
            }
            return Ok(kept);
        }
        let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let aside = file.with_extension(format!("json.broken-{seconds}"));
        std::fs::rename(file, &aside).map_err(|e| format!("{} is broken and cannot be put aside: {e}", file.display()))?;
        tracing::warn!("outfits: {} is broken; it is {} now, and the list begins anew", file.display(), aside.display());
        Ok(Kept::default())
    }

    pub(super) fn write(&self, file: &Path) -> std::io::Result<()> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = file.with_extension(format!("json.{}.new", std::process::id()));
        let written = std::fs::File::create(&new).and_then(|mut to| {
            to.write_all(self.text().as_bytes())?;
            to.sync_all()
        });
        // (A copy, so that there is a whole file under the name at every moment.)
        let kept = written.and_then(|()| match std::fs::copy(file, file.with_extension("json.old")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        });
        let done = kept.and_then(|()| std::fs::rename(&new, file));
        if done.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        done
    }
}

fn suit(value: &Value, number: usize) -> Option<Suit> {
    let of = value.as_object()?;
    let Value::Array(pieces) = of.get("pieces")? else { return None };
    let part = |value: &Value| {
        let mut words = string(Some(value))?.split_whitespace().map(hex);
        let part = Part { hash: words.next()??, numbers: [words.next()??, words.next()??, words.next()??] };
        (part.hash != 0 && words.next().is_none()).then_some(part)
    };
    // (With one piece unread it is not the suit any more: a hole in it could be seen.)
    let parts = pieces.iter().map(part).collect::<Option<Vec<_>>>().filter(|p| (1..=PIECES).contains(&p.len()))?;
    let waiting = |i: usize| match of.get("stories_waiting") {
        Some(Value::Array(both)) => both.get(i).and_then(Value::as_i64).and_then(|n| u32::try_from(n).ok()),
        _ => None,
    };
    Some(Suit {
        name: string(of.get("name")).and_then(clean).unwrap_or_else(|| format!("{} {number}", WORDS[2])),
        character: hex(string(of.get("character"))?)?,
        day: string(of.get("day")).and_then(clean).unwrap_or_default(),
        waiting: [waiting(0), waiting(1)],
        parts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(hashes: &[u32]) -> Vec<Part> {
        hashes.iter().map(|&hash| Part { hash, numbers: [1, 0, 0xffff_ffff] }).collect()
    }

    fn plain(_: u32) -> Option<&'static str> {
        None
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("tequila-outfits-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn names_have_the_kind_and_a_number_of_their_own_for_each_character() {
        let mut kept = Kept::default();
        let kind = |hash| (hash == 5).then_some("Full suit");
        let mut enter = |who, hashes: &[u32]| kept.enter(who, "2026-12-28", [Some(4), Some(3)], &parts(hashes), kind).map(|s| s.name.clone());
        assert_eq!(enter(1, &[5, 6]).as_deref(), Some("Full suit 1"));
        assert_eq!(enter(1, &[6, 5]), None, "it is there");
        assert_eq!(enter(1, &[5, 7]).as_deref(), Some("Full suit 2"));
        assert_eq!(enter(2, &[5, 6]).as_deref(), Some("Full suit 1"));
        assert_eq!(enter(1, &[8]).as_deref(), Some("Story outfit 1"));
        assert_eq!(enter(1, &[]), None);
    }

    #[test]
    fn the_oldest_without_a_name_of_the_owners_makes_room() {
        let mut kept = Kept::default();
        for n in 1..=MOST as u32 {
            assert!(kept.enter(1, "", [None; 2], &parts(&[n]), plain).is_some());
        }
        kept.suits[0].name = "The good one".into();
        assert!(kept.enter(1, "", [None; 2], &parts(&[1000]), plain).is_some());
        assert_eq!((kept.suits.len(), kept.suits[0].name.as_str(), kept.suits[1].parts[0].hash), (MOST, "The good one", 3));
        kept.suits.iter_mut().for_each(|s| s.name = "Mine".into());
        assert!(kept.enter(1, "", [None; 2], &parts(&[1001]), plain).is_none() && kept.suits.len() == MOST);
    }

    #[test]
    fn it_is_written_and_read_again_and_one_old_one_stays() {
        let folder = folder("kept");
        let file = folder.join("my-outfits.json");
        let mut kept = Kept::read(&file).unwrap();
        assert_eq!(kept, Kept::default());
        kept.enter(0x9b22_dbaf, "2026-12-28", [Some(4), None], &parts(&[5, 6]), plain).unwrap();
        kept.write(&file).unwrap();
        let first = std::fs::read(&file).unwrap();
        kept.suits[0].name = "Mine \"\\ é".into();
        kept.gear_names.insert(0x39fc_8baa, "Gloves I like".into());
        kept.write(&file).unwrap();
        assert_eq!(Kept::read(&file).unwrap(), kept);
        assert_eq!(std::fs::read(file.with_extension("json.old")).unwrap(), first);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "nothing half written stays");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_broken_file_is_an_empty_list_and_is_put_aside() {
        let folder = folder("broken");
        let file = folder.join("my-outfits.json");
        for bad in [&b"{ half"[..], b"", b"[]", b"{\"schema\": 2, \"outfits\": []}", b"\xff\xfe\x00", b"{\"schema\": 1, \"outfits\": 7}"] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(Kept::read(&file).unwrap(), Kept::default());
            assert!(!file.exists());
        }
        // One that cannot be read is no empty one.
        std::fs::create_dir(&file).unwrap();
        assert!(Kept::read(&file).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn entries_that_make_no_sense_are_left_out_and_the_others_stay() {
        let text = "\u{feff}{\"schema\": 1, \"outfits\": [
            {\"name\": \"\", \"character\": \"1\", \"pieces\": [\"5 0 0 0\"]},
            {\"name\": \"a hole\", \"character\": \"1\", \"pieces\": [\"5 0 0 0\", \"nonsense\"]},
            {\"name\": \"no pieces\", \"character\": \"1\", \"pieces\": []},
            {\"name\": \"twice\", \"character\": \"1\", \"pieces\": [\"5 1 1 1\"]},
            7,
            {\"character\": \"2\", \"pieces\": [\"5 0 0 0\"], \"stories_waiting\": [3, -1]}
        ], \"gear_names\": {\"zz\": \"no\", \"10\": \"yes\", \"11\": 4}}";
        let (kept, left_out) = Kept::of(text).unwrap();
        assert_eq!((kept.suits.len(), left_out), (2, 4));
        assert_eq!((kept.suits[0].name.as_str(), kept.suits[1].waiting), ("Story outfit 1", [Some(3), None]));
        assert_eq!(kept.gear_names, BTreeMap::from([(0x10, "yes".to_owned())]));
        let long = "x".repeat(500);
        assert_eq!(clean(&long).unwrap().len(), LETTERS);
        assert_eq!(clean(" \n\t "), None);
    }
}
