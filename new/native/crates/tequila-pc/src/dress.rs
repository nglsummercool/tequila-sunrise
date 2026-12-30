//! Story outfits, second step: puts pieces of clothing on the player's character, or a whole suit, and the character's own clothes again.
//! `LARP_X_OUTFITS=wear`. With `=look` it only logs when dressing would be allowed; anything else or missing: nothing here runs.
//!
//! [`wear`] and [`own_clothes`] only leave a wish. The work is done under the lock the title's script functions take, with a list of pieces of OUR OWN,
//! by the title's own functions and in the order it calls them itself (`+0x1CF4740`): a new list, copy into it what stays, the pieces, its own clean-up of
//! the list, ask for the files, wait for them, put it on, free the list.
//!
//! **Where.** Inside a script of the title's ([`BY_SCRIPTS`]): at the first call that its functions PLAYER_ID and PLAYER_PED_ID make once they have taken
//! that lock. There a script's memory belongs to the thread, as whenever a script dresses somebody; ours comes first, their call after it. Behind the
//! title's script update, where this was done until then, a thread has none ([its block]+0x1470 is 0), and whatever makes an object crashes (run
//! 65). So that word is read each time: at 0 the turn is left out.
//!
//! **The catch.** From before the title is first asked anything for a wish until the own clothes are back, `outfits-wear-on.txt` lies in the folder of the
//! game (`LARP_X_OUTFITS_CATCH`, else beside `settings.ini`). After a run that ended well it is taken away by whoever started the game; one that is still
//! there at the next start becomes `outfits-wear-off.txt`, and while that lies there `wear` is `look`.
//!
//! **The save.** What the title saves are the characters' stored outfits (`+0x78ABA10`). None is ever handed to the title from here: they are only read.
//! One way leads there from putting a list on: pieces that were put on by hand are put on again afterwards and entered into the stored outfit
//! (`+0x5EBEF80` -> `+0x19E4BA0`), so with any of those there is no dressing at all. Not used for their writing there: `+0x27C62F0`, `+0x27AB720`,
//! `+0x3998880`, `+0x19E4BA0`, and `+0x3EB8F90` (what the script function calls; it also sets the "story outfit").
//! And a guard: all stored outfits of the character are copied before, and compared right after, after 1 s and after 5 s. As long as something of ours is
//! on, it is also looked whether a piece of ours has got into them (a script of the title's may copy what is worn). If so: an error in the log and no
//! more dressing in this session, said on the screen too. Nothing is put back by itself then. So that it does not come to that, the own clothes come
//! back by themselves when a mission or a race begins, and when something of ours goes on the screen says before what to take it off. A shop or a
//! wardrobe cannot be told from here. What is on is seen on the character, not remembered: a mission may dress it, or bring a suit of ours back.
//!
//! Read in the program only and never seen in the game: that this is all a whole suit needs, and that the title leaves it on.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use larp_loader::callhook::{Regs, redirect_call};

use crate::scripthook::{self, Native};

mod mine;
use mine::Mine;

/// A piece as the log of the first step writes it: its hash and the three numbers beside it. All three 0: only the hash is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub hash: u32,
    pub numbers: [u32; 3],
}

impl Piece {
    /// What the title itself enters into a list for a worn piece (`+0x1AD8F1E`): the first number is the piece, the second its variant (0: the usual
    /// one). The third is what it came with, and is not needed.
    fn entry(&self) -> [u32; 2] {
        if self.numbers[0] == 0 { [self.hash, 0] } else { [self.numbers[0], self.numbers[1]] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Waiting,
    /// The pieces wished for were seen on the character.
    Worn,
    /// Nothing of ours is on.
    Own,
    Refused(&'static str),
}

/// `whole`: in place of the clothes; otherwise over what is worn now. The last wish counts.
pub fn wear(name: &str, pieces: &[Piece], whole: bool) {
    leave(Wish { name: name.to_owned(), pieces: pieces.to_vec(), kind: if whole { Kind::Whole } else { Kind::Over } });
}

/// Back to the character's own clothes, as the title has them stored.
pub fn own_clothes() {
    leave(Wish { name: "own clothes".to_owned(), pieces: Vec::new(), kind: Kind::Own });
}

pub fn answer() -> Answer {
    if !ON.load(Ordering::Acquire) {
        return Answer::Refused(*lock(&WHY_OFF));
    }
    let mut waiting = lock(&WISH);
    // (While a menu holds the scripts nobody comes by at all.)
    if waiting.as_ref().is_some_and(|(_, left)| left.elapsed() > NOBODY_CAME) && !at_work() {
        *waiting = None;
        *lock(&ANSWER) = Answer::Refused("no script of the game came by");
        tracing::warn!("dress: refused: no script of the game came by in {NOBODY_CAME:?} ({})", came_by());
    }
    *lock(&ANSWER)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Whole,
    Over,
    Own,
}

#[derive(Clone, Debug, PartialEq)]
struct Wish {
    name: String,
    pieces: Vec<Piece>,
    kind: Kind,
}

const OFF: &str = "this build only collects them, wearing comes later";
const BAD_END: &str = "a run ended badly with clothes on: delete outfits-wear-off.txt to try again";
const NOT_KNOWN: &str = "the game is not as it is known";
const OUR_FAULT: &str = "a fault of our own: off until the next start";
/// Why there is no dressing, as long as [`ON`] is not set.
static WHY_OFF: Mutex<&str> = Mutex::new(OFF);
const CHANGED: &str = "the stored clothes changed after dressing: no more of it in this session";
const NO_CATCH: &str = "the file that catches a crash cannot be written";
const STILL_ON: &str = "some of it is still on: choose your own clothes once more";
/// The wish nobody made: the own clothes before a mission or a race may store what is worn.
const BY_ITSELF: &str = "own clothes, by itself";

/// What the screen says, each line for itself (they are short, for the box has one): that something of ours went on, that the own clothes came back by
/// themselves, that they did not, and that what the title has stored is not as before.
const HEAD: &str = "Outfits";
const ON_NOW: &str = "On. Take it off before a shop, a wardrobe or a mission,\nor the game may keep it as your own clothes.";
const ON_ONLY: &str = "On, but the game saves none of this kind: gone after a load.\nTake it off before a shop, a wardrobe or a mission.";
const KEPT: &str = "On, and stored as your own clothes: it stays on.\nThe first line of the list brings your old clothes back.";
const GIVEN_BACK: &str = "Your old clothes are back on, and stored as yours.";
const NOT_GIVEN_BACK: &str = "your old clothes are on, but the game has not stored them: choose them once more";
const BACK: &str = "A mission or race begins: your own clothes are back on.";
const STUCK: &str = "A mission or race began and this outfit is still on.\nPut your own clothes on from the list as soon as you can.";
const GOT_IN: &str = "Your stored clothes changed while this outfit was on.\nNot bought? Load a save from before you put it on.";

static ON: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static WAITS: AtomicBool = AtomicBool::new(false);
/// Milliseconds after [`began`] at which there is something to do without a wish.
static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);
static WISH: Mutex<Option<(Wish, Instant)>> = Mutex::new(None);
static ANSWER: Mutex<Answer> = Mutex::new(Answer::Own);
static WORK: Mutex<Work> = Mutex::new(Work { step: Step::Idle, ours: Vec::new(), changed: false, was_busy: false, mine: Vec::new() });
/// What is put on is stored as the character's own (`LARP_X_OUTFITS_KEEP=1`), and where it is written down what was its own before.
static KEEPS: AtomicBool = AtomicBool::new(false);
static MINE: OnceLock<PathBuf> = OnceLock::new();
/// How often scripts came by at each of [`BY_SCRIPTS`], and how often without a script's memory.
static CAME: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static WITHOUT: AtomicU64 = AtomicU64::new(0);
/// The folder of the catch, and whether its file lies there now.
static CATCH: OnceLock<PathBuf> = OnceLock::new();
static MARKED: AtomicBool = AtomicBool::new(false);

fn began() -> Instant {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    *BEGAN.get_or_init(Instant::now)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn leave(wish: Wish) {
    if ON.load(Ordering::Acquire) {
        // (All three under the one lock, as in `turn`: no answer to an older wish is taken for this one's.)
        let mut waiting = lock(&WISH);
        *waiting = Some((wish, Instant::now()));
        *lock(&ANSWER) = Answer::Waiting;
        WAITS.store(true, Ordering::Release);
    }
}

/// A wish is given up after so long.
const PATIENCE: Duration = Duration::from_secs(5);
/// And one that no script came by for, after this.
const NOBODY_CAME: Duration = Duration::from_secs(8);
/// So long the clothes must have stayed the same before (else the title is changing them itself).
const STILL: Duration = Duration::from_millis(500);
/// The stored outfits are compared again after these.
const FIRST_LOOK: Duration = Duration::from_secs(1);
const LAST_LOOK: Duration = Duration::from_secs(5);
/// And from the first of ours on, looked at every so often.
const EVERY: Duration = Duration::from_secs(5);
/// While something of ours is on, it is asked so often whether a mission begins; and the own clothes that did not come back are tried again after this.
const ASKS: Duration = Duration::from_millis(500);
const AGAIN: Duration = Duration::from_secs(8);
/// What is stored so long after something of ours was last seen on was bought; before that the title may have stored it off the character.
const LONG_OFF: Duration = Duration::from_secs(30);

/// Most pieces a person or a list has (the title takes no request for more, `+0x27743CF`).
const MOST: usize = 255;

/// The hash of the title's tag "TransientItem".
const THROWAWAY: u32 = 0x1696_2b54;

const PLAYER: usize = 0xab5_6e38;
const KINDS: usize = 0xabb_eecc;
const NUMBERS: usize = 0xabb_eed8;
const PLACES: usize = 0xabb_eee8;
/// Parts of a person: the clothes, the character, the pieces put on by hand, climbing, being a player.
const CLOTHES: usize = 7;
const CHARACTER: usize = 0x12;
const BY_HAND: usize = 0x20;
const CLIMBS: usize = 0x25;
const PLAYS: usize = 0x33;
/// The characters' stored outfits: rows, how many, size of one; and the outfit "what is worn".
const ROWS: usize = 0x78a_ba10;
const ROW_COUNT: usize = 0x78a_ba18;
const ROW: usize = 0x948;
const WORN: u32 = 0x3db5_f65a;
/// The table of pieces for each of the two bodies; the classes, of which those with a mark are the body itself (skin, hair).
const PIECES: usize = 0xab5_66c0;
/// And that of its kits: several pieces under one number, as a whole outfit has them.
const KITS: usize = 0xab5_6730;
const CLASSES: usize = 0xab5_67f8;
const CLASS_COUNT: usize = 0xab5_6800;
/// The title's lists of pieces, `0x80` bytes each, and how many places for one there are.
const LISTS: usize = 0x78a_34d8;
const LIST_COUNT: usize = 0x78a_34d4;
/// The lock of the script functions, and that of the lists.
const SCRIPTS: usize = 0xaad_44e0;
const LISTS_LOCK: usize = 0x789_5ab8;

const MISSION: usize = 0x9e4_0e38;
const RACE: usize = 0x92e_155c;
/// The number of the cutscene that has the game, and of the one that has it from the next update on (`+0x122A800` copies it). One scene takes it when it
/// is 0 (`+0x3145BE0`), and gives it back when it is taken away (`+0x24A990`): 0 is none, also with scenes held ready or playing at the roadside.
const SCENE: usize = 0x800_2edc;
const SCENE_NEXT: usize = 0x800_2ed8;
/// Only for the log. NOT a cutscene: the size of a table that `+0x1D7B380` fills once, when a script first asks; `0x8000000000000081` ever after.
const SCENE_TABLE: usize = 0xa9e_cae0;
/// (As `radio.rs` has them.) Not 0: nothing is played now.
const HELD_UP: [usize; 4] = [0x984_8c01, 0xabb_e2e0, 0xabb_e2e1, 0x744_6278];

const ENTER: usize = 0x4b40;
const LEAVE: usize = 0x4d9_dab0;
const NEW: usize = 0x1ad_8d40;
const STORE: usize = 0x27c_4bb0;
const OPEN: usize = 0x1aa_b2b0;
const COPY: usize = 0x1ad_8e10;
const USUAL: usize = 0x3e4_64a0;
const ADD: usize = 0x1d8_e120;
const FIT: usize = 0x277_2770;
const ASK: usize = 0x279_93d0;
const KEY: usize = 0x277_8aa0;
const THERE: usize = 0x19e_4dd0;
const PUT_ON: usize = 0x19e_4e60;
const FREE: usize = 0x1ad_8a70;

/// The calls that PLAYER_ID and PLAYER_PED_ID make right after they have taken the lock of the script functions: where, and what they call. The first
/// makes an object from the script's memory and reads that word itself, so it is set there; the second comes by surely, for the word it is looked at.
const BY_SCRIPTS: [(usize, usize); 2] = [(0x22d_313e, 0x183_43e0), (0x450_44a7, 0x517_2940)];
/// In the thread's block: the memory of the script that runs, and that script.
const SCRIPT_MEMORY: usize = 0x1470;
const SCRIPT: usize = 0x1478;

/// The title's own code: every function called from here, how it calls them itself, and everything that is read.
const CODE: [(usize, &str); 58] = [
    // A list into a character's stored outfit: character, list, the outfit's name; as the title's script function calls it. (What it does: the outfit's own
    // list is emptied and gets each pair of ours. It does not ask who owns them, and keeps nothing of our list, as long as the outfit has one already.)
    (STORE, "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 28 66 83 FA FF 0F 84 B5 01 00 00 89 CE 44 89 C1 89 D7 44 89 C3 E8 77 35 FB FF 84 C0 0F 84 9E 01 00 00 48 8B 0D 88 EF 31 08 89 F2"),
    (0x27c_4cbb, "44 8B 71 04 66 41 83 FE FF 0F 84 A9 00 00 00 44 89 F1 E8 BE 06 FE FF 84 C0 0F 84 99 00 00 00 89 F9 E8 5F E4 97 FE 48 85 C0 0F 84 95 00 00"),
    (0x27c_4d3d, "44 89 F1 E8 6B 03 FB FF 41 8B 7F 04 48 85 FF 74 33 49 8B 77 08 48 C1 E7 03 48 89 F1 44 89 F2 45 31 C0 45 31 C9 E8 B9 93 5C FF 48 83 C6 08 48 83 C7 F8 75 E5 EB 0E"),
    (0x3e8_366e, "48 8B 06 44 8B 40 10 8B 08 8B 50 08 E8 31 4D 03 00 48 8B 4E 08 0F B6 C0"),
    (0x3eb_83b0, "E9 FB C7 90 FE"),
    // (What the title's "copy what is worn" says to COPY: both the body and the clothes.)
    (0x1ad_8a60, "41 B0 02 E9 A8 03 00 00"),
    (LEAVE, "48 8B 01 FF 49 10 75 2A 49 B8 00 00 00"),
    // A new list: number out, "had it already" out, whose it is. A number whose low half is FFFF is none.
    (NEW, "56 57 53 48 83 EC 20 48 89 CE 48 8D 0D 67 CD DB 05 44 89 C3 48 89 D7 E8 E4 BD 52 FE C6 07"),
    (0x1ad_8de0, "8B 42 FA 0F B7 C9 FF C0 66 89 42 FA C1 E0 10 C6 42 FC 01 88 5A E2 09 C8 EB D1"),
    // A list by its number.
    (0x277_2490, "0F B7 C1 3B 05 3B 10 13 05 73 21 C1 E0 07 48 8D 15 2B 10 13 05 C1 E9 10 48 8D 54 10 08 31 C0 44 0F B7 42 78 44 39 C1 48 0F 44 C2 C3"),
    (0x277_7088, "48 8B 47 50 8B 57 4C 48 89 C1 48 85 D2 74 31 4C 8D 04 D5 00"),
    // Opened for writing, before it is filled.
    (OPEN, "56 48 83 EC 30 89 CE 48 8D 0D FA A7 DE 05 E8 7D 98 55 FE 89 F1 E8 C6 71 CC 00 48 85 C0 74 48 80 78 7C 00 75 42 83 38 00 75 1B 40 B6 01 C6"),
    // What a person wears into a list: person, list, what (0 the body alone, 1 the clothes alone, 2 both), and which numbers of a piece go in.
    (COPY, "41 57 41 56 41 55 41 54 56 57 55 53 48 81 EC 78 01 00 00 44 88 44 24 4F 48 85 C9 0F 84 C0 01 00 00 48 89 CE"),
    (0x1ad_8f1e, "80 7C 24 4F 01 48 8B 40 08 44 8B 40 10 44 8B 08 8B 40 04 74 3C 83 7C 24 5C 00 75 05 45 84 F6 74 22 31 C9 44 89 E2 89 44 24 20 88 4C 24 38"),
    (0x277_64d6, "44 89 29 89 69 04 44 8A 8C 24 B8 00 00 00 89 FA 41 89 F0 E8 32 7C 61 FF 90 48"),
    // A piece's usual variant.
    (USUAL, "55 56 57 48 83 EC 10 48 8D 6C 24 10 89 D7 48 89 CE 48 83 EC 20 31 C9 E8 F4 FA 21 FC 48 83 C4 20 48 85 C0 74"),
    // A piece into a list: the pair, list, "not of the body", "only of the body".
    (ADD, "41 57 41 56 41 55 41 54 56 57 55 53 48 83 EC 28 48 89 CE 48 8D 0D 7E 79 B0 05 44 89 CB 44 89 C5 41 89 D7 E8 F8 69 27 FE 44 89 F9 E8 40 43"),
    (0x1d8_e18a, "41 8B 4D 18 E8 CD 7E 44 FF 84 C0 74 61 40 84 ED 74 60 E9 C6 00 00 00 31 C9 44 89 F2 45 31 E4 E8 F2 97 0B 02 48 85 C0 0F 84 26"),
    // The clean-up of a list for a person: list, person, a pair more, and nothing, nothing, 0; as the title calls it.
    (FIT, "55 41 57 41 56 41 55 41 54 56 57 53 48 81 EC A8 00 00 00 48 8D AC 24 80 00 00 00 41 89 CC 4C 89 4D A0 66 41 83 FC FF 0F 84 DC 13 00 00 48 89 D6 C7 45 18 00 00 00 00 48 85 D2 0F 84 C9 13 00 00 8B 85 98 00 00 00 4D 89 C6 84 C0 78 07 C7 45 18 80 00 00 00 B8 00"),
    (0x1cf_4867, "89 F1 48 89 FA 45 31 C0 45 31 C9 C7 44 24 28 00 00 00 00 48 C7 44 24 20 00 00 00 00 31 DB E8 E6 DE A7 00 48"),
    // The request for a list's files, and the title's own one with nobody to tell.
    (ASK, "41 56 56 57 53 48 81 EC 98 00 00 00 89 CE 48 8D 0D D3 C6 0F 05 4D 89 CE 4C 89 C7 89 D3 E8 4E B7 86 FD 89 F1 E8 97 90 FD FF 48 85 C0 74 71 80 78 7B 01 48 89 C6 75 68 48"),
    (0x279_9407, "48 89 F1 E8 A1 AF FD FF 84 C0 74 5C C4 C1 7C 10 06 48 8D 44 24 70 48 8D 4C 24 50 4C 8D 4C 24 40 48 89 F2 41 89 D8 C5 FC 11 00 C5 FC 10 07"),
    (0x1dc_df5a, "C5 F8 57 C0 4C 8D 4C 24 50 4C 8D 44 24 30 89 F1 B2 01 C4 C1 7C 11 01 C4 C1 7C 11 00 C5 F8 77 E8 52 B4 9C 00"),
    (0x277_43cf, "81 7E 4C FF 00 00 00 77 36"),
    (KEY, "56 48 83 EC 20 48 89 CE 89 D1 E8 E1 99 FF FF 48 85 C0 74 1E 80 78 7C 00 74 18 80 78 7D 00 74 12 8B 48 08 89 4E 08 48 8B 00 48 89 06 48 83 C4 20 5E C3 8B 05"),
    (THERE, "56 57 48 83 EC 28 48 89 CE 48 8D 7C 24 20 48 89 F9 48 89 F2 E8 87 23 16 FF 8A 56 0A 48 89 F9 E8 CC 2E DB 00 90 48 83 C4 28 5F 5E"),
    // Putting it on: person, key, how (2: all of it), nothing, done, failed; and how the script function calls it.
    (PUT_ON, "56 57 53 48 81 EC 90 00 00 00 48 8B B4 24 D8 00 00 00 48 8B 84 24 D0 00 00 00 4C 8D 54 24 70 4C 8D 5C 24 50 C5 FC 10 06 C4 C1 7C 11 02 C5 FC 10 00 48 8D 44 24 40 C4 C1 7C 11 03 48 8B 3A 48 89 38 8B 52 08 4C 89 4C 24 28 45 31 C9 4C 89 54 24 38 4C 89 5C 24 30 48 C7 44 24 20 00 00 00 00 89 50 08 48 89 C2 C5 F8 77 E8 53 36 D9 00 84 C0 75 1B 48 8B 56 08 48 85 D2"),
    (0x3eb_9010, "C5 F9 EF C0 48 8D 84 24 80 00 00 00 48 8D 4C 24 60 48 8D 54 24 50 41 B0 02 31 FF C5 FE 7F 00 C5 FE 7F 01 41 28 D8 4C 8B 0E 4C 89 0A 44 8B 4E 08 48 89 4C 24 20 4C 89 F1 48 89 44 24 28 44 89 4A 08 45 31 C9 C5 F8 77 E8 04 BE B2 FD"),
    (0x277_8533, "48 89 CE 49 89 D6 8B 0D A1 D5 11 05 8B 15 97 D5 11 05 31 C0 48 85 F6 0F 84 C9 03 00 00 29 D1 81 F9 FF 00 00 00 0F 87 BB 03 00 00 48 83 7E 28 00 0F 84 C4 03 00 00"),
    (FREE, "56 48 83 EC 20 89 CE 48 8D 0D 3A D0 DB 05 E8 BD C0 52 FE 89 F1 E8 06 9A C9 00 48 85 C0 74 07 89 F1 E8 2A 9A C9 00 48 8D 0D 1B D0 DB 05 48 83 C4 20 5E E9 09 50"),
    // Freed right after it was put on, by the title too.
    (0x385_087e, "48 89 F1 8B 50 04 C5 F8 77 E8 64 7A F2 FE 8B 4B 04 E8 DC 81 28 FE"),
    // The pieces put on by hand: how many, where, and the state of one; and a person's part.
    (0x5eb_ef8d, "8B 81 74 01 00 00 85 C0 75 0E 48 83"),
    (0x5eb_efa5, "48 8D B1 78 01 00 00 45 31 E4 48 8D 7C 24 2C 80 7E 1C 03 48 89 CB 75 5E 83 7E"),
    (0x4ed_a820, "89 C8 25 00 00 3E 00 3D 00 00 06 00 75 3A 81 E1 FF FF 01 00 0F AF 0D 91 46 CE 05 48 8B 05 96 46 CE 05 83 C1 20 0F B7 04 48 48 3D FF FF 00 00 74 17 48 8B 0D 90 46 CE 05 48 0F AF 81 08 02 00 00 48 03 81 00 02 00 00 C3"),
    // The rows of the stored outfits, their size, the one worn, and the places in a row.
    (0x1aa_a7a5, "44 0F B7 15 6B 12 E0 05 31 C0 4D 85 D2 74 56 4C 8B 1D 55"),
    (0x1aa_a7cc, "4C 69 F7 48 09 00 00"),
    (0x1aa_a801, "41 0F B6 C0 41 8B 44 81 20"),
    (0x114_321b, "0F B7 48 18 48 85 C9 74 55 48 8B 50 10 49 89 C8 48 89"),
    (0x114_325d, "C1 E1 04 48 01 CA 48 39 D0 74 11 39 38 48 8D 48 04"),
    // The player, a person's clothes, the classes' marks, the table of pieces.
    (0x3ea_4bc2, "48 8B 05 6F 22 CB 06 48 85 C0 74 33 8B 88 9C 00 00 00"),
    (0x1ad_8ecb, "89 C1 BA AB AA AA AA 48 0F AF CA 48 8B 54 24 50 48 C1 E9 21 48 8B AC CA 68 01 00 00 8D 0C 49 29 C8 48 8D 3C 80 48 8B 74 FD 00 8B 4E"),
    (0x11d_6060, "56 0F B7 15 98 07 98 09 48 85 D2 74 4F 4C 8B 05 84 07 98 09 49 89 D1 4C 89 C0 4D 89 CA 49 D1 EA 4F 8D 1C 92 4C 89 D6 48 F7 D6 4E 8D 5C D8 28 4C 01 CE 41 39 4B D8 49 0F 43 F2 49 0F 42 C3 49 89 F1 48 85 F6 7F D4 48 8D 14 92 49 8D 14 D0 48 39 D0 74 09 39 08 75 05 8A 40 20 EB 02 31 C0 5E C3"),
    (0x3e2_4463, "80 79 28 01 0F 85 B1 00 00 00 8B 41 18 48 85 C0 74 70 41 89 D1 4C 8B 41 20 41 89 D2 44 8D 58 FF 41 80 E1 7F 41 C1"),
    // A kit's pieces, as "a piece into a list" takes them, and the look-up of a kit.
    (0x1d8_e1a1, "31 C9 44 89 F2 45 31 E4 E8 F2 97 0B 02 48 85 C0 0F 84 26 01 00 00 44 8B 60 3C 4D 85 E4 0F 84 A3 00 00 00 4C 8B 70 40 49 C1 E4 03"),
    (0x3e4_79a0, "0F B6 C1 48 8D 0C 40 C1 E1 04 48 03 0D 7F ED D0 06 E9 5A F2 FF FF"),
    (0x3e2_3087, "41 8B 44 00 04 48 8D 04 80 48 C1 E0 04 48 03 41 10"),
    // Whether the player plays (1 and 2: no), and is on a ladder.
    (0x29e_10d8, "48 8B 80 80 10 00 00 48 85 C0 74 0B 8B B8 B8 00 00 00 83 FF 01"),
    (0x50e_1ac0, "48 83 EC 28 E8 97 FD EB FF 48 85 C0 74 09 F6 80 40 0E 00 00 20 75 07"),
    // Where scripts come by: the lock taken, then the call that ours goes before.
    (0x22d_312f, "48 8D 3D AA 13 80 08 48 89 F9 E8 02 1A D3 FD E8 9D 12 56 FF"),
    (0x450_449a, "E8 A1 06 B0 FB 48 8D 5C 24 20 48 89 D9 E8 94 E4 C6 00"),
    // The number of the cutscene: handed on, taken, given back, asked for; what "plays" means beside it; and the table that is no cutscene.
    (0x122_a800, "8B 05 D2 86 DD 06 C7 05 D0 25 93 09 00 00 00 00 89 05 C6 86 DD 06"),
    (0x314_5be0, "31 C0 B2 01 F0 0F B1 0D EC D2 EB 04"),
    (0x24a_990, "89 C8 31 C9 F0 0F B1 0D 3C 85 DB 07 C3"),
    (0x4da_3590, "8B 05 46 F9 25 03 C3"),
    (0x4da_3560, "85 C9 75 03 31 C0 C3"),
    (0x517_2139, "48 01 C2 49 8B 44 11 18 F6 40 49 18 40 0F 94 C6"),
    (0x1d7_b63f, "48 B9 81 00 00 00 00 00 00 80 48 8D 1D 88 14 C7 08"),
    // The mission flag.
    (0x3e9_5de0, "38 0D 52 B0 FA 05 74 06 88 0D 4A B0 FA 05 C3"),
];
/// The lock's own beginning; the engine's fixes put a jump of ours there, after having compared the same.
const ENTER_CODE: [u8; 13] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b];

const PLAYER_PED_ID: Native = Native { rva: 0x450_4480, hash: 0x6471_f11f_f69d_8a77 };
const SAVING: Native = Native { rva: 0x446_00c0, hash: 0xf5b0_5e48_c919_637e };
const SAVE_PENDING: Native = Native { rva: 0x445_f840, hash: 0xcaf5_a18e_7a23_4107 };
const SAVE_QUEUED: Native = Native { rva: 0x445_f7f0, hash: 0x0f62_045b_14d3_b3b1 };
const FADED_IN: Native = Native { rva: 0x3cd_48c0, hash: 0x0430_b50d_c806_5bd9 };
const SWITCHING: Native = Native { rva: 0x445_fe00, hash: 0xad68_86e2_12df_34e0 };
const IN_VEHICLE: Native = Native { rva: 0x4bf_5e90, hash: 0xe2da_35f4_6685_4298 };
/// NOT among them: PLAYER_ID, which gives the ADDRESS of a new object, and "is the control on" (`+0x4503000`), which looks its argument up as a number.
const NATIVES: [Native; 7] = [PLAYER_PED_ID, SAVING, SAVE_PENDING, SAVE_QUEUED, FADED_IN, SWITCHING, IN_VEHICLE];

/// What the title is asked to do; in the tests somebody else does it. Only called from [`Title::turn`].
trait Hands {
    fn read(&self, at: usize, bytes: &mut [u8]) -> bool;
    /// Why there is to be no dressing now, by the title's script functions.
    fn held(&self) -> Option<&'static str>;
    fn enter(&self, lock: usize);
    fn leave(&self, lock: usize);
    fn new_list(&self) -> u32;
    fn open(&self, list: u32) -> bool;
    fn copy(&self, person: usize, list: u32, what: u8) -> bool;
    fn usual(&self, piece: u32) -> u32;
    /// Pieces of the body itself the title refuses here.
    fn add(&self, entry: [u32; 2], list: u32) -> bool;
    fn fit(&self, list: u32, person: usize, more: Option<[u32; 2]>);
    fn ask(&self, list: u32) -> bool;
    fn key(&self, list: u32) -> [u32; 3];
    fn is_there(&self, key: &[u32; 3]) -> bool;
    fn put_on(&self, person: usize, key: &[u32; 3]) -> bool;
    fn free(&self, list: u32);
    /// A list into the stored outfit of that name, which has one already.
    fn store(&self, character: u32, list: u32, name: u32) -> bool;
    /// Whether what is put on is stored as the character's own clothes.
    fn keeps(&self) -> bool;
    /// Writes down whose own clothes ours stand for. Whether that is on the disk now.
    fn remember(&self, mine: &[Mine]) -> bool;
    /// The catch: from here on (or no longer) something of ours is at work. Whether that stands in the folder now.
    fn mark(&self, on: bool) -> bool;
    /// Says something on the screen.
    fn tell(&self, text: &'static str);
}

/// Copies memory of our own process, or says that not all of it can be read.
fn own(at: usize, bytes: &mut [u8]) -> bool {
    use windows_sys::Win32::System::{Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess};
    let mut got = 0;
    // SAFETY: room for as many bytes as are asked for.
    unsafe { ReadProcessMemory(GetCurrentProcess(), at as *const _, bytes.as_mut_ptr().cast(), bytes.len(), &mut got) != 0 && got == bytes.len() }
}

/// The title's functions at their places.
struct Real {
    base: usize,
}

/// Four words: whom to tell and how. All 0: nobody.
const NOBODY: [u64; 4] = [0; 4];

// SAFETY of every call below: the code at each place was compared with `CODE` in `start` (else nothing here runs), with the arguments the title gives them
// itself; and they run in `Title::turn` alone, in a script of the title's ([`by_a_script`]), with the lock of the script functions held. `person` is the
// player's, read anew in the same turn under that lock; `list` one of our own that was not freed yet; what is pointed to is ours and outlives the call.
impl Hands for Real {
    fn read(&self, at: usize, bytes: &mut [u8]) -> bool {
        own(at, bytes)
    }

    fn held(&self) -> Option<&'static str> {
        let is = |native, args: &[u64]| {
            // SAFETY: its hash was compared in `start`; in a script of the title's, in a turn.
            unsafe { scripthook::call(native, args) }
        };
        let yes = |native, args: &[u64]| is(native, args)[0] & 0xff != 0;
        if yes(SAVING, &[]) || yes(SAVE_PENDING, &[]) || yes(SAVE_QUEUED, &[]) {
            return Some("the game is saving");
        }
        if !yes(FADED_IN, &[]) || yes(SWITCHING, &[]) {
            return Some("the game is loading or changing the character");
        }
        let [a, b, ..] = is(PLAYER_PED_ID, &[]);
        yes(IN_VEHICLE, &[a, b, 0, 0, 0]).then_some("in a vehicle")
    }

    fn enter(&self, lock: usize) {
        // SAFETY: as above; the lock may be taken again by its holder.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize)>(self.base + ENTER)(self.base + lock) }
    }

    fn leave(&self, lock: usize) {
        // SAFETY: as above; taken by `enter` on this thread.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize)>(self.base + LEAVE)(self.base + lock) }
    }

    fn new_list(&self) -> u32 {
        // (6: a script's.)
        let (mut list, mut had) = (0xffff_u32, 0_u32);
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(*mut u32, *mut u32, u8)>(self.base + NEW)(&mut list, &mut had, 6) };
        list
    }

    fn open(&self, list: u32) -> bool {
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> u8>(self.base + OPEN)(list) != 0 }
    }

