use super::*;
use std::cell::RefCell;
use std::collections::HashMap;

const BASE: usize = 0x1_4000_0000;

/// Made-up memory: what was put there can be read, nothing else.
#[derive(Default)]
struct Made(RefCell<HashMap<usize, u8>>);

impl Made {
    fn put(&self, at: usize, bytes: &[u8]) {
        let mut all = self.0.borrow_mut();
        all.extend(bytes.iter().enumerate().map(|(i, b)| (at + i, *b)));
    }

    fn n(&self, at: usize, value: u32) {
        self.put(at, &value.to_le_bytes());
    }

    fn p(&self, at: usize, value: usize) {
        self.put(at, &(value as u64).to_le_bytes());
    }

    fn title(&self) -> Title<impl Fn(usize, &mut [u8]) -> bool + '_> {
        Title::new(BASE, |at, out: &mut [u8]| {
            let all = self.0.borrow();
            out.iter_mut().enumerate().all(|(i, b)| all.get(&(at + i)).map(|v| *b = *v).is_some())
        })
    }

    /// The title's code as it is known.
    fn code(&self) {
        for (at, code) in PARTS.iter().flat_map(|part| part.1) {
            let bytes: Vec<u8> = code.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect();
            self.put(BASE + at, &bytes);
        }
    }

    fn training(&self, map: usize, lead: usize, who: Training) {
        let (_, number, scope) = LEADS[lead];
        let (entry, owner, physique) = (map + 40 + 24 * lead, map + 0x400 + 0x100 * lead, map + 0x800 + 0x100 * lead);
        self.p(entry, 0);
        self.p(entry + 8, number as usize);
        self.p(entry + 16, owner);
        self.n(owner + 12, number);
        self.n(owner + 16, lead as u32);
        self.n(owner + 20, scope);
        self.p(owner + 0x50, physique);
        let [s, c, f] = who.level;
        let [sp, cp, fp] = who.points;
        let words = [number as i32, 5, 1, 0, 0, s, sp, who.workouts[0], c, cp, who.workouts[1], f, fp, who.stamp as i32];
        words.iter().enumerate().for_each(|(i, w)| self.n(physique + 8 + 4 * i, *w as u32));
    }
}

fn training(focus: i32, points: i32, stamp: u32) -> Training {
    Training { level: [1, 1, focus], points: [10, 20, points], workouts: [0, 1], stamp }
}

fn heap(made: &Made) -> usize {
    let at = 0x2_0000_0000;
    // (One page, and a part for new things before it.)
    made.p(BASE + HEAP, at);
    made.p(BASE + HEAP_PAGES, 1);
    made.p(BASE + HEAP_NEW, 0x4_0000);
    made.put(at, &vec![0; 0x5_0000]);
    at
}

fn map(made: &Made, at: usize) {
    made.p(at, BASE + MAP_KIND);
    made.n(at + 8, 2);
    made.n(at + 12, 4);
    made.p(at + 16, 24);
}

#[test]
fn a_part_whose_code_is_another_stays_off_alone() {
    let made = Made::default();
    made.code();
    assert_eq!(made.title().on, [true; PARTS.len()]);
    made.put(BASE + 0x1cd_35b0, &[0xe9]);
    let title = made.title();
    assert!(!title.on[RUNNING] && title.on.iter().filter(|on| **on).count() == PARTS.len() - 1);
    assert_eq!(Made::default().title().on, [false; PARTS.len()]);
}

#[test]
fn what_cannot_be_read_is_nothing() {
    let made = Made::default();
    made.code();
    let title = made.title();
    let look = look(&title, &mut Found::default(), 1.0);
    assert_eq!(Look { slips: look.slips, ..Look::default() }, look);
}