    fn copy(&self, person: usize, list: u32, what: u8) -> bool {
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32, u8) -> u8>(self.base + COPY)(person, list, what) != 0 }
    }

    fn usual(&self, piece: u32) -> u32 {
        let mut variant = 0;
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(*mut u32, u32)>(self.base + USUAL)(&mut variant, piece) };
        variant
    }

    fn add(&self, entry: [u32; 2], list: u32) -> bool {
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(*const [u32; 2], u32, u8, u8) -> u8>(self.base + ADD)(&entry, list, 1, 0) != 0 }
    }

    fn fit(&self, list: u32, person: usize, more: Option<[u32; 2]>) {
        type Fit = extern "system" fn(u32, usize, *const [u32; 2], usize, usize, u32) -> u8;
        let more = more.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, Fit>(self.base + FIT)(list, person, more, 0, 0, 0) };
    }

    fn ask(&self, list: u32) -> bool {
        type Ask = extern "system" fn(u32, u8, *const [u64; 4], *const [u64; 4]) -> u8;
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, Ask>(self.base + ASK)(list, 6, &NOBODY, &NOBODY) != 0 }
    }

    fn key(&self, list: u32) -> [u32; 3] {
        let mut key = [0; 3];
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(*mut [u32; 3], u32)>(self.base + KEY)(&mut key, list) };
        key
    }

    fn is_there(&self, key: &[u32; 3]) -> bool {
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(*const [u32; 3]) -> u8>(self.base + THERE)(key) != 0 }
    }

    fn put_on(&self, person: usize, key: &[u32; 3]) -> bool {
        type PutOn = extern "system" fn(usize, *const [u32; 3], u8, usize, *const [u64; 4], *const [u64; 4]) -> u8;
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, PutOn>(self.base + PUT_ON)(person, key, 2, 0, &NOBODY, &NOBODY) != 0 }
    }

    fn free(&self, list: u32) {
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(u32)>(self.base + FREE)(list) }
    }

    fn store(&self, character: u32, list: u32, name: u32) -> bool {
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, extern "system" fn(u32, u32, u32) -> u8>(self.base + STORE)(character, list, name) != 0 }
    }

    fn keeps(&self) -> bool {
        KEEPS.load(Ordering::Acquire)
    }

    fn remember(&self, mine: &[Mine]) -> bool {
        let Some(file) = MINE.get() else { return false };
        let done = mine::write(file, mine);
        if let Err(e) = &done {
            tracing::warn!("dress: the own clothes ({}): {e}", file.display());
        }
        done.is_ok()
    }

    fn mark(&self, on: bool) -> bool {
        if MARKED.load(Ordering::Acquire) == on {
            return true;
        }
        let Some(folder) = CATCH.get() else { return false };
        // (Written at once and by itself: the log's last lines may be lost in a crash.)
        let done = if on { std::fs::write(folder.join(MARK), "Clothes of the list are on; if the game ended badly they are not put on again.\r\n") } else { std::fs::remove_file(folder.join(MARK)) };
        if let Err(e) = done {
            tracing::warn!("dress: the catch ({}): {e}", folder.join(MARK).display());
            return false;
        }
        MARKED.store(on, Ordering::Release);
        true
    }

    fn tell(&self, text: &'static str) {
        text.lines().for_each(|line| crate::panels::notice(HEAD, line));
    }
}

/// A lock of the title's, given back however the turn ends.
struct Held<'a, H: Hands>(&'a H, usize);

impl<'a, H: Hands> Held<'a, H> {
    fn take(hands: &'a H, lock: usize) -> Held<'a, H> {
        hands.enter(lock);
        Held(hands, lock)
    }
}

impl<H: Hands> Drop for Held<'_, H> {
    fn drop(&mut self) {
        self.0.leave(self.1);
    }
}

/// The player's person, as long as it is the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Person {
    at: usize,
    number: u32,
    character: u32,
    body: usize,
}