#[test]
fn the_player_the_scripts_and_the_words_are_read() {
    let made = Made::default();
    made.code();
    let (player, person, scripts, words) = (0x3_0000_0000, 0x6_0005u32, 0x3_1000_0000, 0x3_2000_0000);
    made.p(BASE + PLAYER, player);
    made.n(player + 0x9c, person);
    made.put(player + 0x30, &[3]);
    made.put(player + 0x70, &[1.5f32, -20.0, 3.0].map(f32::to_le_bytes).concat());
    made.n(BASE + KINDS, 0x20);
    made.p(BASE + NUMBERS, 0x3_3000_0000);
    made.put(0x3_3000_0000 + 2 * (5 * 0x20 + CHARACTER), &[2, 0]);
    made.p(BASE + PLACES, 0x3_4000_0000);
    made.p(0x3_4000_0000 + 16 * CHARACTER, 0x3_5000_0000);
    made.p(0x3_4000_0000 + 16 * CHARACTER + 8, 0x80);
    made.p(0x3_5000_0000 + 2 * 0x80 + 0x58, 0x3_6000_0000);
    made.n(0x3_6000_0000, LEADS[0].1);
    made.p(BASE + SCRIPTS, scripts);
    made.put(BASE + SCRIPT_COUNT, &[3, 0]);
    for (i, (id, state)) in [(7u32, 2u8), (0, 2), (9, 7)].into_iter().enumerate() {
        let script = scripts + 0x1000 * (i + 1);
        made.p(scripts + 8 * i, script);
        made.n(script + 0x348, id);
        made.put(script + 0x344, &[state]);
        made.n(script + 0x2b8, 0xabcd);
    }
    made.p(BASE + OBJECTIVE, words);
    let mut text = b"Go to ~y~the range~s~ and  shoot <C>5</C> targets < now\0rest".to_vec();
    text.resize(0x200, 0);
    made.put(words + 0x130, &text);
    let title = made.title();
    assert_eq!(title.player(), (Some(LEADS[0].1), Some([1.5, -20.0, 3.0])));
    assert_eq!(title.scripts(), Some(vec![Script { id: 7, name: 0xabcd, state: 2 }]), "a free one and one that is gone do not count");
    assert_eq!(title.words().as_deref(), Some("Go to the range and shoot 5 targets now"));
}

#[test]
fn the_training_of_both_is_found_and_found_again_after_it_moved() {
    let made = Made::default();
    made.code();
    let at = heap(&made) + 0x1_0000;
    map(&made, at);
    let (jason, lucia) = (training(1, 340, 7), training(3, 0, 8));
    made.training(at, 0, jason);
    made.training(at, 1, lucia);
    let mut found = Found::default();
    assert_eq!(found.look(&made.title(), 0.0, false), [None; 2], "nobody is played");
    assert_eq!(found.look(&made.title(), 0.0, true), [Some(jason), Some(lucia)]);
    // The title moves it: the old place holds something else.
    made.put(at, &[0xff; 0xa00]);
    let to = at + 0x8000;
    map(&made, to);
    made.training(to, 0, jason);
    made.training(to, 1, lucia);
    assert_eq!(found.look(&made.title(), 1.0, true), [None; 2], "not looked for again at once");
    assert_eq!(found.look(&made.title(), 20.0, true), [Some(jason), Some(lucia)]);
}

#[test]
fn a_training_that_is_there_twice_or_cannot_be_is_not_believed() {
    let made = Made::default();
    made.code();
    let at = heap(&made) + 0x1_0000;
    map(&made, at);
    made.training(at, 0, training(1, 340, 7));
    made.training(at, 1, training(4, 0, 7));
    let title = made.title();
    let found = title.search();
    assert!(found[0].is_some() && found[1].is_none(), "there is no fifth level of Focus");
    drop(title);
    map(&made, at + 0x2000);
    made.training(at + 0x2000, 0, training(2, 1, 9));
    assert_eq!(made.title().search(), [None; 2]);
}

/// A run of looks, half a second each.
struct Play {
    watcher: Watcher,
    look: Look,
    now: f64,
    said: Vec<Entry>,
    /// What the next round gives.
    booked: Option<Training>,
}

impl Play {
    fn new(focus: Training) -> Play {
        let look = Look {
            clock: Some(1000),
            who: Some(LEADS[0].1),
            at: Some([0.0; 3]),
            mission: Some(false),
            stories: Some(3),
            scripts: Some(vec![Script { id: 1, name: 0x11, state: 2 }]),
            training: [Some(focus), None],
            ..Look::default()
        };
        let mut play = Play { watcher: Watcher::default(), look, now: 0.0, said: Vec::new(), booked: None };
        play.on(2.0);
        play.said.retain(|e| e.kind != "NOTE");
        play
    }

    fn on(&mut self, seconds: f64) {
        for _ in 0..(seconds * 2.0) as usize {
            self.now += 0.5;
            self.look.clock = self.look.clock.map(|c| c + 500);
            let said = self.watcher.see(self.now, self.look.clone());
            self.said.extend(said);
        }
    }

    /// An activity of a script of its own.
    fn round(&mut self, id: u32, seconds: f64) {
        self.look.scripts.as_mut().unwrap().push(Script { id, name: 0x77, state: 2 });
        self.on(seconds);
        self.look.scripts.as_mut().unwrap().retain(|s| s.id != id);
        self.on(1.0);
        // (What is booked for it may come later.)
        self.booked.take().into_iter().for_each(|t| self.look.training[0] = Some(t));
        self.on(12.0);
    }

    fn bugs(&self) -> Vec<&str> {
        self.said.iter().filter(|e| e.kind == "BUG").map(|e| &*e.happened).collect()
    }
}

#[test]
fn three_rounds_for_nothing_are_said_once_and_a_full_bar_is_not() {
    let mut play = Play::new(training(1, 340, 7));
    for id in 10..16 {
        play.round(id, 60.0);
    }
    assert_eq!(play.bugs().len(), 1, "{:?}", play.bugs());
    assert!(play.bugs()[0].contains("3 times without anything for Jason's training") && play.bugs()[0].contains("Focus level 2 (340 points)"));
    let mut full = Play::new(training(3, 0, 7));
    let mut short = Play::new(training(1, 340, 7));
    for id in 10..16 {
        full.round(id, 60.0);
        short.round(id, 20.0);
    }
    assert!(full.bugs().is_empty() && short.bugs().is_empty());
}

#[test]
fn a_round_that_gives_something_is_no_fault() {
    let mut play = Play::new(training(1, 340, 7));
    for id in 10..16u32 {
        play.booked = Some(training(1, 340 + id as i32, id));
        play.round(id, 60.0);
    }
    assert!(play.bugs().is_empty(), "{:?}", play.bugs());
    assert_eq!(play.watcher.rises, 6);
}

#[test]
fn what_is_booked_and_gives_nothing_is_no_fault_and_each_step_that_rose_is_written_down() {
    let mut watcher = Watcher::default();
    let mut look = Look { who: Some(LEADS[0].1), training: [Some(training(1, 340, 7)), None], ..Look::default() };
    let mut now = 0.0;
    let mut on = |look: &Look| {
        (0..4).flat_map(|_| {
            now += 0.5;
            watcher.see(now, look.clone())
        }).collect::<Vec<_>>()
    };
    assert_eq!(on(&look).len(), 1, "how it stands at the beginning");
    // (As in run 70: something is booked once a minute, and nothing of it rises.)
    look.training[0] = Some(training(1, 340, 8));
    assert!(on(&look).is_empty());
    look.training[0] = Some(training(1, 341, 9));
    let said = on(&look);
    assert_eq!((said.len(), said[0].kind, &*said[0].who), (1, "NOTE", "Jason"));
    assert!(said[0].happened.contains("Focus rose: level 2 (340 points) -> level 2 (341 points)"), "{}", said[0].happened);
    assert!(said[0].before.iter().any(|l| l.contains("nothing of it rose")), "{:?}", said[0].before);
}

#[test]
fn how_the_training_stands_is_noted_at_the_beginning() {
    let mut watcher = Watcher::default();
    let look = Look { who: Some(LEADS[1].1), training: [None, Some(training(3, 0, 1))], ..Look::default() };
    assert!(watcher.see(0.5, look.clone()).is_empty());
    let said = watcher.see(1.0, look);
    assert_eq!((said.len(), said[0].kind, &*said[0].who), (1, "NOTE", "Lucia"));
    assert!(said[0].happened.contains("Focus level 4 (0 points), Focus is at its highest") && said[0].expected.contains("+0 Focus"));
}