/// A worn piece: its hash, its class and the numbers beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Worn {
    class: u32,
    piece: Piece,
}

/// One stored outfit of a character, with all that goes into the save.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Place {
    name: u32,
    kind: u32,
    source: u32,
    entries: Vec<[u32; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Stored {
    /// The name of the one worn, and of the one put over it.
    worn: u32,
    over: u32,
    places: Vec<Place>,
}

impl Stored {
    fn has(&self, piece: u32) -> bool {
        self.places.iter().any(|place| place.entries.iter().any(|[hash, _]| *hash == piece))
    }
}

/// What is different now; empty: nothing is.
fn differences(before: &Stored, now: &Stored) -> Vec<String> {
    let mut all = Vec::new();
    if (before.worn, before.over) != (now.worn, now.over) {
        all.push(format!("the outfit worn was {:08x} over {:08x}, is {:08x} over {:08x}", before.worn, before.over, now.worn, now.over));
    }
    if before.places.len() != now.places.len() {
        all.push(format!("there were {} stored outfits, there are {}", before.places.len(), now.places.len()));
    }
    for (i, (a, b)) in before.places.iter().zip(&now.places).enumerate() {
        if (a.name, a.kind, a.source) != (b.name, b.kind, b.source) {
            all.push(format!("outfit {i} was {:08x} kind {:x} source {:x}, is {:08x} kind {:x} source {:x}", a.name, a.kind, a.source, b.name, b.kind, b.source));
        }
        if a.entries != b.entries {
            let only = |x: &Place, y: &Place| x.entries.iter().filter(|e| !y.entries.contains(e)).map(|[h, v]| format!("{h:08x}/{v:08x}")).collect::<Vec<_>>().join(" ");
            all.push(format!("outfit {:08x} had {} pieces, has {}; gone: [{}] come: [{}]", b.name, a.entries.len(), b.entries.len(), only(a, b), only(b, a)));
        }
    }
    all
}

impl Stored {
    /// The character's own clothes: the outfit the row names as worn. (The title goes by that name, `+0x2F7BE60`; [`WORN`] is what a row begins with.)
    fn own(&self) -> &[[u32; 2]] {
        self.own_place().map_or(&[], |place| &place.entries)
    }

    fn own_place(&self) -> Option<&Place> {
        let named = |name: u32| self.places.iter().find(|place| place.name == name && !place.entries.is_empty());
        named(self.worn).or_else(|| named(WORN))
    }
}

/// What of ours a character has had on, for the look every [`EVERY`]: kept for the whole session, for the title may bring it back.
#[derive(Clone, Debug, PartialEq)]
struct Ours {
    character: u32,
    /// Hashes that were in no stored outfit before.
    new: Vec<u32>,
    /// All that is not of the own clothes too, and whether the character was last seen with any of it. (What the title calls throwaway only if nothing
    /// else is there and own clothes went off for it: such pieces it puts on and off by itself, as c23382aa in every run, and it stores
    /// none.)
    all: Vec<u32>,
    on: bool,
    /// When it was last seen so.
    seen: Instant,
    /// The clothes worn right before the first of ours.
    own: Vec<[u32; 2]>,
    /// The name of the stored outfit when the last of ours went on, and its clothes; and at so many looks in a row one of them was gone.
    stored: (u32, Vec<u32>),
    gone: u32,
    /// A mission has begun with it on: the own clothes are to come back, also if somebody else is played at first.
    back: Option<Back>,
    look: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Back {
    /// Not before this.
    next: Instant,
    /// So often it was tried, and so often something stayed on.
    tries: u32,
    stayed: u32,
}

/// What is under way with a list that was put on.
#[derive(Clone, Debug, PartialEq)]
struct Going {
    wish: Wish,
    person: Person,
    /// What has to be seen on the person afterwards.
    goal: Vec<u32>,
    before: Stored,
    /// What the person wore when the list was made, and the clothes worn before anything of ours.
    worn: Vec<Worn>,
    own: Vec<[u32; 2]>,
    /// Some of those go off for it.
    displaces: bool,
    /// None of it is throwaway: the title can store it. It has been, or the old clothes were given back; and those are what is put on.
    storable: bool,
    stored: bool,
    old: bool,
}

#[derive(Debug, PartialEq)]
enum Step {
    Idle,
    /// Waits until the clothes have stayed the same for [`STILL`].
    Still { wish: Wish, began: Instant, seen: Option<(Instant, Person, Vec<Worn>)> },
    Loading { going: Going, list: u32, key: [u32; 3], began: Instant },
    /// It is on; the stored outfits are compared.
    Looking { going: Going, since: Instant, looked: bool },
}

#[derive(Debug)]
struct Work {
    step: Step,
    /// By character: the one who is not played now keeps what is on.
    ours: Vec<Ours>,
    /// The stored outfits were not as before once: never again in this session.
    changed: bool,
    /// There was a mission or a race the last time it was looked.
    was_busy: bool,
    /// Whose own clothes something of ours stands for in what the title has stored. (On the disk too. Nothing is taken out again: an older save may be
    /// loaded, and then a newer one.)
    mine: Vec<Mine>,
}

/// What [`Title::looked`] sees: [`Title::scene`] and why there is to be no dressing.
type Seen = ([Option<u64>; 3], Option<&'static str>);

struct Title<H> {
    base: usize,
    hands: H,
}

impl<H: Hands> Title<H> {
    fn is_known(&self) -> bool {
        let same = |(at, code): &(usize, &str)| {
            code.split(' ').enumerate().all(|(i, byte)| self.bytes(self.base + at + i).is_some_and(|[b]| u8::from_str_radix(byte, 16) == Ok(b)))
        };
        let enter: Option<[u8; 13]> = self.bytes(self.base + ENTER);
        CODE.iter().all(same) && enter.is_some_and(|code| code == ENTER_CODE || code[0] == 0xe9 || code[..2] == [0xff, 0x25])
    }

    fn bytes<const N: usize>(&self, at: usize) -> Option<[u8; N]> {
        let mut bytes = [0; N];
        (at >= 0x1_0000 && at >> 47 == 0 && self.hands.read(at, &mut bytes)).then_some(bytes)
    }

    fn many(&self, at: usize, len: usize) -> Option<Vec<u8>> {
        let mut bytes = vec![0; len];
        (len == 0 || (at >= 0x1_0000 && at >> 47 == 0 && self.hands.read(at, &mut bytes))).then_some(bytes)
    }

    fn u8(&self, at: usize) -> Option<u8> {
        self.bytes(at).map(|[b]| b)
    }

    fn u16(&self, at: usize) -> Option<usize> {
        self.bytes(at).map(|b| u16::from_le_bytes(b).into())
    }

    fn u32(&self, at: usize) -> Option<u32> {
        self.bytes(at).map(u32::from_le_bytes)
    }

    fn u64(&self, at: usize) -> Option<u64> {
        self.bytes(at).map(u64::from_le_bytes)
    }

    fn place(&self, at: usize) -> Option<usize> {
        self.u64(at).map(|p| p as usize).filter(|p| *p >= 0x1_0000 && p >> 47 == 0 && p.is_multiple_of(4))
    }

    /// A part of a person, as the title finds it (`+0x4EDA820`).
    fn part(&self, person: u32, kind: usize) -> Option<usize> {
        let kinds = self.u32(self.base + KINDS).filter(|k| (kind as u32 + 1..=512).contains(k))? as usize;
        if person & 0x3e_0000 != 0x6_0000 {
            return None;
        }
        let number = self.u16(self.place(self.base + NUMBERS)? + 2 * ((person as usize & 0x1_ffff) * kinds + kind)).filter(|n| *n != 0xffff)?;
        let places = self.place(self.base + PLACES)? + 16 * kind;
        let size = self.u64(places + 8).filter(|s| (1..=0x4_0000).contains(s))? as usize;
        Some(self.place(places)? + number * size)
    }

    fn person(&self) -> Option<Person> {
        let at = self.place(self.base + PLAYER)?;
        let number = self.u32(at + 0x9c)?;
        let character = self.u32(self.place(self.part(number, CHARACTER)? + 0x58)?)?;
        // (The title asks the model's own record which of the two bodies it is.)
        let body = usize::from(self.u32(self.place(at + 0x20)? + 0x264)? != 0xf6a7_0676);
        Some(Person { at, number, character, body })
    }

    fn worn(&self, person: &Person) -> Option<Vec<Worn>> {
        let clothes = self.part(person.number, CLOTHES)?;
        let count = self.u32(clothes + 0x160).filter(|n| (1..=MOST as u32).contains(n))? as usize;
        let piece = |i: usize| {
            let slot = self.place(clothes + 0x168 + 8 * (i / 3))? + 0x28 * (i % 3);
            let (what, beside) = (self.place(slot)?, self.place(slot + 8)?);
            let numbers = [self.u32(beside)?, self.u32(beside + 4)?, self.u32(beside + 0x10)?];
            Some(Worn { class: self.u32(what + 0x54)?, piece: Piece { hash: self.u32(what + 0x50)?, numbers } })
        };
        (0..count).map(piece).collect()
    }

    /// The states of the pieces the player or a script has put on by hand. None there: nothing gets into the stored outfit by dressing.
    fn by_hand(&self, person: &Person) -> Option<Vec<u8>> {
        let part = self.part(person.number, BY_HAND)?;
        let count = self.u32(part + 0x174).filter(|n| *n <= 64)? as usize;
        (0..count).map(|i| self.u8(part + 0x178 + 0x38 * i + 0x1c)).collect()
    }

    /// The class of a piece, if the table of this body has it (`+0x3E24460`). `Some(None)`: it cannot be worn by this body.
    fn class(&self, body: usize, piece: u32) -> Option<Option<u32>> {
        match self.record(PIECES, 0x58, body, piece)? {
            Some(record) => self.u32(record + 0x18).map(Some),
            None => Some(None),
        }
    }

    /// The pieces of an entry with their classes: itself, or those of the title's kit of that number, kits in kits too (`+0x1D8E1A1`). None: this body has
    /// neither, or it cannot be read.
    fn spread(&self, body: usize, entry: [u32; 2], deep: u32) -> Option<Vec<([u32; 2], u32)>> {
        if let Some(class) = self.class(body, entry[0])? {
            return Some(vec![(entry, class)]);
        }
        let kit = self.record(KITS, 0x50, body, entry[0]).filter(|_| deep > 0)??;
        let count = self.u32(kit + 0x3c).filter(|n| (1..=64).contains(n))? as usize;
        let first = self.place(kit + 0x40)?;
        let mut all: Vec<([u32; 2], u32)> = Vec::new();
        for i in 0..count {
            for one in self.spread(body, [self.u32(first + 8 * i)?, self.u32(first + 8 * i + 4)?], deep - 1)? {
                if !all.iter().any(|(e, _)| e[0] == one.0[0]) {
                    all.push(one);
                }
            }
        }
        Some(all)
    }

    /// Where one of the title's tables for the two bodies has a number's record. `Some(None)`: nowhere.
    fn record(&self, table: usize, size: usize, body: usize, piece: u32) -> Option<Option<usize>> {
        let table = self.place(self.base + table)? + 0x30 * body;
        if self.u8(table + 0x28)? != 1 {
            return None;
        }
        let groups = self.u32(table + 0x18).filter(|n| n.is_power_of_two() && *n <= 1 << 20)? as usize;
        let (first, records) = (self.place(table + 0x20)?, self.place(table + 0x10)?);
        for i in 0..groups.min(64) {
            let group = first + 0xd0 * (((piece >> 7) as usize + i) & (groups - 1));
            let marks: [u8; 16] = self.bytes(group)?;
            for slot in (0..16).filter(|s| marks[*s] == (piece & 0x7f) as u8).map(|s| group + 0x10 + 12 * s) {
                if self.u32(slot)? == piece {
                    return Some(Some(records + size * self.u32(slot + 4)? as usize));
                }
            }
            if marks.contains(&0x80) {
                return Some(None);
            }
        }
        None
    }

    /// The classes that are the body itself: skin, head, hair (`+0x11D6060`).
    fn of_the_body(&self) -> Option<Vec<u32>> {
        // (As many as there are: run 75 read nothing with a limit of 1,024 here or one like it beside it.)
        let count = self.u16(self.base + CLASS_COUNT).filter(|n| *n > 0)?;
        let rows = self.many(self.place(self.base + CLASSES)?, 0x28 * count)?;
        Some(rows.chunks_exact(0x28).filter(|row| row[0x20] != 0).map(|row| u32::from_le_bytes([row[0], row[1], row[2], row[3]])).collect())
    }

    /// What a list of the title's holds. A number that is no list's (or is one's that is gone): nothing.
    fn entries(&self, list: u32) -> Option<Vec<[u32; 2]>> {
        let slot = (list & 0xffff) as usize;
        if slot >= self.u32(self.base + LIST_COUNT)? as usize {
            return Some(Vec::new());
        }
        let at = self.base + LISTS + 0x80 * slot;
        if self.u16(at + 0x78)? != (list >> 16) as usize {
            return Some(Vec::new());
        }
        let count = self.u32(at + 0x4c).filter(|n| *n <= 1024)? as usize;
        if count == 0 {
            return Some(Vec::new());
        }
        let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        Some(self.many(self.place(at + 0x50)?, 8 * count)?.chunks_exact(8).map(|e| [word(e), word(&e[4..])]).collect())
    }

    /// All stored outfits of a character, read under the lock of the lists.
    fn stored(&self, character: u32) -> Option<Stored> {
        let _held = Held::take(&self.hands, LISTS_LOCK);
        let rows = self.place(self.base + ROWS)?;
        let row = (0..self.u16(self.base + ROW_COUNT)?).map(|i| rows + ROW * i).find(|row| self.u32(*row) == Some(character))?;
        let count = self.u16(row + 0x18).filter(|n| (1..=256).contains(n))?;
        let first = self.place(row + 0x10)?;
        let place = |i: usize| {
            let at = first + 16 * i;
            Some(Place { name: self.u32(at)?, entries: self.entries(self.u32(at + 4)?)?, kind: self.u32(at + 8)?, source: self.u32(at + 12)? })
        };
        Some(Stored { worn: self.u32(row + 0x20)?, over: self.u32(row + 0x24)?, places: (0..count).map(place).collect::<Option<_>>()? })
    }

    /// A mission or a race, which do not pass within a wish's time.
    fn busy(&self) -> Option<&'static str> {
        let is = |at: usize| self.u8(self.base + at) != Some(0);
        if is(MISSION) { Some("in a mission") } else { is(RACE).then_some("in a race") }
    }

    /// What keeps a wish of this kind out by its nature: the own clothes may come back in a mission too.
    fn keeps_out(&self, kind: Kind) -> Option<&'static str> {
        if kind == Kind::Own { None } else { self.busy() }
    }

    /// Why there is to be no dressing now. What cannot be read counts as a reason.
    fn held(&self, kind: Kind) -> Option<&'static str> {
        self.keeps_out(kind).or_else(|| self.stopped()).or_else(|| self.elsewhere()).or_else(|| self.hands.held())
    }

    /// Looks whether the character has something of ours on. (As it was, if it cannot be seen now.)
    fn wears_ours(&self, work: &mut Work, person: &Person, now: Instant) -> bool {
        let Some(ours) = work.ours.iter_mut().find(|ours| ours.character == person.character) else { return false };
        if let Some(worn) = self.worn(person) {
            ours.on = worn.iter().any(|w| ours.all.contains(&w.piece.hash) || ours.all.contains(&w.piece.numbers[0]));
            if ours.on {
                ours.seen = now;
            }
        }
        ours.on
    }

    /// The title's own tag of a piece, or of one it comes from, that says that it is not to be kept (as `+0x3E47B90` looks for it).
    fn is_throwaway(&self, body: usize, piece: u32) -> bool {
        let mut piece = piece;
        for _ in 0..8 {
            let Some(Some(record)) = self.record(PIECES, 0x58, body, piece) else { return false };
            let count = self.u16(record + 0x38).filter(|n| *n <= 256).unwrap_or(0);
            if count > 0 && self.place(record + 0x30).is_some_and(|tags| (0..count).any(|i| self.u32(tags + 0x18 * i) == Some(THROWAWAY))) {
                return true;
            }
            match self.u32(record + 4) {
                Some(from) if from != 0 => piece = from,
                _ => return false,
            }
        }
        false
    }

    /// Whether clothes are on that are neither of ours nor the character's own: a mission has dressed it. (What the title puts on and off by itself does
    /// not count.) None: it cannot be read now.
    fn is_dressed_by_others(&self, work: &Work, person: &Person) -> Option<bool> {
        let all = || {
            let (ours, worn) = (work.ours.iter().find(|ours| ours.character == person.character)?, self.worn(person)?);
            let (body, stored) = (self.of_the_body()?, self.stored(person.character)?);
            let known = |piece: u32| ours.all.contains(&piece) || ours.own.iter().any(|[hash, _]| *hash == piece) || stored.has(piece);
            let known = |w: &Worn| body.contains(&w.class) || known(w.piece.hash) || known(w.piece.numbers[0]);
            Some(worn.iter().all(|w| known(w) || self.is_throwaway(person.body, w.piece.hash)))
        };
        all().map(|known| !known)
    }

    /// Pieces of ours that the title has stored by now.
    fn got_in(ours: &Ours, stored: &Stored) -> Vec<u32> {
        ours.new.iter().copied().filter(|piece| stored.has(*piece)).collect()
    }

    /// Own clothes that are no longer in the stored outfit of the same name. (What is worn may be stored without what the title calls throwaway: then none
    /// of ours is in it, and the own clothes are gone.)
    fn gone(ours: &Ours, stored: &Stored) -> Vec<u32> {
        if stored.worn != ours.stored.0 {
            return Vec::new();
        }
        ours.stored.1.iter().copied().filter(|piece| !stored.own().iter().any(|[hash, _]| hash == piece)).collect()
    }

    /// Of entries the clothes alone, sorted. (The body's own change by themselves: a haircut.)
    fn clothes_of(&self, body: usize, entries: &[[u32; 2]]) -> Option<Vec<[u32; 2]>> {
        let classes = self.of_the_body()?;
        let mut all = Vec::new();
        for entry in entries {
            if !self.class(body, entry[0])?.is_some_and(|class| classes.contains(&class)) {
                all.push(*entry);
            }
        }
        all.sort_unstable();
        Some(all)
    }

    /// The clothes that were the character's own before something of ours was stored in their place, if that still stands there.
    fn old_clothes(&self, work: &Work, person: &Person) -> Option<Vec<[u32; 2]>> {
        // (None: changed in the game's own wardrobe or in a shop, or another save: those are the own clothes now.)
        self.stands_for(&work.mine, person, self.stored(person.character)?.own_place()?).and_then(|mine| self.clothes_of(person.body, &mine.own))
    }

    /// The last that was written down of what is stored there now.
    fn stands_for<'a>(&self, mine: &'a [Mine], person: &Person, place: &Place) -> Option<&'a Mine> {
        mine.iter().rfind(|mine| (mine.character, mine.name) == (person.character, place.name) && self.are_the_same(person.body, &mine.stored, &place.entries))
    }

    /// Whether these are the same clothes. (Their variants aside: nobody knows whether a save and a load leave those.)
    fn are_the_same(&self, body: usize, one: &[[u32; 2]], other: &[[u32; 2]]) -> bool {
        let pieces = |entries: &[[u32; 2]]| {
            let mut all: Vec<u32> = self.clothes_of(body, entries)?.iter().map(|[hash, _]| *hash).collect();
            all.dedup();
            Some(all)
        };
        pieces(one).is_some_and(|one| pieces(other) == Some(one))
    }

    /// What the character wears now goes into its stored outfit, or with `old` those clothes, by the title's own function. Gives what is stored then.
    fn stores(&self, work: &mut Work, person: &Person, old: Option<&[[u32; 2]]>) -> Result<Stored, &'static str> {
        if let Some(why) = self.held(Kind::Whole) {
            return Err(why);
        }
        let before = self.stored(person.character).ok_or("the stored clothes cannot be read")?;
        let place = before.own_place().ok_or("the character has no stored outfit")?;
        let worn = self.worn(person).ok_or("the character cannot be read")?;
        let body = self.of_the_body().ok_or("the classes cannot be read")?;
        let list = self.hands.new_list();
        if list & 0xffff == 0xffff {
            return Err("the title has no list free");
        }
        let done = (|| {
            if !self.hands.open(list) || !self.hands.copy(person.at, list, if old.is_some() { 0 } else { 2 }) {
                return Err("the title does not copy what is worn");
            }
            old.into_iter().flatten().for_each(|entry| _ = self.hands.add(self.named(*entry), list));
            let has = self.entries(list).ok_or("the list cannot be read")?;
            // (All of the body has to be in it, or the title would forget the hair; and every piece of the clothes, but what is throwaway.)
            let is_in = |piece: u32, other: u32| has.iter().any(|[hash, _]| *hash == piece || *hash == other);
            let needs = |w: &&Worn| (old.is_none() || body.contains(&w.class)) && !self.is_throwaway(person.body, w.piece.hash);
            let lost: Vec<u32> = worn.iter().filter(needs).filter(|w| !is_in(w.piece.hash, w.piece.numbers[0])).map(|w| w.piece.hash).collect();
            let gone: Vec<u32> = old.into_iter().flatten().map(|[hash, _]| *hash).filter(|hash| !is_in(*hash, *hash)).collect();
            if !lost.is_empty() || !gone.is_empty() || has.len() > MOST {
                tracing::warn!("dress: not stored: {lost:08x?} of what is worn and {gone:08x?} of the old clothes are not in the list");
                return Err("not all of it can be stored");
            }
            // (Written down before anything changes. What was stored from the list before stands for the same old clothes.)
            if old.is_none() {
                let own = self.stands_for(&work.mine, person, place).map_or_else(|| place.entries.clone(), |mine| mine.own.clone());
                self.writes_down(work, Mine { character: person.character, name: place.name, own, stored: has.clone() })?;
            }
            let taken = self.hands.store(person.character, list, place.name);
            let after = self.stored(person.character).ok_or("the stored clothes cannot be read")?;
            let now = after.places.iter().find(|p| p.name == place.name).map_or(&[][..], |p| &p.entries);
            tracing::info!("dress: stored in the outfit {:08x} (taken: {taken}): {:08x?} in place of {:08x?}", place.name, now, place.entries);
            for change in differences(&before, &after) {
                tracing::info!("dress: changed by that: {change}");
            }
            if !self.are_the_same(person.body, now, &has) {
                if now == place.entries {
                    return Err("the title has not stored it");
                }
                // (It made something else of it: that is what the old clothes are the way back from.)
                tracing::warn!("dress: the title has stored it another way: {has:08x?} was asked for");
                let own = old.map_or_else(|| work.mine.last().map(|mine| mine.own.clone()).unwrap_or_default(), <[_]>::to_vec);
                self.writes_down(work, Mine { character: person.character, name: place.name, own, stored: now.to_vec() })?;
                if old.is_some() {
                    return Err("the title has stored the old clothes another way");
                }
            }
            // (It is the character's own from now on.)
            work.ours.retain(|ours| ours.character != person.character);
            Ok(after)
        })();
        self.hands.free(list);
        done
    }

    /// One more line of whose clothes ours stand for; on the disk before anything else is done.
    fn writes_down(&self, work: &mut Work, one: Mine) -> Result<(), &'static str> {
        let mut mine = work.mine.clone();
        mine.retain(|other| *other != one);
        mine.push(one);
        // (Never the last line that has somebody's old clothes.)
        let stands_later = |i: &usize| mine[i + 1..].iter().any(|later| (later.character, &later.own) == (mine[*i].character, &mine[*i].own));
        if mine.len() > mine::MOST
            && let Some(i) = (0..mine.len()).find(stands_later)
        {
            mine.remove(i);
        }
        if !self.hands.remember(&mine) {
            return Err("the old clothes cannot be written down");
        }
        work.mine = mine;
        Ok(())
    }

    /// Right before the clothes are changed with something of ours seen on: whether what is stored is still to be trusted. (A mission's first script may have
    /// stored the suit a moment ago; taken for the own clothes it would go in without a word.)
    fn is_to_be_trusted(&self, work: &mut Work, character: u32, stored: Option<&Stored>, when: &str) -> bool {
        let Some(ours) = work.ours.iter().find(|ours| ours.character == character && ours.on).filter(|_| !work.changed) else { return !work.changed };
        let Some(stored) = stored else { return true };
        let mut changes: Vec<String> = Self::got_in(ours, stored).iter().map(|piece| format!("piece {piece:08x} of ours is in them")).collect();
        changes.extend(Self::gone(ours, stored).iter().map(|piece| format!("the own piece {piece:08x} is gone from the outfit {:08x}", stored.worn)));
        self.stop_if(work, &changes, when)
    }

    /// The own clothes, when a mission or a race has begun with something of ours on: its script may store what is worn. Once for each beginning, so that
    /// nothing is taken off that a mission puts on later.
    fn by_itself(&self, work: &mut Work, now: Instant) -> Option<Wish> {
        let busy = self.busy().is_some();
        let was_busy = std::mem::replace(&mut work.was_busy, busy);
        for ours in &mut work.ours {
            if !busy || work.changed {
                ours.back = None;
            } else if !was_busy && ours.on {
                ours.back = Some(Back { next: now, tries: 0, stayed: 0 });
            }
        }
        let is_due = |ours: &Ours| ours.back.is_some_and(|back| now >= back.next);
        if !work.ours.iter().any(is_due) {
            return None;
        }
        if self.stopped().is_some() || self.elsewhere().is_some() {
            return None;
        }
        let person = self.person()?;
        // (Somebody else is played: it is his turn when he is. And who cannot be read now is looked at again.)
        let i = work.ours.iter().position(|ours| ours.character == person.character && is_due(ours))?;
        self.worn(&person)?;
        let on = self.wears_ours(work, &person, now);
        let by_others = on && self.is_dressed_by_others(work, &person)?;
        let ours = &mut work.ours[i];
        let back = ours.back.as_mut()?;
        if by_others && back.tries < 3 {
            // (Not over the mission's own clothes; that is for the player to say.)
            self.hands.tell(STUCK);
        }
        if !on || by_others || back.stayed >= 3 {
            ours.back = None;
            return None;
        }
        (back.next, back.tries) = (now + AGAIN, back.tries + 1);
        if back.tries == 3 {
            // (In a car all the time, most likely; it is tried on.)
            self.hands.tell(STUCK);
        }
        Some(Wish { name: BY_ITSELF.to_owned(), pieces: Vec::new(), kind: Kind::Own })
    }

    /// The word by which the title itself tells whether the player plays (`+0x29E10C0`): 1 and 2 are no.
    fn plays(&self) -> Option<u32> {
        let number = self.u32(self.place(self.base + PLAYER)? + 0x9c)?;
        self.u32(self.place(self.part(number, PLAYS)? + 0x1080)? + 0xb8)
    }

    /// The character does something in which clothes are not changed. Read, not asked.
    fn elsewhere(&self) -> Option<&'static str> {
        if !self.plays().is_some_and(|state| !matches!(state, 1 | 2)) {
            return Some("the character is not being played now");
        }
        let number = self.u32(self.place(self.base + PLAYER)? + 0x9c)?;
        let climbs = self.part(number, CLIMBS).is_some_and(|part| self.u8(part + 0xe40).is_none_or(|b| b & 0x20 != 0));
        climbs.then_some("the character is on a ladder")
    }

    /// Nobody plays: a menu, a loading screen, a cutscene.
    fn stopped(&self) -> Option<&'static str> {
        if HELD_UP.into_iter().any(|at| self.u8(self.base + at) != Some(0)) {
            return Some("no game is being played now");
        }
        if [SCENE, SCENE_NEXT].into_iter().any(|at| self.u32(self.base + at) != Some(0)) {
            return Some("a cutscene");
        }
        None
    }

    /// For the log: the cutscene's number, the next one's, and the table.
    fn scene(&self) -> [Option<u64>; 3] {
        [self.u32(self.base + SCENE).map(u64::from), self.u32(self.base + SCENE_NEXT).map(u64::from), self.u64(self.base + SCENE_TABLE)]
    }

    /// `=look`: what would stand against dressing now, as far as it can be READ, if that is something else than before. Nothing is changed, and nothing of
    /// the title's is called, not even its lock. (Run 65: "who is the player", asked here by the script function `+0x22D3120`, makes an
    /// object, and behind the script update a thread may have none of the title's memory for that ([its block]+0x1470 = 0): a crash as soon as the
    /// character could be steered. [`Hands::held`] is for `=wear` alone, and has to be cleared of that before it ever runs.)
    fn looked(&self, before: &mut Option<Seen>) -> Option<Seen> {
        let now = (self.scene(), self.busy().or_else(|| self.stopped()));
        (before.replace(now) != Some(now)).then_some(now)
    }

    /// One turn in a script of the title's. Gives an answer when there is a new one.
    fn turn(&self, work: &mut Work, now: Instant, wish: &mut Option<Wish>) -> Option<Answer> {
        let answer = self.step(work, now, wish);
        if work.step == Step::Idle {
            _ = self.hands.mark(work.ours.iter().any(|ours| ours.on));
        }
        answer
    }

    fn step(&self, work: &mut Work, now: Instant, wish: &mut Option<Wish>) -> Option<Answer> {
        let _held = Held::take(&self.hands, SCRIPTS);
        let refused = |why| Some(Answer::Refused(why));
        match std::mem::replace(&mut work.step, Step::Idle) {
            Step::Idle => {
                if !self.nothing_got_in(work, now) {
                    return refused(CHANGED);
                }
                let wish = match wish.take() {
                    Some(wish) => wish,
                    None => self.by_itself(work, now)?,
                };
                // (The way back stays open, with what is remembered.)
                if work.changed && wish.kind != Kind::Own {
                    return refused(CHANGED);
                }
                if wish.kind == Kind::Own {
                    // (Only what THIS character has on of ours: what the other one wears stays known as ours, and stays on.)
                    let Some(person) = self.person() else { return refused("the character cannot be read") };
                    let has_old = wish.name != BY_ITSELF && self.old_clothes(work, &person).is_some();
                    if !self.wears_ours(work, &person, now) {
                        match self.busy().filter(|_| has_old) {
                            Some(why) => return refused(why),
                            None if !has_old => return Some(Answer::Own),
                            None => {}
                        }
                    }
                }
                if wish.kind != Kind::Own && !(1..=MOST).contains(&wish.pieces.len()) {
                    return refused("no pieces to put on");
                }
                if let Some(why) = self.keeps_out(wish.kind) {
                    return refused(why);
                }
                // (From the next turn on the title itself is asked, and what runs then may be what a crash is about.)
                if !self.hands.mark(true) {
                    return refused(NO_CATCH);
                }
                work.step = Step::Still { wish, began: now, seen: None };
                None
            }
            Step::Still { wish, began, seen } => {
                let late = now.duration_since(began) > PATIENCE;
                // (A menu may be closing, the character getting out of a car: it has the wish's time for that.)
                if let Some(why) = self.held(wish.kind) {
                    if late || self.keeps_out(wish.kind).is_some() {
                        return refused(why);
                    }
                    work.step = Step::Still { wish, began, seen: None };
                    return None;
                }
                let Some((person, worn)) = self.person().and_then(|p| Some((p, self.worn(&p)?))) else { return refused("the character cannot be read") };
                let since = seen.filter(|(_, p, w)| (p, w) == (&person, &worn)).map_or(now, |(since, ..)| since);
                if now.duration_since(since) >= STILL {
                    let is_on = self.wears_ours(work, &person, now);
                    let stored = if is_on { self.stored(person.character) } else { None };
                    if is_on && !self.is_to_be_trusted(work, person.character, stored.as_ref(), "before it was dressed again") && wish.kind != Kind::Own {
                        return refused(CHANGED);
                    }
                    // (Of an earlier time, if nothing of ours is on any more: then what is worn now are the own clothes.)
                    let own = if is_on { work.ours.iter().find(|ours| ours.character == person.character).map(|ours| ours.own.clone()) } else { None };
                    // (The player's own word brings the clothes from before anything of ours was stored; in a mission only what is stored.)
                    let old = if wish.kind == Kind::Own && wish.name != BY_ITSELF && self.busy().is_none() { self.old_clothes(work, &person) } else { None };
                    let is_old = old.is_some();
                    // (With something throwaway of ours still on the title would store the rest without it.)
                    let mine = work.ours.iter().find(|ours| ours.character == person.character).filter(|_| is_on && wish.kind == Kind::Over);
                    let sheds = mine.is_some_and(|ours| worn.iter().any(|w| ours.all.contains(&w.piece.hash) && self.is_throwaway(person.body, w.piece.hash)));
                    match self.prepare(wish, person, &worn, old.or(own), work.changed || is_old).map(|(going, list, key)| (Going { old: is_old, storable: going.storable && !sheds, ..going }, list, key)) {
                        Ok((going, list, key)) => work.step = Step::Loading { going, list, key, began },
                        Err(why) => return refused(why),
                    }
                } else if late {
                    return refused("the clothes keep changing");
                } else {
                    work.step = Step::Still { wish, began, seen: Some((since, person, worn)) };
                }
                None
            }
            Step::Loading { going, list, key, began } => {
                let give_up = |why| {
                    self.hands.free(list);
                    refused(why)
                };
                if self.person() != Some(going.person) {
                    return give_up("the character went away");
                }
                if let Some(why) = self.held(going.wish.kind).or_else(|| self.is_by_hand(&going.person)) {
                    return give_up(why);
                }
                if now.duration_since(began) > PATIENCE {
                    return give_up("the pieces did not load in time");
                }
                // (The list holds what stays of what was worn THEN.)
                if self.worn(&going.person).as_ref() != Some(&going.worn) {
                    return give_up("the clothes changed while the new ones loaded");
                }
                let waits = !self.hands.is_there(&key);
                // (Taken again: an outfit may have been stored while it loaded, and that is not our doing.)
                let before = if waits { Some(Stored::default()) } else { self.stored(going.person.character) };
                let Some(before) = before else { return give_up("the stored clothes cannot be read") };
                // (The way back goes on: what it puts on was read before that.)
                if !waits && !self.is_to_be_trusted(work, going.person.character, Some(&before), "while the clothes loaded") && going.wish.kind != Kind::Own {
                    return give_up(CHANGED);
                }
                if waits || !self.hands.put_on(going.person.at, &key) {
                    work.step = Step::Loading { going, list, key, began };
                    return None;
                }
                self.hands.free(list);
                let going = Going { before, ..going };
                tracing::info!("dress: \"{}\" is put on after {} ms, {} pieces to be seen", going.wish.name, now.duration_since(began).as_millis(), going.goal.len());
                let character = going.person.character;
                let look = now + LAST_LOOK + EVERY;
                let old = work.ours.iter().position(|ours| ours.character == character).map(|i| work.ours.swap_remove(i));
                let mut says = None;
                if going.wish.kind == Kind::Own {
                    // (Whether all of ours came off is seen at the first look; until then it is on.)
                    work.ours.extend(old.map(|ours| Ours { look, ..ours }));
                } else {
                    let (old_new, old_all, was_on) = old.map(|ours| (ours.new, ours.all, ours.on)).unwrap_or_default();
                    let with = |old: Vec<u32>, is_new: &dyn Fn(u32) -> bool| {
                        let mut all = old;
                        for piece in going.goal.iter().copied().filter(|piece| is_new(*piece)) {
                            if !all.contains(&piece) {
                                all.push(piece);
                            }
                        }
                        all
                    };
                    let new = with(old_new, &|piece| !going.before.has(piece));
                    let foreign = |piece: u32| !going.own.iter().any(|[hash, _]| *hash == piece);
                    let kept = |piece: u32| !self.is_throwaway(going.person.body, piece);
                    let some = going.goal.iter().any(|piece| foreign(*piece) && kept(*piece));
                    let all = with(old_all, &|piece| foreign(piece) && if some { kept(piece) } else { going.displaces });
                    // (Clothes only: a new haircut is no loss.)
                    let body = self.of_the_body();
                    let is_clothing = |piece: u32| body.as_ref().is_some_and(|body| !self.class(going.person.body, piece).flatten().is_some_and(|class| body.contains(&class)));
                    let stored = (going.before.worn, going.before.own().iter().map(|[hash, _]| *hash).filter(|hash| is_clothing(*hash)).collect());
                    let on = !all.is_empty();
                    work.ours.push(Ours { character, new, all, on, seen: now, own: going.own.clone(), stored, gone: 0, back: None, look });
                    // (What is to be stored says so when it is.)
                    says = match (self.hands.keeps(), going.storable) {
                        (true, true) => None,
                        (true, false) => Some(ON_ONLY),
                        _ => Some(ON_NOW),
                    }
                    .filter(|_| on && !was_on);
                }
                // (After it is known what is on, for the way back.)
                if !self.is_as_before(work, &going, "right after") {
                    return refused(CHANGED);
                }
                if let Some(text) = says {
                    self.hands.tell(text);
                }
                work.step = Step::Looking { going, since: now, looked: false };
                None
            }
            Step::Looking { going, since, looked } => {
                let passed = now.duration_since(since);
                if passed < if looked { LAST_LOOK } else { FIRST_LOOK } {
                    work.step = Step::Looking { going, since, looked };
                    return None;
                }
                if going.stored || going.old {
                    // (Our own doing, and what the title makes of it.)
                    let changes = self.stored(going.person.character).map(|now| differences(&going.before, &now)).unwrap_or_default();
                    changes.iter().for_each(|change| tracing::info!("dress: the stored clothes since: {change}"));
                } else if !self.is_as_before(work, &going, if looked { "after 5 s" } else { "after 1 s" }) {
                    return refused(CHANGED);
                }
                let seen = self.person().filter(|p| *p == going.person).and_then(|p| self.worn(&p));
                let is_seen = seen.is_some();
                let on = seen.unwrap_or_default();
                let missing: Vec<u32> = going.goal.iter().copied().filter(|goal| !on.iter().any(|w| w.piece.hash == *goal || w.piece.numbers[0] == *goal)).collect();
                if !missing.is_empty() {
                    tracing::warn!("dress: {} s later {} of {} pieces are not on: {missing:08x?}", passed.as_secs(), missing.len(), going.goal.len());
                }
                let answer = if going.wish.kind == Kind::Own {
                    let has = |piece: u32| on.iter().any(|w| w.piece.hash == piece || w.piece.numbers[0] == piece);
                    let mine = work.ours.iter_mut().find(|ours| ours.character == going.person.character);
                    // (A character that cannot be seen now is taken for one that still has it on: it can be tried again.)
                    let still = mine.is_some_and(|ours| {
                        ours.on = !is_seen || ours.all.iter().any(|piece| !going.goal.contains(piece) && has(*piece));
                        if ours.on {
                            ours.seen = now;
                        } else {
                            // (What the character owned before is its own again; what it did not own and has stored now is another matter: [`Title::got_in`].)
                            ours.all.retain(|piece| !going.goal.contains(piece) || ours.new.contains(piece));
                        }
                        match &mut ours.back {
                            Some(back) if ours.on && !looked => back.stayed += 1,
                            back if !ours.on => *back = None,
                            _ => {}
                        }
                        ours.on
                    });
                    if going.wish.name == BY_ITSELF && !looked && !still {
                        self.hands.tell(BACK);
                    }
                    if still { Answer::Refused(STILL_ON) } else { Answer::Own }
                } else if missing.is_empty() {
                    Answer::Worn
                } else {
                    Answer::Refused("the title did not leave all pieces on")
                };
                let (mut going, mut answer) = (going, answer);
                let does = match answer {
                    _ if going.stored || work.changed && !going.old => None,
                    Answer::Own if going.old => Some((Some(going.own.clone()), GIVEN_BACK)),
                    Answer::Worn if self.hands.keeps() && going.storable => Some((None, KEPT)),
                    _ => None,
                };
                if let Some((old, says)) = does {
                    match self.stores(work, &going.person, old.as_deref()) {
                        Ok(after) => {
                            (going.before, going.stored) = (after, true);
                            self.hands.tell(says);
                        }
                        Err(why) => {
                            tracing::warn!("dress: \"{}\" is on, and not stored: {why}{}", going.wish.name, if looked { "" } else { "; once more in a few seconds" });
                            if going.old {
                                answer = Answer::Refused(NOT_GIVEN_BACK);
                            } else if looked {
                                self.hands.tell(ON_NOW);
                            }
                        }
                    }
                }
                if !looked {
                    work.step = Step::Looking { going, since, looked: true };
                }
                Some(answer)
            }
        }
    }

    /// Builds the list and asks for its files. Whatever goes wrong: the list is freed and nothing was changed on the person.
    /// `own`: the clothes worn before ours, if something of ours is on.
    fn prepare(&self, wish: Wish, person: Person, worn: &[Worn], own: Option<Vec<[u32; 2]>>, changed: bool) -> Result<(Going, u32, [u32; 3]), &'static str> {
        if let Some(why) = self.is_by_hand(&person) {
            return Err(why);
        }
        let before = self.stored(person.character).ok_or("the stored clothes cannot be read")?;
        // (In ordinary play both name the same outfit: all looks of the runs.)
        if before.over != 0 && before.over != before.worn {
            tracing::info!("dress: the outfit {:08x} is put over {:08x}", before.over, before.worn);
            return Err("the title has put an outfit over the clothes");
        }
        let body = self.of_the_body().ok_or("the classes cannot be read")?;
        // Clothes only: the character keeps its own body.
        let clothes = |entries: &[[u32; 2]]| {
            let mut all: Vec<[u32; 2]> = Vec::new();
            for entry in entries {
                let Some(pieces) = self.spread(person.body, *entry, KITS_DEEP) else {
                    tracing::info!("dress: no record of {:08x} for body {}", entry[0], person.body);
                    return Err("a piece does not fit this character");
                };
                all.extend(pieces.into_iter().filter(|(_, class)| !body.contains(class)).map(|(piece, _)| piece));
            }
            Ok(all)
        };
        // The way back is looked at first: the clothes the title has stored, else (it may keep them another way) those worn before anything of ours.
        let own = own.unwrap_or_else(|| worn.iter().filter(|w| !body.contains(&w.class)).map(|w| w.piece.entry()).collect());
        let stored = clothes(before.own()).unwrap_or_default();
        if stored.is_empty() {
            tracing::info!("dress: the outfit {:08x} has no clothes stored; the {} worn before are remembered", before.worn, own.len());
        }
        let not_stored: Vec<u32> = own.iter().map(|[hash, _]| *hash).filter(|hash| !stored.iter().any(|[s, _]| s == hash)).collect();
        if !stored.is_empty() && !not_stored.is_empty() {
            tracing::info!("dress: worn before and not in the stored outfit {:08x}, so they will not come back with it: {not_stored:08x?}", before.worn);
        }
        // (What is stored is not to be trusted any more once it changed with something of ours on.)
        let back = if stored.is_empty() || changed { own.clone() } else { stored };
        if back.is_empty() {
            return Err("there are no own clothes that could come back");
        }
        let wanted = match wish.kind {
            Kind::Own => back,
            _ => clothes(&wish.pieces.iter().map(Piece::entry).collect::<Vec<_>>())?,
        };
        if wanted.is_empty() || wanted.len() > MOST {
            return Err("there are no clothes in it");
        }
        let list = self.hands.new_list();
        if list & 0xffff == 0xffff {
            return Err("the title has no list free");
        }
        let done = self.fill(&wish, &person, worn, &body, &wanted, list).and_then(|()| {
            let has = self.entries(list).ok_or("the list cannot be read")?;
            let (goal, lost): (Vec<u32>, Vec<u32>) = wanted.iter().map(|[hash, _]| *hash).partition(|hash| has.iter().any(|[h, _]| h == hash));
            if !lost.is_empty() {
                tracing::warn!("dress: the title's clean-up left {} pieces, without {lost:08x?}", has.len());
            }
            // (Of a whole outfit it takes out what another piece of it hides, as it does for its own.)
            let too_many = if wish.kind == Kind::Over { !lost.is_empty() } else { lost.len() > goal.len() };
            if goal.is_empty() || too_many || has.len() > MOST {
                return Err("the pieces do not go together");
            }
            if !self.hands.ask(list) {
                return Err("the title does not take the request");
            }
            let key = self.hands.key(list);
            if key[0] == 0 {
                return Err("the request has no key");
            }
            tracing::info!("dress: \"{}\" ({:?}): {} pieces, {} of them wished for, list {list:08x}, key {key:08x?}", wish.name, wish.kind, has.len(), goal.len());
            let displaces = own.iter().any(|[hash, _]| !has.iter().any(|[h, _]| h == hash));
            let storable = !goal.iter().any(|piece| self.is_throwaway(person.body, *piece));
            Ok((goal, key, displaces, storable))
        });
        match done {
            Ok((goal, key, displaces, storable)) => {
                Ok((Going { wish, person, goal, before, worn: worn.to_vec(), own, displaces, storable, stored: false, old: false }, list, key))
            }
            Err(why) => {
                self.hands.free(list);
                Err(why)
            }
        }
    }

    /// An entry with its variant named: the title takes none without.
    fn named(&self, [hash, variant]: [u32; 2]) -> [u32; 2] {
        [hash, if variant == 0 { self.hands.usual(hash) } else { variant }]
    }

    fn fill(&self, wish: &Wish, person: &Person, worn: &[Worn], body: &[u32], wanted: &[[u32; 2]], list: u32) -> Result<(), &'static str> {
        let over = wish.kind == Kind::Over;
        if !self.hands.open(list) || !self.hands.copy(person.at, list, if over { 2 } else { 0 }) {
            return Err("the title does not copy what is worn");
        }
        if over {
            // (The title leaves out what it calls throwaway; a mission suit may be that.)
            let has = self.entries(list).ok_or("the list cannot be read")?;
            for entry in worn.iter().filter(|w| !body.contains(&w.class)).map(|w| w.piece.entry()).filter(|e| !has.iter().any(|h| h[0] == e[0])) {
                if !self.hands.add(self.named(entry), list) {
                    tracing::warn!("dress: {:08x}, which is worn, does not go into the list and comes off", entry[0]);
                }
            }
        }
        for &piece in wanted {
            let entry = self.named(piece);
            if over {
                self.hands.fit(list, person.at, Some(entry));
            } else {
                self.hands.add(entry, list);
            }
        }
        self.hands.fit(list, person.at, None);
        Ok(())
    }

    fn is_by_hand(&self, person: &Person) -> Option<&'static str> {
        match self.by_hand(person) {
            None => Some("the pieces put on by hand cannot be read"),
            Some(states) if states.iter().any(|state| *state != 0) => {
                tracing::info!("dress: pieces put on by hand, their states {states:?}");
                Some("a mask, hat or the like was put on by hand: take it off first")
            }
            Some(_) => None,
        }
    }

    /// Whether the stored outfits are still those from before; if not, that was the last wish.
    fn is_as_before(&self, work: &mut Work, going: &Going, when: &str) -> bool {
        let changes = match self.stored(going.person.character) {
            Some(now) => differences(&going.before, &now),
            None => vec!["they cannot be read any more".to_owned()],
        };
        self.stop_if(work, &changes, when)
    }

    fn stop_if(&self, work: &mut Work, changes: &[String], when: &str) -> bool {
        for change in changes {
            tracing::error!("dress: THE STORED CLOTHES CHANGED {when}: {change}");
        }
        if !changes.is_empty() {
            tracing::error!("dress: nothing was put back and only the own clothes can still be put on; do not save, load a save from before instead");
            if !std::mem::replace(&mut work.changed, true) {
                self.hands.tell(GOT_IN);
            }
        }
        changes.is_empty()
    }

    /// Every so often from the first of ours on.
    fn nothing_got_in(&self, work: &mut Work, now: Instant) -> bool {
        let Some(i) = work.ours.iter().position(|ours| now >= ours.look) else { return true };
        let character = work.ours[i].character;
        work.ours[i].look = now + EVERY;
        let was_on = work.ours[i].on;
        if let Some(person) = self.person().filter(|p| p.character == character)
            && self.wears_ours(work, &person, now)
            && !was_on
        {
            // (A mission's end has brought it back.)
            tracing::info!("dress: something of ours is on again, and not by us");
            self.hands.tell(ON_NOW);
        }
        if work.changed {
            return true;
        }
        // (During a load they may not be there.)
        let Some(stored) = self.stored(character) else { return true };
        let ours = &mut work.ours[i];
        let got_in = Self::got_in(ours, &stored);
        if !got_in.is_empty() && !ours.on && now >= ours.seen + LONG_OFF {
            // (Bought, most likely. It is the character's own from now on.)
            tracing::warn!("dress: the stored clothes have what was once on from the list, and it is not on now: {got_in:08x?}; bought?");
            ours.new.retain(|piece| !got_in.contains(piece));
            ours.all.retain(|piece| !got_in.contains(piece));
            return true;
        }
        let mut got_in: Vec<String> = got_in.iter().map(|piece| format!("piece {piece:08x} of ours is in them")).collect();
        // (Only with ours seen on at this very look, and twice in a row: a save that was just loaded may have other clothes.)
        let gone = if ours.seen == now { Self::gone(ours, &stored) } else { Vec::new() };
        ours.gone = if gone.is_empty() { 0 } else { ours.gone + 1 };
        if ours.gone >= 2 {
            got_in.extend(gone.iter().map(|piece| format!("the own piece {piece:08x} is gone from the outfit {:08x}", stored.worn)));
        }
        self.stop_if(work, &got_in, "while ours were on")
    }
}

/// Kits in kits: so deep.
const KITS_DEEP: u32 = 3;

fn since(at: Instant) -> u64 {
    at.saturating_duration_since(began()).as_millis() as u64
}

/// Something of an earlier wish is under way.
fn at_work() -> bool {
    WORK.try_lock().map_or(true, |work| work.step != Step::Idle)
}

fn came_by() -> String {
    let [a, b, without] = [&CAME[0], &CAME[1], &WITHOUT].map(|n| n.load(Ordering::Relaxed));
    format!("scripts came by {a} and {b} times in {} s, {without} times without a script's memory", began().elapsed().as_secs())
}

/// Whether a script of the title's runs on this thread and has its memory.
fn in_a_script() -> bool {
    let block = crate::engine::thread_block();
    // SAFETY: the title's own block of this thread, which is far longer than that.
    let word = |at: usize| unsafe { ((block + at) as *const usize).read() };
    block != 0 && word(SCRIPT_MEMORY) != 0 && word(SCRIPT) != 0
}

/// Before the call at a place of [`BY_SCRIPTS`]. The registers stay as they are.
unsafe extern "C" fn by_a_script<const WHICH: usize>(_: *mut Regs) {
    // (What holds a lock of the title's gives it back on the way out.)
    if std::panic::catch_unwind(comes_by::<WHICH>).is_err() {
        *lock(&WHY_OFF) = OUR_FAULT;
        ON.store(false, Ordering::Release);
        tracing::error!("dress: off for this session: a fault of our own, see above");
    }
}