#[test]
fn a_mission_that_stands_still_is_said_only_while_one_moves_and_plays() {
    let mut play = Play::new(training(1, 340, 7));
    play.look.mission = Some(true);
    play.look.words = Some("Follow Lucia".into());
    play.on(2.0 * LONG_STEP);
    assert!(play.bugs().is_empty(), "nobody moved");
    // Paused: the game's clock stands.
    let clock = play.look.clock;
    for step in 0..4000 {
        play.now += 0.5;
        play.look.at = Some([step as f32, 0.0, 0.0]);
        play.look.clock = clock;
        let said = play.watcher.see(play.now, play.look.clone());
        play.said.extend(said);
    }
    let paused = play.bugs().len();
    // (It had stood for long enough before; so a new step first.)
    play.look.words = Some("Get in the car".into());
    play.on(1.0);
    for step in 0..4000 {
        play.look.at = Some([step as f32, 0.0, 0.0]);
        play.on(0.5);
    }
    assert!(paused <= 1 && play.bugs().len() == paused + 1, "{:?}", play.bugs());
    assert!(play.bugs()[paused].contains("same step for 12 min"));
    assert!(play.said.last().unwrap().place.contains("in a mission; last objective: \"Get in the car\""));
}

#[test]
fn a_mission_that_ends_at_the_same_step_again_and_again_is_said() {
    let mut play = Play::new(training(1, 340, 7));
    for _ in 0..AGAIN {
        play.look.mission = Some(true);
        play.on(5.0);
        play.look.words = Some("Get in the car".into());
        play.on(30.0);
        play.look.words = Some("Lose the police".into());
        play.on(30.0);
        play.look.mission = Some(false);
        play.on(10.0);
    }
    assert!(play.bugs().len() == 1 && play.bugs()[0].contains("4 times at the same step: \"Lose the police\""), "{:?}", play.bugs());
    // Missions without words of their own: what is still there is an older one's.
    for _ in 0..3 * AGAIN {
        play.look.mission = Some(true);
        play.on(30.0);
        play.look.mission = Some(false);
        play.on(10.0);
    }
    assert_eq!(play.bugs().len(), 1);
}

#[test]
fn a_script_that_cannot_end_is_said_once_and_a_load_ends_all_quietly() {
    let mut play = Play::new(training(1, 340, 7));
    play.look.scripts.as_mut().unwrap().push(Script { id: 5, name: 0x55, state: 4 });
    play.on(200.0);
    assert!(play.bugs().len() == 1 && play.bugs()[0].contains("00000055 was told to end"), "{:?}", play.bugs());
    let mut load = Play::new(training(1, 340, 7));
    for turn in 0..5u32 {
        load.look.scripts = Some((0..8).map(|i| Script { id: 100 * turn + i + 20, name: i, state: 2 + (i % 2) as u8 }).collect());
        load.on(100.0);
    }
    assert!(load.bugs().is_empty(), "{:?}", load.bugs());
}

#[test]
fn a_script_that_found_nothing_is_said_with_its_number() {
    let mut play = Play::new(training(1, 340, 7));
    play.look.slips = (3, 0xbeef);
    play.on(10.0);
    assert!(play.bugs().len() == 1 && play.bugs()[0].contains("0000beef") && play.bugs()[0].contains("3 times"));
    // Many of them are not many entries.
    for n in 4..100 {
        play.look.slips.0 = n;
        play.on(1.0);
    }
    assert_eq!(play.bugs().len(), MOST as usize);
}

#[test]
fn a_mark_takes_the_last_two_minutes_along() {
    let mut play = Play::new(training(1, 340, 7));
    play.look.words = Some("Too long ago".into());
    play.on(130.0);
    play.look.words = Some("Shoot 5 targets".into());
    play.round(10, 50.0);
    let mark = play.watcher.mark(play.now);
    assert_eq!((mark.kind, &*mark.who, play.watcher.marks), ("MARK", "Jason", 1));
    let all = mark.before.join("\n");
    assert!(all.contains("objective: \"Shoot 5 targets\"") && all.contains("script 00000077 ended after 50 s") && all.contains("script 00000077 is over, and Jason got no training from it (Focus level 2, 340 points)"), "{all}");
    assert!(!all.contains("Too long ago") && all.contains("now: script 00000011") && all.contains("now: Jason: "));
    let text = mark.text("2026-12-29 09:00:00");
    assert!(text.starts_with("[2026-12-29 09:00:00] MARK (yours)\r\n  who: Jason\r\n  where: ") && text.ends_with("\r\n\r\n") && text.is_ascii());
}

#[test]
fn off_without_the_switch() {
    // (Nothing in the tests sets it.)
    start(BASE, |_, _| panic!("nothing is read"));
    assert!(!ON.load(Relaxed));
}

/// The title as real memory of this process: 60 scripts, 13 MB of the scripts' own memory with nothing in it, nobody played.
struct Real {
    image: Vec<u8>,
    heap: Vec<u64>,
    scripts: Vec<u64>,
}

impl Real {
    fn new() -> Real {
        let mut real = Real { image: vec![0; 0xb00_0000], heap: vec![0; 13 << 17], scripts: vec![0; 61 * 0x80] };
        for (at, code) in PARTS.iter().flat_map(|part| part.1) {
            real.put(*at, &code.split(' ').map(|b| u8::from_str_radix(b, 16).unwrap()).collect::<Vec<_>>());
        }
        let scripts = real.scripts.as_ptr() as usize;
        let heap = real.heap.as_ptr() as usize;
        for (at, value) in [(HEAP, heap), (HEAP_PAGES, 0xb0), (HEAP_NEW, 0x20_0000), (SCRIPTS, scripts)] {
            real.put(at, &(value as u64).to_le_bytes());
        }
        real.put(SCRIPT_COUNT, &60u16.to_le_bytes());
        for i in 0..60 {
            let script = 0x400 * (i + 1);
            real.scripts[i] = (scripts + script) as u64;
            real.scripts[(script + 0x348) / 8] = i as u64 + 1;
        }
        real
    }

    fn base(&self) -> usize {
        self.image.as_ptr() as usize
    }

    fn put(&mut self, at: usize, bytes: &[u8]) {
        self.image[at..at + bytes.len()].copy_from_slice(bytes);
    }
}

/// What a look costs, with real reads: `--ignored story::tests::cost --nocapture`.
#[test]
#[ignore]
fn cost() {
    let real = Real::new();
    let title = Title::new(real.base(), crate::own_memory::own);
    assert_eq!(title.on, [true; PARTS.len()]);
    let mut watcher = Watcher::default();
    let time = |what: &str, n: u32, f: &mut dyn FnMut(u32)| {
        let began = Instant::now();
        (0..n).for_each(&mut *f);
        println!("{what}: {:.1} us each", began.elapsed().as_secs_f64() * 1e6 / f64::from(n));
    };
    time("a look with 60 scripts", 2000, &mut |i| {
        let look = look(&title, &mut Found::default(), f64::from(i));
        assert_eq!(look.scripts.as_ref().map(Vec::len), Some(60));
        std::hint::black_box(watcher.see(f64::from(i), look));
    });
    time("a search of 13 MB", 20, &mut |_| assert_eq!(title.search(), [None; 2]));
}

/// All of it, from the switch to the file: alone in its process, `LARP_X_STORY_WATCH=<file>`, `--ignored story::tests::whole`.
#[test]
#[ignore]
fn whole() {
    let file = PathBuf::from(std::env::var_os("LARP_X_STORY_WATCH").expect("the switch"));
    let mut real = Real::new();
    real.put(SCRIPT_COUNT, &[0, 0]);
    real.put(MISSION, &[1]);
    assert!(!mark(), "nobody listens yet");
    start(real.base(), crate::own_memory::own);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(mark());
    std::thread::sleep(Duration::from_millis(500));
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("] MARK (yours)\r\n") && text.contains("where: in a mission; no objective on the screen"), "{text}");
    assert!(LOOKS.load(Relaxed) >= 2 && MARKS.load(Relaxed) == 1 && FINDINGS.load(Relaxed) == 0);
    ends();
    // (The watcher goes on reading until the process ends.)
    std::mem::forget(real);
}