fn comes_by<const WHICH: usize>() {
    let times = CAME[WHICH].fetch_add(1, Ordering::Relaxed) + 1;
    // (So that the log says how often they come: the 1st, 100th, 10000th and 1000000th time.)
    if matches!(times, 1 | 100 | 10_000 | 1_000_000) {
        tracing::info!("dress: place {WHICH}, time {times}, {} a script's memory; {}", if in_a_script() { "with" } else { "without" }, came_by());
    }
    if !ON.load(Ordering::Acquire) || (!WAITS.load(Ordering::Acquire) && NEXT.load(Ordering::Acquire) == u64::MAX) {
        return;
    }
    if !in_a_script() {
        WITHOUT.fetch_add(1, Ordering::Relaxed);
        return;
    }
    turn();
}

/// A turn, if there is something to do.
fn turn() {
    let now = Instant::now();
    if !WAITS.load(Ordering::Acquire) && since(now) < NEXT.load(Ordering::Acquire) {
        return;
    }
    // (Another thread is at it, or this one: our own questions come by here too.)
    let Ok(mut work) = WORK.try_lock() else { return };
    // A wish is taken when the one before is done with, its last look too.
    let mut wish = None;
    if work.step == Step::Idle {
        let mut waiting = lock(&WISH);
        wish = waiting.take().map(|(wish, _)| wish);
        WAITS.store(false, Ordering::Release);
    }
    let title = Title { base: BASE.load(Ordering::Acquire), hands: Real { base: BASE.load(Ordering::Acquire) } };
    if let Some(answer) = title.turn(&mut work, now, &mut wish) {
        if let Answer::Refused(why) = answer {
            tracing::warn!("dress: refused: {why} (cutscene {:x?}, plays {:x?}; {})", title.scene(), title.plays(), came_by());
        }
        // (A newer wish still waits: its answer comes later.)
        let waiting = lock(&WISH);
        if waiting.is_none() {
            *lock(&ANSWER) = answer;
        }
    }
    let next = match &work.step {
        Step::Idle => {
            let look = work.ours.iter().map(|ours| since(ours.look)).min().unwrap_or(u64::MAX);
            if work.ours.iter().any(|ours| ours.on) { look.min(since(now + ASKS)) } else { look }
        }
        Step::Looking { .. } => since(now) + 100,
        _ => since(now) + 10,
    };
    NEXT.store(next, Ordering::Release);
}

/// The turn with `=look`: four times a second, and a line only when something is different (at most [`LINES`]).
fn look() {
    static LAST: Mutex<(Option<Seen>, u64, u32)> = Mutex::new((None, 0, 0));
    let now = began().elapsed().as_millis() as u64;
    let Ok(mut last) = LAST.try_lock() else { return };
    let (seen, next, lines) = &mut *last;
    if now < *next || *lines >= LINES {
        return;
    }
    *next = now + 250;
    let title = Title { base: BASE.load(Ordering::Acquire), hands: Real { base: BASE.load(Ordering::Acquire) } };
    if let Some((scene, why)) = title.looked(seen) {
        *lines += 1;
        tracing::info!("dress: looking only: {} (cutscene {scene:x?})", why.unwrap_or("nothing that can be read stands against dressing"));
    }
}

const LINES: u32 = 400;

/// Why this is no moment for a list over the picture: nobody plays now. (None too while we do not look at the title at all.)
pub(crate) fn not_now() -> Option<&'static str> {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 { None } else { Title { base, hands: Real { base } }.stopped() }
}

/// The catch's two files: something of ours is on, or was when a run ended badly.
const MARK: &str = "outfits-wear-on.txt";
const NO_MORE: &str = "outfits-wear-off.txt";

/// Whether clothes may be put on, by what earlier runs left in the folder.
fn may_wear(folder: &Path) -> bool {
    let (mark, no_more) = (folder.join(MARK), folder.join(NO_MORE));
    if mark.exists() {
        // (Nobody took it away: that run ended while something of ours was on, and not well.)
        if let Err(e) = std::fs::rename(&mark, &no_more) {
            tracing::warn!("dress: the catch ({}): {e}", mark.display());
            return false;
        }
    }
    !no_more.exists()
}

/// Before any of the title's threads run, after [`scripthook::install`]. `home` holds `settings.ini`.
pub(crate) fn start(base: usize, home: Option<&Path>) {
    let wanted = std::env::var("LARP_X_OUTFITS").unwrap_or_default();
    let mut wear = wanted.trim() == "wear";
    if !wear && wanted.trim() != "look" {
        return;
    }
    if wear {
        let folder = std::env::var_os("LARP_X_OUTFITS_CATCH").map(PathBuf::from).filter(|f| f.is_dir()).or_else(|| home.map(Path::to_owned));
        wear = folder.as_deref().is_some_and(may_wear);
        match folder {
            Some(folder) if wear => _ = CATCH.set(folder),
            Some(folder) => {
                *lock(&WHY_OFF) = BAD_END;
                tracing::warn!("dress: no clothes are put on: a run ended badly with some on ({}); delete that file to try again", folder.join(NO_MORE).display());
            }
            None => tracing::warn!("dress: no clothes are put on: there is no folder for the catch"),
        }
    }
    began();
    let why = std::mem::replace(&mut *lock(&WHY_OFF), NOT_KNOWN);
    if !(Title { base, hands: Real { base } }).is_known() {
        return tracing::warn!("dress: off, the title is not as it is known");
    }
    if !scripthook::check(&NATIVES) {
        return tracing::warn!("dress: off, the script update is not hooked or a script function is not where it should be");
    }
    BASE.store(base, Ordering::Release);
    if wear && let Some(home) = home {
        let file = home.join(mine::FILE);
        // (One that cannot be read is left alone, and then nothing is stored.)
        if let Some(mine) = mine::read(&file) {
            tracing::info!("dress: {} lines of old clothes in {}", mine.len(), file.display());
            lock(&WORK).mine = mine;
            _ = MINE.set(file);
        }
        KEEPS.store(std::env::var("LARP_X_OUTFITS_KEEP").is_ok_and(|v| v.trim() == "1"), Ordering::Release);
    }
    if !wear {
        *lock(&WHY_OFF) = why;
        scripthook::each_update(look);
        return tracing::info!("dress: looking only, no wish is taken");
    }
    // SAFETY: calls of the title's own code, which was compared above and is compared by `redirect_call`; none of its threads run yet. Ours keeps to the
    // registers given, and changes none.
    let put = |which: usize, before| unsafe { redirect_call(base + BY_SCRIPTS[which].0, base + BY_SCRIPTS[which].1, before) };
    let put = [put(0, by_a_script::<0>), put(1, by_a_script::<1>)];
    for (which, e) in put.iter().enumerate().filter_map(|(i, done)| Some((i, done.as_ref().err()?))) {
        tracing::warn!("dress: scripts are not met at +{:#x}: {e}", BY_SCRIPTS[which].0);
    }
    if put.iter().all(Result::is_err) {
        return tracing::warn!("dress: off, there is no place in the scripts");
    }
    ON.store(true, Ordering::Release);
    tracing::info!("dress: on; a wish is taken outside of missions, on foot{}", if KEEPS.load(Ordering::Acquire) { "; what is put on is stored as the own clothes" } else { "" });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;

    const BASE: usize = 0x1_4000_0000;
    const HERO: u32 = 0xc0de;
    const SKIN: u32 = 0x101;
    const SHIRT: u32 = 0x202;
    const GLOVES: u32 = 0x303;
    const LEATHER: u32 = 0x304;
    const SUIT: u32 = 0x505;
    const STRANGE: u32 = 0x606;
    /// Kits: a suit with gloves and a head, and one that holds that kit and a shirt.
    const KIT: u32 = 0x707;
    const KIT_OF_KITS: u32 = 0x708;
    const BODY: u32 = 1;
    const TORSO: u32 = 2;
    const HANDS: u32 = 3;
    const ALL: u32 = 4;
    const USUAL_ONE: u32 = 0x44e2_1c90;
    /// The slot of the title's list "what is worn", and of ours.
    const THEIRS: usize = 1;
    const OUR: usize = 3;

    /// A made-up title: bytes by their address, and somebody who does what the title's functions do, as far as it was read.
    #[derive(Default)]
    struct Made {
        bytes: RefCell<HashMap<usize, u8>>,
        held: Cell<Option<&'static str>>,
        /// How often something of the title's was called, a lock too.
        asked: Cell<u32>,
        locks: RefCell<Vec<usize>>,
        /// Lists that were made and not freed; whether the files are there; the pieces the title refuses to leave together.
        open: Cell<i32>,
        there: Cell<bool>,
        spoils: Cell<bool>,
        /// Dressing writes into the stored outfit, which it must not.
        harms: Cell<bool>,
        put_on: Cell<u32>,
        used: RefCell<Vec<u32>>,
        marked: Cell<bool>,
        /// The folder of the catch cannot be written to; what the screen said; and what is put on does not come off again.
        no_catch: Cell<bool>,
        said: RefCell<Vec<&'static str>>,
        sticks: Cell<bool>,
        /// What is put on is stored (the suit is not throwaway then); the title does not take it; what was written down, and that it cannot be.
        keeps: Cell<bool>,
        stubborn: Cell<bool>,
        written: RefCell<Vec<Mine>>,
        no_pen: Cell<bool>,
    }

    impl Made {
        fn put(&self, at: usize, bytes: &[u8]) {
            self.bytes.borrow_mut().extend(bytes.iter().enumerate().map(|(i, b)| (at + i, *b)));
        }

        fn n(&self, at: usize, n: u32) {
            self.put(at, &n.to_le_bytes());
        }

        fn p(&self, at: usize, to: usize) {
            self.put(at, &to.to_le_bytes());
        }

        fn list(&self, slot: usize, entries: &[[u32; 2]]) -> u32 {
            let at = BASE + LISTS + 0x80 * slot;
            self.put(at + 0x78, &7u16.to_le_bytes());
            self.n(at + 0x4c, entries.len() as u32);
            self.p(at + 0x50, 0x60_0000 + 0x1000 * slot);
            entries.iter().enumerate().for_each(|(i, [h, v])| {
                self.n(0x60_0000 + 0x1000 * slot + 8 * i, *h);
                self.n(0x60_0004 + 0x1000 * slot + 8 * i, *v);
            });
            7 << 16 | slot as u32
        }

        fn class_of(piece: u32) -> Option<u32> {
            [(SKIN, BODY), (SHIRT, TORSO), (GLOVES, HANDS), (LEATHER, HANDS), (SUIT, ALL)].iter().find(|(p, _)| *p == piece).map(|(_, c)| *c)
        }

        fn wears(&self, entries: &[[u32; 2]]) {
            self.n(0x50_0000 + 0x160, entries.len() as u32);
            for (i, [hash, variant]) in entries.iter().enumerate() {
                let (chunk, what, beside) = (0x51_0000 + 0x1000 * (i / 3), 0x52_0000 + 0x100 * i, 0x53_0000 + 0x100 * i);
                self.p(0x50_0000 + 0x168 + 8 * (i / 3), chunk);
                self.p(chunk + 0x28 * (i % 3), what);
                self.p(chunk + 0x28 * (i % 3) + 8, beside);
                self.n(what + 0x50, *hash);
                self.n(what + 0x54, Self::class_of(*hash).unwrap());
                self.put(beside, &[0; 0x14]);
                self.n(beside, *hash);
                self.n(beside + 4, *variant);
            }
        }

        fn by_hand(&self, states: &[u8]) {
            self.n(0x4e_0000 + 0x174, states.len() as u32);
            states.iter().enumerate().for_each(|(i, s)| self.put(0x4e_0178 + 0x38 * i + 0x1c, &[*s]));
        }

        /// The player: person number 2, wears a shirt and gloves, and that is stored too.
        fn whole() -> Title<Made> {
            let made = Made::default();
            for (at, code) in CODE {
                made.put(BASE + at, &code.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect::<Vec<_>>());
            }
            made.put(BASE + ENTER, &ENTER_CODE);
            made.p(BASE + PLAYER, 0x40_0000);
            made.n(0x40_0000 + 0x9c, 0x6_0002);
            made.p(0x40_0000 + 0x20, 0x41_0000);
            made.n(0x41_0000 + 0x264, 0xf6a7_0676);
            made.n(BASE + KINDS, 0x40);
            made.p(BASE + NUMBERS, 0x42_0000);
            made.p(BASE + PLACES, 0x43_0000);
            for (kind, first) in [(CLOTHES, 0x50_0000), (CHARACTER, 0x44_0000), (BY_HAND, 0x4e_0000), (CLIMBS, 0x4c_0000), (PLAYS, 0x4d_0000)] {
                made.put(0x42_0000 + 2 * (2 * 0x40 + kind), &0u16.to_le_bytes());
                made.p(0x43_0000 + 16 * kind, first);
                made.p(0x43_0000 + 16 * kind + 8, 0x1000);
            }
            made.p(0x44_0000 + 0x58, 0x45_0000);
            made.n(0x45_0000, HERO);
            made.put(0x4c_0000 + 0xe40, &[0]);
            made.p(0x4d_0000 + 0x1080, 0x4d_2000);
            made.n(0x4d_2000 + 0xb8, 0);
            // The table of pieces: one group; and the classes.
            made.p(BASE + PIECES, 0x47_0000);
            made.p(0x47_0000 + 0x10, 0x48_0000);
            made.n(0x47_0000 + 0x18, 1);
            made.p(0x47_0000 + 0x20, 0x49_0000);
            made.put(0x47_0000 + 0x28, &[1]);
            made.put(0x49_0000, &[0x80; 16]);
            for (i, piece) in [SKIN, SHIRT, GLOVES, LEATHER, SUIT].into_iter().enumerate() {
                made.put(0x49_0000 + i, &[(piece & 0x7f) as u8]);
                made.n(0x49_0010 + 12 * i, piece);
                made.n(0x49_0014 + 12 * i, i as u32);
                made.n(0x48_0000 + 0x58 * i + 0x18, Self::class_of(piece).unwrap());
            }
            // The kits: the same kind of table.
            made.p(BASE + KITS, 0x47_1000);
            made.p(0x47_1000 + 0x10, 0x48_1000);
            made.n(0x47_1000 + 0x18, 1);
            made.p(0x47_1000 + 0x20, 0x49_1000);
            made.put(0x47_1000 + 0x28, &[1]);
            made.put(0x49_1000, &[0x80; 16]);
            for (i, (kit, pieces)) in [(KIT, vec![[SUIT, 0], [LEATHER, 0x33], [SKIN, 9]]), (KIT_OF_KITS, vec![[KIT, 0], [SHIRT, 0x44], [LEATHER, 1]])].into_iter().enumerate() {
                made.put(0x49_1000 + i, &[(kit & 0x7f) as u8]);
                made.n(0x49_1010 + 12 * i, kit);
                made.n(0x49_1014 + 12 * i, i as u32);
                made.n(0x48_1000 + 0x50 * i + 0x3c, pieces.len() as u32);
                made.p(0x48_1000 + 0x50 * i + 0x40, 0x48_2000 + 0x100 * i);
                pieces.iter().flatten().enumerate().for_each(|(k, n)| made.n(0x48_2000 + 0x100 * i + 4 * k, *n));
            }
            made.p(BASE + CLASSES, 0x4a_0000);
            made.put(BASE + CLASS_COUNT, &4u16.to_le_bytes());
            made.put(0x4a_0000, &[0; 4 * 0x28]);
            for (i, class) in [BODY, TORSO, HANDS, ALL].into_iter().enumerate() {
                made.n(0x4a_0000 + 0x28 * i, class);
                made.put(0x4a_0000 + 0x28 * i + 0x20, &[u8::from(class == BODY)]);
            }
            // Two rows of stored outfits, the second is the player's, with two outfits.
            made.n(BASE + LIST_COUNT, 8);
            let theirs = made.list(THEIRS, &[[SHIRT, 5], [GLOVES, 6]]);
            made.p(BASE + ROWS, 0x46_0000);
            made.put(BASE + ROW_COUNT, &2u16.to_le_bytes());
            made.n(0x46_0000, 0xabc);
            let row = 0x46_0000 + ROW;
            made.n(row, HERO);
            made.p(row + 0x10, 0x4b_0000);
            made.put(row + 0x18, &2u16.to_le_bytes());
            made.n(row + 0x20, WORN);
            made.n(row + 0x24, 0);
            for (i, (name, list)) in [(0x11, 0xffff), (WORN, theirs)].into_iter().enumerate() {
                [name, list, 1, 2].into_iter().enumerate().for_each(|(k, n)| made.n(0x4b_0000 + 16 * i + 4 * k, n));
            }
            for flag in HELD_UP.into_iter().chain([MISSION, RACE]) {
                made.put(BASE + flag, &[0]);
            }
            made.n(BASE + SCENE, 0);
            made.n(BASE + SCENE_NEXT, 0);
            // (As run 64 had it all the time in ordinary play.)
            made.p(BASE + SCENE_TABLE, 0x8000_0000_0000_0081);
            made.by_hand(&[]);
            made.wears(&[[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
            made.there.set(true);
            Title { base: BASE, hands: made }
        }
    }

    impl Hands for Made {
        fn read(&self, at: usize, bytes: &mut [u8]) -> bool {
            let all = self.bytes.borrow();
            bytes.iter_mut().enumerate().all(|(i, b)| all.get(&(at + i)).map(|v| *b = *v).is_some())
        }

        fn held(&self) -> Option<&'static str> {
            assert!(self.marked.get(), "the catch comes before the first question");
            self.asked.set(self.asked.get() + 1);
            self.held.get()
        }

        fn enter(&self, lock: usize) {
            self.asked.set(self.asked.get() + 1);
            self.locks.borrow_mut().push(lock);
        }

        fn leave(&self, lock: usize) {
            assert_eq!(self.locks.borrow_mut().pop(), Some(lock));
        }

        fn new_list(&self) -> u32 {
            assert!(self.marked.get(), "the catch comes first");
            self.open.set(self.open.get() + 1);
            self.list(OUR, &[])
        }

        fn open(&self, list: u32) -> bool {
            self.used.borrow_mut().push(list);
            true
        }

        fn copy(&self, person: usize, list: u32, what: u8) -> bool {
            assert_eq!((person, self.locks.borrow()[0]), (0x40_0000, SCRIPTS));
            let title = Title { base: BASE, hands: self };
            let worn = title.worn(&title.person().unwrap()).unwrap();
            // (The suit is what the title calls throwaway.)
            let goes = |w: &&Worn| w.class == BODY || (what == 2 && (w.piece.hash != SUIT || self.keeps.get()));
            self.list((list & 0xffff) as usize, &worn.iter().filter(goes).map(|w| w.piece.entry()).collect::<Vec<_>>());
            true
        }

        fn usual(&self, _: u32) -> u32 {
            USUAL_ONE
        }

        fn add(&self, entry: [u32; 2], list: u32) -> bool {
            assert_ne!(entry[1], 0, "a variant is always named");
            let fits = Made::class_of(entry[0]).is_some_and(|class| class != BODY);
            if fits {
                let has = Title { base: BASE, hands: self }.entries(list).unwrap();
                self.list((list & 0xffff) as usize, &[has, vec![entry]].concat());
            }
            fits
        }

        fn fit(&self, list: u32, _: usize, more: Option<[u32; 2]>) {
            self.used.borrow_mut().push(list);
            let mut has = Title { base: BASE, hands: self }.entries(list).unwrap();
            if let Some(more) = more {
                has.retain(|e| Made::class_of(e[0]) != Made::class_of(more[0]));
                has.push(more);
            } else if self.spoils.get() {
                has.pop();
            }
            self.list((list & 0xffff) as usize, &has);
        }

        fn ask(&self, list: u32) -> bool {
            self.used.borrow_mut().push(list);
            true
        }

        fn key(&self, list: u32) -> [u32; 3] {
            [list, 1, 2]
        }

        fn is_there(&self, _: &[u32; 3]) -> bool {
            self.there.get()
        }

        fn put_on(&self, person: usize, key: &[u32; 3]) -> bool {
            assert_eq!(person, 0x40_0000);
            let mut has = Title { base: BASE, hands: self }.entries(key[0]).unwrap();
            if self.sticks.get() {
                has.push([SUIT, 1]);
            }
            self.wears(&has);
            if self.harms.get() {
                self.list(THEIRS, &has);
            }
            self.put_on.set(self.put_on.get() + 1);
            true
        }

        fn free(&self, list: u32) {
            assert_eq!(list & 0xffff, OUR as u32, "never one of the title's");
            self.open.set(self.open.get() - 1);
        }

        fn store(&self, character: u32, list: u32, name: u32) -> bool {
            assert_eq!((character, name, list & 0xffff), (HERO, WORN, OUR as u32));
            assert!(self.written.borrow().iter().any(|m| m.character == HERO), "written down before");
            if !self.stubborn.get() {
                let has = Title { base: BASE, hands: self }.entries(list).unwrap();
                self.list(THEIRS, &has);
            }
            !self.stubborn.get()
        }

        fn keeps(&self) -> bool {
            self.keeps.get()
        }

        fn remember(&self, mine: &[Mine]) -> bool {
            if !self.no_pen.get() {
                *self.written.borrow_mut() = mine.to_vec();
            }
            !self.no_pen.get()
        }

        fn mark(&self, on: bool) -> bool {
            self.marked.set(on && !self.no_catch.get());
            self.marked.get() == on
        }

        fn tell(&self, text: &'static str) {
            self.said.borrow_mut().push(text);
        }
    }

    impl Hands for &Made {
        fn read(&self, at: usize, bytes: &mut [u8]) -> bool { (*self).read(at, bytes) }
        fn held(&self) -> Option<&'static str> { (*self).held() }
        fn enter(&self, lock: usize) { (*self).enter(lock) }
        fn leave(&self, lock: usize) { (*self).leave(lock) }
        fn new_list(&self) -> u32 { unreachable!() }
        fn open(&self, _: u32) -> bool { unreachable!() }
        fn copy(&self, _: usize, _: u32, _: u8) -> bool { unreachable!() }
        fn usual(&self, _: u32) -> u32 { unreachable!() }
        fn add(&self, _: [u32; 2], _: u32) -> bool { unreachable!() }
        fn fit(&self, _: u32, _: usize, _: Option<[u32; 2]>) { unreachable!() }
        fn ask(&self, _: u32) -> bool { unreachable!() }
        fn key(&self, _: u32) -> [u32; 3] { unreachable!() }
        fn is_there(&self, _: &[u32; 3]) -> bool { unreachable!() }
        fn put_on(&self, _: usize, _: &[u32; 3]) -> bool { unreachable!() }
        fn free(&self, _: u32) { unreachable!() }
        fn store(&self, _: u32, _: u32, _: u32) -> bool { unreachable!() }
        fn keeps(&self) -> bool { unreachable!() }
        fn remember(&self, _: &[Mine]) -> bool { unreachable!() }
        fn mark(&self, _: bool) -> bool { unreachable!() }
        fn tell(&self, _: &'static str) { unreachable!() }
    }

    fn wish(kind: Kind, pieces: &[u32]) -> Wish {
        Wish { name: "a test".to_owned(), pieces: pieces.iter().map(|&hash| Piece { hash, numbers: [0; 3] }).collect(), kind }
    }

    struct Play {
        title: Title<Made>,
        work: Work,
        now: Instant,
    }

    impl Play {
        fn new() -> Play {
            Play { title: Made::whole(), work: Work { step: Step::Idle, ours: Vec::new(), changed: false, was_busy: false, mine: Vec::new() }, now: Instant::now() }
        }

        /// Turns every 100 ms for so long; all answers.
        fn run(&mut self, wish: Option<Wish>, seconds: f32) -> Vec<Answer> {
            let mut wish = wish;
            let mut answers = Vec::new();
            for _ in 0..(seconds * 10.0) as u32 {
                answers.extend(self.title.turn(&mut self.work, self.now, &mut wish));
                assert!(self.title.hands.locks.borrow().is_empty(), "every lock is given back");
                self.now += Duration::from_millis(100);
            }
            answers
        }

        fn wears(&self) -> Vec<[u32; 2]> {
            self.title.worn(&self.title.person().unwrap()).unwrap().iter().map(|w| w.piece.entry()).collect()
        }

        fn stored(&self) -> Stored {
            self.title.stored(HERO).unwrap()
        }

        /// Of whom something of ours is on.
        fn on(&self) -> Vec<u32> {
            self.work.ours.iter().filter(|o| o.on).map(|o| o.character).collect()
        }
    }

    #[test]
    fn only_the_title_as_it_is_known() {
        let title = Made::whole();
        assert!(title.is_known());
        title.hands.put(BASE + ENTER, &[0xe9]);
        assert!(title.is_known(), "the engine's fixes have changed the lock");
        title.hands.put(BASE + ENTER, &[0x90]);
        assert!(!title.is_known());
        title.hands.put(BASE + ENTER, &ENTER_CODE);
        for (at, _) in CODE {
            let was: [u8; 1] = title.bytes(BASE + at).unwrap();
            title.hands.put(BASE + at, &[was[0] ^ 1]);
            assert!(!title.is_known(), "{at:#x}");
            title.hands.put(BASE + at, &was);
        }
    }

    #[test]
    fn every_difference_of_the_stored_outfits_is_found() {
        let before = Play::new().stored();
        assert_eq!((before.worn, before.places.len(), before.places[1].entries.len()), (WORN, 2, 2));
        assert!(before.places[0].entries.is_empty(), "a place without a list");
        assert!(differences(&before, &before.clone()).is_empty());
        let changes: [fn(&mut Stored); 9] = [
            |s| s.worn = 1,
            |s| s.over = 1,
            |s| s.places.truncate(1),
            |s| s.places[1].name = 1,
            |s| s.places[1].kind = 9,
            |s| s.places[1].source = 9,
            |s| s.places[1].entries[0][1] = 9,
            |s| s.places[1].entries.push([SUIT, 1]),
            |s| s.places[1].entries.swap(0, 1),
        ];
        for (i, change) in changes.iter().enumerate() {
            let mut now = before.clone();
            change(&mut now);
            assert_eq!(differences(&before, &now).len(), 1, "change {i}");
        }
    }

    #[test]
    fn a_suit_goes_on_in_place_of_the_clothes_and_the_own_ones_come_back() {
        let mut play = Play::new();
        let before = play.stored();
        // The body's pieces in a wish are passed over: the character keeps its own.
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SKIN, SUIT])), 2.0), [Answer::Worn]);
        assert_eq!(play.wears(), [[SKIN, 1], [SUIT, USUAL_ONE]]);
        assert!(play.work.step != Step::Idle, "the last look is still to come");
        assert_eq!(play.run(None, 5.0), [Answer::Worn]);
        assert_eq!((&play.work.step, play.work.changed, play.title.hands.open.get()), (&Step::Idle, false, 0));
        assert_eq!(play.work.ours.iter().map(|o| o.new.clone()).collect::<Vec<_>>(), [[SUIT]]);
        assert!(play.title.hands.marked.get(), "as long as it is on");
        // Gloves over it: the suit, which the title's own copy leaves out, stays.
        assert_eq!(play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SUIT, USUAL_ONE], [LEATHER, USUAL_ONE]]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
        assert_eq!((play.stored(), play.on(), play.title.hands.open.get()), (before, vec![], 0));
        assert_eq!(*play.title.hands.said.borrow(), [ON_NOW], "said once, when the first of ours goes on");
        assert!(!play.title.hands.marked.get());
        assert!(play.title.hands.used.borrow().iter().all(|list| list & 0xffff == OUR as u32), "only lists of our own");
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 0.1), [Answer::Own], "nothing to do");
        assert_eq!(play.title.hands.put_on.get(), 3);
    }

    #[test]
    fn a_single_piece_takes_the_place_of_its_like_and_keeps_its_variant() {
        let mut play = Play::new();
        let leather = Piece { hash: 0x999, numbers: [LEATHER, 0x77, 0x1234] };
        assert_eq!(play.run(Some(Wish { pieces: vec![leather], ..wish(Kind::Over, &[]) }), 2.0), [Answer::Worn]);
        assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 5], [LEATHER, 0x77]]);
    }

    #[test]
    fn nothing_is_done_when_it_is_not_the_time_or_does_not_fit() {
        fn refused(change: impl Fn(&Made), wish: Wish, seconds: f32) -> &'static str {
            let mut play = Play::new();
            change(&play.title.hands);
            let answers = play.run(Some(wish), seconds);
            assert_eq!((play.title.hands.put_on.get(), play.title.hands.open.get(), &play.work.step), (0, 0, &Step::Idle));
            assert!(!play.title.hands.marked.get(), "nothing is on, so there is nothing to catch");
            let [Answer::Refused(why)] = answers[..] else { panic!("{answers:?}") };
            why
        }
        let suit = || wish(Kind::Whole, &[SUIT]);
        assert_eq!(refused(|m| m.put(BASE + MISSION, &[1]), suit(), 0.1), "in a mission");
        assert_eq!(refused(|m| m.put(BASE + RACE, &[1]), suit(), 0.1), "in a race");
        assert_eq!(refused(|m| m.n(BASE + SCENE, 0x81), suit(), 6.0), "a cutscene");
        assert_eq!(not_now(), None, "nothing is known of a title nobody looks at");
        assert_eq!(refused(|m| m.n(BASE + SCENE_NEXT, 0x8000_0000), suit(), 6.0), "a cutscene");
        assert_eq!(refused(|m| m.put(BASE + HELD_UP[2], &[1]), suit(), 6.0), "no game is being played now");
        for state in [1, 2] {
            assert_eq!(refused(move |m| m.n(0x4d_2000 + 0xb8, state), suit(), 6.0), "the character is not being played now");
        }
        assert_eq!(refused(|m| m.p(0x4d_0000 + 0x1080, 0), suit(), 6.0), "the character is not being played now");
        assert_eq!(refused(|m| m.put(0x4c_0000 + 0xe40, &[0x21]), suit(), 6.0), "the character is on a ladder");
        assert_eq!(refused(|m| m.held.set(Some("in a vehicle")), suit(), 6.0), "in a vehicle");
        assert_eq!(refused(|m| m.by_hand(&[0, 3]), suit(), 1.0), "a mask, hat or the like was put on by hand: take it off first");
        assert_eq!(refused(|m| m.n(0x46_0000 + ROW + 0x24, 0x11), suit(), 1.0), "the title has put an outfit over the clothes");
        assert_eq!(refused(|m| m.n(0x45_0000, 0xdead), suit(), 1.0), "the stored clothes cannot be read");
        assert_eq!(refused(|m| m.spoils.set(true), suit(), 1.0), "the pieces do not go together");
        assert_eq!(refused(|m| m.there.set(false), suit(), 6.0), "the pieces did not load in time");
        assert_eq!(refused(|_| (), wish(Kind::Whole, &[SUIT, STRANGE]), 1.0), "a piece does not fit this character");
        assert_eq!(refused(|_| (), wish(Kind::Whole, &[SKIN]), 1.0), "there are no clothes in it");
        assert_eq!(refused(|_| (), wish(Kind::Over, &[]), 0.1), "no pieces to put on");
    }

    #[test]
    fn while_it_loads_the_person_must_stay_and_nothing_may_begin() {
        for (change, why) in [
            ((|m| m.n(0x40_0000 + 0x9c, 0x6_0003)) as fn(&Made), "the character went away"),
            (|m| m.put(BASE + MISSION, &[1]), "in a mission"),
            (|m| m.by_hand(&[3]), "a mask, hat or the like was put on by hand: take it off first"),
            (|m| m.wears(&[[SKIN, 1], [GLOVES, 6]]), "the clothes changed while the new ones loaded"),
            (|m| m.wears(&[[SKIN, 1], [SHIRT, 7], [GLOVES, 6]]), "the clothes changed while the new ones loaded"),
        ] {
            let mut play = Play::new();
            play.title.hands.there.set(false);
            assert!(play.run(Some(wish(Kind::Whole, &[SUIT])), 1.0).is_empty());
            assert!(matches!(play.work.step, Step::Loading { .. }));
            change(&play.title.hands);
            play.title.hands.there.set(true);
            assert_eq!(play.run(None, 0.1), [Answer::Refused(why)]);
            assert_eq!((play.title.hands.put_on.get(), play.title.hands.open.get()), (0, 0));
        }
    }

    #[test]
    fn a_kit_is_put_on_piece_by_piece() {
        let mut play = Play::new();
        // (The head in it is passed over: the character keeps its own.)
        assert_eq!(play.run(Some(wish(Kind::Whole, &[KIT])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SUIT, USUAL_ONE], [LEATHER, 0x33]]);
        // A kit in a kit; a piece named twice goes in once, as it was named first.
        assert_eq!(play.run(Some(wish(Kind::Whole, &[KIT_OF_KITS])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SUIT, USUAL_ONE], [LEATHER, 0x33], [SHIRT, 0x44]]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
        // One that holds itself ends.
        play.title.hands.n(0x48_2000, KIT);
        assert_eq!(play.title.spread(0, [KIT, 0], KITS_DEEP), None);
    }

    #[test]
    fn a_whole_outfit_may_lose_a_piece_to_the_clean_up_and_a_single_one_may_not() {
        let mut play = Play::new();
        play.title.hands.spoils.set(true);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT, LEATHER])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SUIT, USUAL_ONE]]);
        assert_eq!(play.run(Some(wish(Kind::Over, &[LEATHER])), 2.0), [Answer::Refused("the pieces do not go together")]);
        assert_eq!(play.wears(), [[SKIN, 1], [SUIT, USUAL_ONE]], "and nothing was changed");
        assert!(play.title.hands.marked.get(), "the suit is still on");
    }

    #[test]
    fn the_own_clothes_are_those_of_the_outfit_the_row_names() {
        // In play both names are the same, and seldom the one a row begins with (e251a9c6, 9d26590d).
        let named = |name: u32| {
            let play = Play::new();
            let row = 0x46_0000 + ROW;
            play.title.hands.n(row + 0x20, name);
            play.title.hands.n(row + 0x24, name);
            play
        };
        let mut play = named(0x11);
        let list = play.title.hands.list(5, &[[SHIRT, 8]]);
        play.title.hands.n(0x4b_0004, list);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 8]]);
        // The title has none stored under any name: what was worn before the first of ours comes back.
        let mut play = named(0x11);
        play.title.hands.list(THEIRS, &[]);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
        // Nothing stored and nothing worn: no way back, so no way there.
        let mut play = named(0x11);
        play.title.hands.list(THEIRS, &[]);
        play.title.hands.wears(&[[SKIN, 1]]);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 2.0), [Answer::Refused("there are no own clothes that could come back")]);
    }

    #[test]
    fn what_one_character_wears_is_not_the_other_ones() {
        const OTHER: u32 = 0xabc;
        let mut play = Play::new();
        // (The first row of stored outfits is the other one's.)
        play.title.hands.p(0x46_0000 + 0x10, 0x4b_0000);
        play.title.hands.put(0x46_0000 + 0x18, &2u16.to_le_bytes());
        play.title.hands.n(0x46_0000 + 0x20, WORN);
        play.title.hands.n(0x46_0000 + 0x24, WORN);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0), [Answer::Worn; 2]);
        play.title.hands.n(0x45_0000, OTHER);
        play.title.hands.wears(&[[SKIN, 1], [SHIRT, 5]]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 1.0), [Answer::Own], "this one wears nothing of ours");
        assert_eq!((play.title.hands.put_on.get(), play.on()), (1, vec![HERO]), "nothing is done, and the other's stays known");
        assert_eq!(play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0), [Answer::Worn; 2]);
        let mut ours: Vec<(u32, Vec<u32>)> = play.work.ours.iter().map(|o| (o.character, o.new.clone())).collect();
        ours.sort();
        assert_eq!(ours, [(OTHER, vec![LEATHER]), (HERO, vec![SUIT])]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert!(play.title.hands.marked.get(), "the other one still has the suit on");
        play.title.hands.n(0x45_0000, HERO);
        play.title.hands.wears(&[[SKIN, 1], [SUIT, 1]]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert!(play.on().is_empty() && !play.title.hands.marked.get());
    }

    #[test]
    fn a_worn_piece_without_a_variant_goes_in_with_the_usual_one() {
        let mut play = Play::new();
        // (`add` of the made-up title refuses an entry without one; the suit is what the title's own copy leaves out.)
        play.title.hands.wears(&[[SKIN, 1], [SUIT, 0]]);
        assert_eq!(play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SUIT, USUAL_ONE], [LEATHER, USUAL_ONE]]);
    }

    #[test]
    fn after_a_bad_end_with_clothes_on_there_is_no_more_of_it() {
        let folder = std::env::temp_dir().join(format!("dress-catch-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(may_wear(&folder), "nothing lies there");
        std::fs::write(folder.join(MARK), "x").unwrap();
        assert!(!may_wear(&folder));
        assert!(!folder.join(MARK).exists() && folder.join(NO_MORE).exists());
        assert!(!may_wear(&folder), "until somebody deletes the file");
        std::fs::remove_file(folder.join(NO_MORE)).unwrap();
        assert!(may_wear(&folder));
        std::fs::remove_dir(&folder).unwrap();
    }

    #[test]
    fn only_a_thread_of_the_titles_is_in_a_script() {
        assert!(!in_a_script());
        // SAFETY: it does not look at its argument.
        unsafe { by_a_script::<0>(std::ptr::null_mut()) };
        assert!(CAME[0].load(Ordering::Relaxed) >= 1);
    }

    #[test]
    fn without_the_catch_nothing_of_the_titles_is_asked() {
        let mut play = Play::new();
        play.title.hands.no_catch.set(true);
        // (`held` of the made-up title fails where it is asked without it.)
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 2.0), [Answer::Refused(NO_CATCH)]);
        assert_eq!((play.title.hands.put_on.get(), &play.work.step), (0, &Step::Idle));
        // A wish that is refused takes it away again.
        let mut play = Play::new();
        play.title.hands.held.set(Some("in a vehicle"));
        assert!(play.run(Some(wish(Kind::Whole, &[SUIT])), 1.0).is_empty());
        assert!(play.title.hands.marked.get());
        assert_eq!(play.run(None, 6.0), [Answer::Refused("in a vehicle")]);
        assert!(!play.title.hands.marked.get());
    }

    #[test]
    fn the_own_clothes_come_back_by_themselves_when_a_mission_begins() {
        for flag in [MISSION, RACE] {
            let mut play = Play::new();
            play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
            play.title.hands.put(BASE + flag, &[1]);
            // In a car at first, and a scene: it is tried again until it can be.
            play.title.hands.held.set(Some("in a vehicle"));
            play.run(None, 7.0);
            assert_eq!(play.on(), [HERO]);
            play.title.hands.held.set(None);
            play.title.hands.n(BASE + SCENE, 3);
            assert!(play.run(None, 10.0).is_empty());
            play.title.hands.n(BASE + SCENE, 0);
            assert_eq!(play.run(None, 8.0), [Answer::Own; 2]);
            assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
            assert_eq!((play.on(), play.title.hands.marked.get()), (vec![], false));
            assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, BACK]);
            assert!(play.run(None, 20.0).is_empty(), "once is enough");
            assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 0.1).len(), 1, "and no new one goes on in it");
        }
    }

    #[test]
    fn own_clothes_that_did_not_come_back_can_be_tried_again() {
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.sticks.set(true);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Refused(STILL_ON); 2]);
        assert_eq!((play.on(), play.title.hands.marked.get()), (vec![HERO], true));
        play.title.hands.sticks.set(false);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!((play.on(), play.wears()), (vec![], vec![[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]));
    }

    #[test]
    fn what_is_on_is_seen_and_not_remembered() {
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        // A mission's script dresses the character: nothing of ours is on, and nothing is to be caught.
        play.title.hands.wears(&[[SKIN, 1], [SHIRT, 9], [LEATHER, 2]]);
        assert!(play.run(None, 11.0).is_empty());
        assert_eq!((play.on(), play.title.hands.marked.get()), (vec![], false));
        // At its end it brings the suit back: that is ours again, and comes off.
        play.title.hands.wears(&[[SKIN, 1], [SUIT, 1]]);
        assert!(play.run(None, 6.0).is_empty());
        assert_eq!((play.on(), play.title.hands.marked.get()), (vec![HERO], true));
        assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, ON_NOW], "said again");
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
        // Bought a while afterwards: no alarm, and more may go on.
        play.run(None, 30.0);
        play.title.hands.list(THEIRS, &[[SHIRT, 5], [SUIT, 1]]);
        assert!(play.run(None, 11.0).is_empty());
        assert!(!play.work.changed);
        assert_eq!(play.run(Some(wish(Kind::Over, &[LEATHER])), 2.0), [Answer::Worn]);
    }

    #[test]
    fn a_missions_own_clothes_stay_on() {
        let mut play = Play::new();
        play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0);
        // Its script has put a suit on and left the gloves of ours.
        play.title.hands.put(BASE + MISSION, &[1]);
        play.title.hands.wears(&[[SKIN, 1], [SUIT, 1], [LEATHER, 1]]);
        assert!(play.run(None, 20.0).is_empty());
        assert_eq!((play.title.hands.put_on.get(), play.on()), (1, vec![HERO]));
        assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, STUCK], "said, not done");
        // The player's own wish is another matter.
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
    }

    #[test]
    fn what_the_title_puts_on_by_itself_is_not_ours() {
        // (As "Story outfit 1" of the player's, with c23382aa in it.)
        let throwaway = |play: &Play| {
            let record = 0x48_0000 + 0x58 * 3;
            play.title.hands.put(record + 0x38, &1u16.to_le_bytes());
            play.title.hands.p(record + 0x30, 0x48_5000);
            play.title.hands.n(0x48_5000, THROWAWAY);
        };
        let mut play = Play::new();
        throwaway(&play);
        play.run(Some(wish(Kind::Whole, &[SUIT, LEATHER])), 8.0);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        // In a mission the title puts its piece on, and off, and on: nobody changes clothes for that.
        play.title.hands.put(BASE + MISSION, &[1]);
        for _ in 0..3 {
            play.title.hands.wears(&[[SKIN, 1], [SHIRT, 5], [GLOVES, 6], [LEATHER, 1]]);
            assert!(play.run(None, 12.0).is_empty());
            play.title.hands.wears(&[[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
            assert!(play.run(None, 12.0).is_empty());
        }
        assert_eq!((play.title.hands.put_on.get(), play.on()), (2, vec![]));
        // It is on when a mission begins with a suit on: the own clothes come back all the same.
        let mut play = Play::new();
        throwaway(&play);
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.wears(&[[SKIN, 1], [SUIT, 1], [LEATHER, 1]]);
        play.title.hands.put(BASE + MISSION, &[1]);
        assert_eq!(play.run(None, 8.0), [Answer::Own; 2]);
        // A suit of nothing else is ours after all.
        let mut play = Play::new();
        throwaway(&play);
        play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0);
        assert_eq!(play.on(), [HERO]);
        // ... and stored without it, the own clothes are gone.
        play.title.hands.list(THEIRS, &[[SHIRT, 5]]);
        assert!(play.run(None, 5.0).is_empty(), "one look is not enough");
        assert_eq!(play.run(None, 6.0), [Answer::Refused(CHANGED)]);
        // One that takes nothing off is not ours: the own clothes and the title's piece, as a mission leaves them.
        let mut play = Play::new();
        throwaway(&play);
        play.title.hands.wears(&[[SKIN, 1], [SHIRT, 5]]);
        play.title.hands.list(THEIRS, &[[SHIRT, 5]]);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SHIRT, LEATHER])), 8.0), [Answer::Worn; 2]);
        assert_eq!((play.on(), play.title.hands.said.borrow().len(), play.title.hands.marked.get()), (vec![], 0, false));
    }

    #[test]
    fn a_suit_that_is_stored_as_the_mission_begins_is_not_taken_for_the_own_clothes() {
        // Before it is dressed again, and while the own clothes load.
        for late in [false, true] {
            let mut play = Play::new();
            play.run(Some(wish(Kind::Whole, &[SUIT])), 6.0);
            play.title.hands.put(BASE + MISSION, &[1]);
            if late {
                play.title.hands.there.set(false);
                assert!(play.run(None, 1.5).is_empty());
                assert!(matches!(play.work.step, Step::Loading { .. }));
            }
            play.title.hands.list(THEIRS, &[[SUIT, 1]]);
            play.title.hands.there.set(true);
            assert_eq!(play.run(None, 7.0), [Answer::Own; 2], "{late}");
            assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, GOT_IN, BACK], "{late}");
            assert_eq!(play.wears(), [[SKIN, 1], [SHIRT, 5], [GLOVES, 6]], "{late}: what was worn before, not what is stored");
            assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 0.1).len() + play.run(None, 6.0).len(), 1, "{late}: and that is the end of it");
        }
        // The player's own wishes have the same look at it.
        for (kind, answer) in [(Kind::Own, vec![Answer::Own; 2]), (Kind::Over, vec![Answer::Refused(CHANGED)])] {
            let mut play = Play::new();
            play.run(Some(wish(Kind::Whole, &[SUIT])), 6.0);
            play.title.hands.list(THEIRS, &[[SUIT, 1]]);
            assert_eq!(play.run(Some(wish(kind, if kind == Kind::Own { &[] } else { &[LEATHER] })), 7.0), answer);
            assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, GOT_IN]);
        }
    }

    #[test]
    fn the_one_who_comes_into_the_mission_later_is_undressed_too() {
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.n(0x45_0000, 0xabc);
        play.title.hands.wears(&[[SKIN, 1], [SHIRT, 5]]);
        play.title.hands.put(BASE + MISSION, &[1]);
        assert!(play.run(None, 20.0).is_empty());
        assert_eq!((play.on(), play.title.hands.put_on.get()), (vec![HERO], 1));
        play.title.hands.n(0x45_0000, HERO);
        play.title.hands.wears(&[[SKIN, 1], [SUIT, 1]]);
        assert_eq!(play.run(None, 8.0), [Answer::Own; 2]);
        assert_eq!((play.on(), play.wears()), (vec![], vec![[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]));
        // With somebody else played, or a new haircut, other stored clothes are no alarm.
        let mut play = Play::new();
        play.title.hands.list(THEIRS, &[[SHIRT, 5], [GLOVES, 6], [SKIN, 1]]);
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.list(THEIRS, &[[SHIRT, 5], [GLOVES, 6]]);
        assert!(play.run(None, 20.0).is_empty());
        play.title.hands.n(0x45_0000, 0xabc);
        play.title.hands.list(THEIRS, &[[SHIRT, 5]]);
        assert!(play.run(None, 20.0).is_empty() && !play.work.changed);
    }

    #[test]
    fn a_mission_takes_the_suit_off_once_and_gives_up_in_the_end() {
        // Once: what the mission puts on afterwards stays, the same suit too.
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.put(BASE + MISSION, &[1]);
        assert_eq!(play.run(None, 8.0), [Answer::Own; 2]);
        play.title.hands.wears(&[[SKIN, 1], [SUIT, 1]]);
        assert!(play.run(None, 30.0).is_empty());
        assert_eq!(play.title.hands.put_on.get(), 2);
        // Its end, and the next one: again.
        play.title.hands.put(BASE + MISSION, &[0]);
        play.run(None, 3.0);
        play.title.hands.put(BASE + MISSION, &[1]);
        assert_eq!(play.run(None, 8.0), [Answer::Own; 2]);
        // It does not come off: three times, and the player is told once.
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.sticks.set(true);
        play.title.hands.put(BASE + MISSION, &[1]);
        play.run(None, 120.0);
        assert_eq!((play.title.hands.put_on.get(), play.on()), (4, vec![HERO]));
        assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, STUCK]);
        // In a car all the time: told once, tried on, and back on foot they come.
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.held.set(Some("in a vehicle"));
        play.title.hands.put(BASE + RACE, &[1]);
        play.run(None, 60.0);
        assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, STUCK]);
        play.title.hands.held.set(None);
        play.run(None, 16.0);
        assert_eq!((play.on(), play.wears()), (vec![], vec![[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]));
    }

    #[test]
    fn what_is_put_on_is_stored_as_the_own_clothes_and_the_old_ones_can_come_back() {
        let mut play = Play::new();
        play.title.hands.keeps.set(true);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0), [Answer::Worn; 2]);
        // With the body, so that the hair stays; and it is nothing of ours any more.
        assert_eq!(play.stored().own(), [[SKIN, 1], [SUIT, USUAL_ONE]]);
        assert_eq!((play.on(), play.work.changed, play.title.hands.marked.get(), play.title.hands.open.get()), (vec![], false, false, 0));
        assert_eq!(*play.title.hands.said.borrow(), [KEPT]);
        let old = vec![[SHIRT, 5], [GLOVES, 6]];
        assert_eq!(play.title.hands.written.borrow()[..], [Mine { character: HERO, name: WORN, own: old.clone(), stored: vec![[SKIN, 1], [SUIT, USUAL_ONE]] }]);
        // Missions come and go: nobody takes it off.
        for on in [1, 0] {
            play.title.hands.put(BASE + MISSION, &[on]);
            assert!(play.run(None, 20.0).is_empty());
        }
        assert_eq!(play.title.hands.put_on.get(), 1);
        // Gloves over it: stored too, and the old clothes are still the first ones, after a new start as well.
        assert_eq!(play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0), [Answer::Worn; 2]);
        assert_eq!(play.stored().own(), [[SKIN, 1], [SUIT, USUAL_ONE], [LEATHER, USUAL_ONE]]);
        assert_eq!(play.title.hands.written.borrow()[1].own, old);
        play.work = Work { step: Step::Idle, ours: Vec::new(), changed: false, was_busy: false, mine: play.title.hands.written.borrow().clone() };
        // Not in a mission; then they are on, and stored.
        play.title.hands.put(BASE + MISSION, &[1]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 1.0), [Answer::Refused("in a mission")]);
        play.title.hands.put(BASE + MISSION, &[0]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!((play.wears(), play.stored().own()), (vec![[SKIN, 1], [SHIRT, 5], [GLOVES, 6]], &[[SKIN, 1], [SHIRT, 5], [GLOVES, 6]][..]));
        assert!(!play.work.changed && play.title.hands.open.get() == 0);
        assert_eq!(*play.title.hands.said.borrow(), [KEPT, KEPT, GIVEN_BACK]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 1.0), [Answer::Own], "nothing to do");
    }

    #[test]
    fn what_cannot_be_stored_is_only_worn() {
        // The title does not take it; the old clothes cannot be written down; the title is saving all the time.
        let harms: [fn(&Made); 2] = [|m| m.stubborn.set(true), |m| m.no_pen.set(true)];
        for (i, harm) in harms.into_iter().enumerate() {
            let mut play = Play::new();
            let before = play.stored();
            play.title.hands.keeps.set(true);
            harm(&play.title.hands);
            assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0), [Answer::Worn; 2], "{i}");
            assert_eq!((play.stored(), play.on(), play.title.hands.open.get()), (before, vec![HERO], 0), "{i}");
            assert_eq!(*play.title.hands.said.borrow(), [ON_NOW], "{i}");
            assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2], "{i}");
        }
        // One of throwaway pieces: the title saves none of those.
        let mut play = Play::new();
        play.title.hands.keeps.set(true);
        play.title.hands.put(0x48_0000 + 0x58 * 3 + 0x38, &1u16.to_le_bytes());
        play.title.hands.p(0x48_0000 + 0x58 * 3 + 0x30, 0x48_5000);
        play.title.hands.n(0x48_5000, THROWAWAY);
        let before = play.stored();
        play.run(Some(wish(Kind::Over, &[LEATHER])), 8.0);
        assert_eq!((play.stored(), play.on()), (before, vec![HERO]));
        assert_eq!(*play.title.hands.said.borrow(), [ON_ONLY]);
        // ... nor something over it, for it would store that alone.
        let before = play.stored();
        play.run(Some(wish(Kind::Over, &[SHIRT])), 8.0);
        assert_eq!((play.stored(), play.on()), (before, vec![HERO]));
    }

    #[test]
    fn many_tries_never_lose_the_only_old_clothes_of_somebody() {
        let mut play = Play::new();
        let line = |character: u32, own: u32, stored: u32| Mine { character, name: WORN, own: vec![[own, 1]], stored: vec![[stored, 1]] };
        play.title.writes_down(&mut play.work, line(0xabc, 1, 2)).unwrap();
        for i in 0..200 {
            play.title.writes_down(&mut play.work, line(HERO, 7, i)).unwrap();
        }
        assert_eq!((play.work.mine.len(), &play.work.mine[0]), (mine::MOST, &line(0xabc, 1, 2)));
        assert_eq!(play.work.mine.last(), Some(&line(HERO, 7, 199)));
        // Each with old clothes of its own: none goes.
        for i in 0..200 {
            play.title.writes_down(&mut play.work, line(HERO, 1000 + i, i)).unwrap();
        }
        assert!((0..200).all(|i| play.work.mine.contains(&line(HERO, 1000 + i, i))) && play.work.mine.contains(&line(0xabc, 1, 2)));
    }

    #[test]
    fn the_old_clothes_are_given_back_after_an_alarm_too_and_with_other_variants() {
        let mut play = Play::new();
        play.title.hands.keeps.set(true);
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.list(THEIRS, &[[SKIN, 3], [SUIT, 0x77]]);
        play.title.hands.wears(&[[SKIN, 3], [SUIT, 0x77]]);
        play.work.changed = true;
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!(play.stored().own(), [[SKIN, 3], [SHIRT, 5], [GLOVES, 6]]);
        // The title does not take them: said, and tried again.
        let mut play = Play::new();
        play.title.hands.keeps.set(true);
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.stubborn.set(true);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Refused(NOT_GIVEN_BACK); 2]);
        play.title.hands.stubborn.set(false);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!(play.stored().own(), [[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
    }

    #[test]
    fn clothes_that_were_changed_in_the_game_are_the_own_ones() {
        let mut play = Play::new();
        play.title.hands.keeps.set(true);
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        // A haircut is none.
        play.title.hands.list(THEIRS, &[[SKIN, 2], [SUIT, USUAL_ONE]]);
        let person = play.title.person().unwrap();
        assert!(play.title.old_clothes(&play.work, &person).is_some());
        play.title.hands.list(THEIRS, &[[SKIN, 1], [SHIRT, 9]]);
        play.title.hands.wears(&[[SKIN, 1], [SHIRT, 9]]);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 1.0), [Answer::Own], "they are on");
        // The next one from the list stands for those.
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        assert_eq!(play.title.hands.written.borrow().last().unwrap().own, [[SKIN, 1], [SHIRT, 9]]);
        // An older save without it, and then the newer one again: the way back is still there.
        play.title.hands.list(THEIRS, &[[SKIN, 1], [SHIRT, 5], [GLOVES, 6]]);
        assert!(play.title.old_clothes(&play.work, &person).is_none());
        play.title.hands.list(THEIRS, &[[SKIN, 1], [SUIT, USUAL_ONE]]);
        assert_eq!(play.title.old_clothes(&play.work, &person).unwrap(), [[SHIRT, 9]]);
    }

    #[test]
    fn what_is_stored_as_it_comes_off_is_no_purchase() {
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 8.0);
        play.title.hands.list(THEIRS, &[[SUIT, 1]]);
        play.title.hands.wears(&[[SKIN, 1], [SHIRT, 9]]);
        assert_eq!(play.run(None, 6.0), [Answer::Refused(CHANGED)]);
        assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, GOT_IN]);
    }

    #[test]
    fn what_the_screen_says_fits_its_box() {
        // (`panels::notice`: 44 wide with a margin of 1 on both sides, 0.62 a letter.)
        for line in [ON_NOW, ON_ONLY, KEPT, GIVEN_BACK, BACK, STUCK, GOT_IN].iter().flat_map(|text| text.lines()) {
            assert!(line.chars().count() as f32 * 0.62 <= 42.0, "{line}");
        }
    }

    #[test]
    fn a_change_of_the_stored_clothes_ends_it_for_the_session() {
        let mut play = Play::new();
        play.title.hands.harms.set(true);
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 7.0), [Answer::Refused(CHANGED)]);
        assert!(play.work.changed && play.title.hands.open.get() == 0);
        play.run(None, 10.0);
        assert_eq!(play.title.hands.put_on.get(), 1, "nothing is put back by itself");
        assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 0.1), [Answer::Refused(CHANGED)]);
        // The player's own way back stays, to what was worn before and not to what is stored now.
        play.title.hands.harms.set(false);
        assert_eq!(play.run(Some(wish(Kind::Own, &[])), 8.0), [Answer::Own; 2]);
        assert_eq!((play.wears(), play.title.hands.marked.get()), (vec![[SKIN, 1], [SHIRT, 5], [GLOVES, 6]], false));
        assert_eq!(*play.title.hands.said.borrow(), [GOT_IN]);

        // A script of the title's copies what is worn, a minute later.
        let mut play = Play::new();
        play.run(Some(wish(Kind::Whole, &[SUIT])), 60.0);
        assert!(!play.work.changed);
        play.title.hands.list(THEIRS, &[[SUIT, USUAL_ONE]]);
        assert_eq!(play.run(None, 6.0), [Answer::Refused(CHANGED)]);
        assert!(play.work.changed);
        assert_eq!(*play.title.hands.said.borrow(), [ON_NOW, GOT_IN], "the player is told, not only the log");
    }

    #[test]
    fn the_table_of_the_scenes_is_no_cutscene() {
        for word in [0x8000_0000_0000_0081, 0] {
            let mut play = Play::new();
            play.title.hands.p(BASE + SCENE_TABLE, word);
            play.title.hands.marked.set(true);
            assert_eq!(play.title.held(Kind::Whole), None, "{word:x}");
            assert_eq!(play.run(Some(wish(Kind::Whole, &[SUIT])), 2.0), [Answer::Worn], "{word:x}");
        }
        // A cutscene that ends within a wish's time is waited for.
        let mut play = Play::new();
        play.title.hands.n(BASE + SCENE, 7);
        assert!(play.run(Some(wish(Kind::Whole, &[SUIT])), 2.0).is_empty());
        play.title.hands.n(BASE + SCENE, 0);
        assert_eq!(play.run(None, 2.0), [Answer::Worn]);
    }

    #[test]
    fn looking_says_only_what_is_new_and_changes_nothing() {
        let (title, mut seen) = (Made::whole(), None);
        let all = title.hands.bytes.borrow().clone();
        assert_eq!(title.looked(&mut seen), Some(([Some(0), Some(0), Some(0x8000_0000_0000_0081)], None)));
        assert_eq!(title.looked(&mut seen), None);
        assert!(all == *title.hands.bytes.borrow() && title.hands.used.borrow().is_empty() && title.hands.locks.borrow().is_empty());
        title.hands.n(BASE + SCENE, 5);
        assert_eq!(title.looked(&mut seen).map(|(scene, why)| (scene[0], why)), Some((Some(5), Some("a cutscene"))));
        title.hands.n(BASE + SCENE, 0);
        assert_eq!(title.looked(&mut seen).map(|(_, why)| why), Some(None));
        assert_eq!(title.hands.asked.get(), 0, "looking calls nothing of the title's (run 65: a crash)");
        title.hands.marked.set(true);
        title.held(Kind::Whole);
        assert_eq!(title.hands.asked.get(), 1, "the count counts");
    }

    #[test]
    fn a_wish_without_the_switch_is_none() {
        assert_eq!(answer(), Answer::Refused(OFF));
        wear("a test", &[Piece { hash: SUIT, numbers: [0; 3] }], true);
        own_clothes();
        assert!(lock(&WISH).is_none());
    }
}
