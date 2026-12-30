//! Every switch of frame generation: off, 2x, 3x and 4x, each to each, with DLSS at another size and a picture of another size in between. (Run 69 froze at
//! the change from 2x in line to 3x beside the next frame; no bench had ever made a change in play.)
//!
//! First as a model without a card, then with all of [`State`] on Windows' own device in software, in a process of its own. Nothing here comes near the real
//! card, and what stands is ended from outside, with the name of the switch.
use std::collections::VecDeque;
use std::process::Command;

use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE, WS_POPUP};
use windows::core::w;

use super::super::super::generate::tests::{SAID_LARGE, view_at};
use super::super::super::generate::{Inputs, Said};
use super::super::super::testgpu::{Gpu, committed};
use super::*;

/// Every change from one number of pictures between two of the engine's to another.
fn pairs() -> Vec<(u32, u32)> {
    (0..=3).flat_map(|from| (0..=3).filter(move |&to| to != from).map(move |to| (from, to))).collect()
}

// ---- Without a card -------------------------------------------------------------------------------------------------------------------------

/// How the queues wait for each other: as it was until run 69, that with [`reaches`] alone, and as it is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Rule {
    Before,
    Guarded,
    Now,
}

#[derive(Clone, Copy)]
enum Op {
    Waits(Mark),
    Says(Mark),
}

/// The queues of the screen, and what `show`, `gathers`, `goes_beside` and `lays` give them for a frame.
struct Model {
    rule: Rule,
    n: u64,
    last: [u64; 4],
    /// How far each fence is.
    come: [u64; 4],
    queues: [VecDeque<Op>; 4],
    /// The window has a queue of its own.
    own: Option<bool>,
    plain: Mark,
    read: [Mark; SETS],
    set: usize,
}

impl Model {
    fn new(rule: Rule) -> Model {
        Model { rule, n: 0, last: [0; 4], come: [0; 4], queues: Default::default(), own: None, plain: Mark::default(), read: Default::default(), set: 0 }
    }

    fn mark(&self, by: By) -> Mark {
        Mark { by, n: self.last[by as usize] }
    }

    fn says(&mut self, by: By) {
        self.n += 1;
        self.last[by as usize] = self.n;
        let mark = self.mark(by);
        self.queues[by as usize].push_back(Op::Says(mark));
    }

    fn waits(&mut self, who: By, mark: Mark) {
        let n = if self.rule == Rule::Before { Some(mark.n).filter(|&n| n != 0) } else { reaches(self.last[mark.by as usize], mark.n) };
        if let Some(n) = n {
            self.queues[who as usize].push_back(Op::Waits(Mark { n, ..mark }));
        }
    }

    /// Until run 69 every such number was taken for one of the window's fence.
    fn taken(&self, mark: Mark) -> Mark {
        if self.rule == Rule::Now { mark } else { Mark { by: By::Window, ..mark } }
    }

    /// The queues run as far as they can: whether one stands then.
    fn stands(&mut self) -> bool {
        loop {
            let mut went = false;
            for queue in &mut self.queues {
                while let Some(&op) = queue.front() {
                    match op {
                        Op::Waits(mark) if self.come[mark.by as usize] < mark.n => break,
                        Op::Waits(_) => {}
                        Op::Says(mark) => self.come[mark.by as usize] = mark.n,
                    }
                    queue.pop_front();
                    went = true;
                }
            }
            if !went {
                return self.queues.iter().any(|queue| !queue.is_empty());
            }
        }
    }

    /// A frame with `each` pictures before it, or shown as it is. Whether a queue stands after it. (One picture is made in line, more beside the next frame.)
    fn frame(&mut self, each: u32, made: bool) -> bool {
        let own = each > 1;
        if let Some(had) = self.own.filter(|&had| had != own) {
            // (The change of hands: the card is through with all the queues there are. [`Generated::begins_clean`] is left out: it has to do without.)
            self.says(By::Engine);
            if had {
                self.says(By::Window);
            }
            self.says(By::Beside);
            if self.stands() {
                return true;
            }
        }
        self.own = Some(own);
        let window = if own { By::Window } else { By::Engine };
        if each == 0 || !made {
            if own {
                self.says(By::Engine);
                self.waits(By::Window, self.mark(By::Engine));
            }
            self.waits(window, self.mark(By::Beside));
            self.says(window);
            if own {
                self.waits(By::Engine, self.mark(By::Window));
            }
            self.plain = self.mark(window);
        } else if !own {
            self.set = 0;
            self.waits(By::Engine, self.mark(By::Beside));
            // (What is made, and the first picture shown; the other goes the same way.)
            (0..3).for_each(|_| self.says(By::Engine));
            self.read[0] = self.mark(By::Engine);
        } else {
            self.set = (self.set + 1) % SETS;
            self.waits(By::Engine, self.mark(By::Beside));
            self.waits(By::Engine, self.taken(self.read[self.set]));
            self.says(By::Engine);
            self.waits(By::Beside, self.mark(By::Engine));
            self.waits(By::Beside, self.taken(self.plain));
            self.says(By::Beside);
            for _ in 0..=each {
                self.waits(By::Window, self.mark(By::Beside));
                self.says(By::Window);
            }
            self.read[self.set] = self.mark(By::Window);
        }
        self.stands()
    }
}

#[test]
fn no_switch_leaves_a_queue_waiting_for_a_number_nobody_sends() {
    for rule in [Rule::Before, Rule::Guarded, Rule::Now] {
        let mut stand = Vec::new();
        for (from, to) in pairs() {
            let mut model = Model::new(rule);
            // (The last one before the change is a menu's: as run 69 had it, whose window had shown plain frames from the engine's queue.)
            assert!(!(0..7).any(|i| model.frame(from, i != 6)), "{rule:?}: {from} stands by itself");
            if (0..12).any(|i| model.frame(to, i != 5)) {
                stand.push((from, to));
            }
        }
        // (The model knows run 69's freeze, 1 to 2, and says that off to 3x would have done the same.)
        let known: &[(u32, u32)] = if rule == Rule::Before { &[(0, 2), (0, 3), (1, 2), (1, 3)] } else { &[] };
        assert_eq!(stand, known, "{rule:?}");
    }
}

#[test]
fn a_number_nobody_was_given_is_not_waited_for() {
    assert_eq!((reaches(0, 0), reaches(0, 7), reaches(5, 7), reaches(7, 5)), (None, None, Some(5), Some(5)));
}

// ---- The queues on Windows' own device ------------------------------------------------------------------------------------------------------

const LONG: Duration = Duration::from_secs(10);

fn computes(device: &ID3D12Device) -> ID3D12CommandQueue {
    // SAFETY: a plain creation.
    unsafe { device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, ..Default::default() }) }.unwrap()
}

/// An empty list on this queue.
fn goes(air: &mut Air, gpu: &Gpu, queue: &ID3D12CommandQueue, by: By) {
    let n = air.opened(&gpu.device, by == By::Beside).unwrap();
    air.fly(n, queue, by).unwrap();
}

/// The very wait of run 69: the last frame the engine's queue showed, looked for on the fence of a window's queue that was made a moment ago.
#[test]
fn a_number_of_the_engines_is_not_waited_for_on_the_windows_fence() {
    let Some(gpu) = Gpu::warp() else { return };
    let beside = computes(&gpu.device);
    let mut air = Air::new(&gpu.device).unwrap();
    (0..5).for_each(|_| goes(&mut air, &gpu, &gpu.queue, By::Engine));
    air.behind(&beside, Mark { by: By::Window, n: air.last[By::Engine as usize] }).unwrap();
    goes(&mut air, &gpu, &beside, By::Beside);
    let stands = air.comes_to(&[air.mark(By::Beside)], LONG);
    if stands.is_some() {
        let _ = air.lets_all_go([Some(&gpu.queue), None, Some(&beside), None], LONG);
    }
    assert_eq!(stands, None, "{}", air.line());
}

#[test]
fn queues_that_stand_are_let_go_and_go_on() {
    let Some(gpu) = Gpu::warp() else { return };
    let beside = computes(&gpu.device);
    let mut air = Air::new(&gpu.device).unwrap();
    goes(&mut air, &gpu, &gpu.queue, By::Engine);
    // SAFETY: a fence and a queue of the test's own. (Nobody ever sends that.)
    unsafe { beside.Wait(&air.fences[By::Window as usize], 1 << 40) }.unwrap();
    goes(&mut air, &gpu, &beside, By::Beside);
    air.after(&gpu.queue, By::Beside).unwrap();
    goes(&mut air, &gpu, &gpu.queue, By::Engine);
    let queues = [Some(&gpu.queue), None, Some(&beside), None];
    assert_eq!(air.settles(queues, Duration::from_millis(200)).unwrap().map(|mark| mark.by), Some(By::Engine));
    assert!(air.lets_all_go(queues, LONG).unwrap(), "{}", air.line());
    // And all is as before: more lists than there are places, and each queue behind the other.
    for _ in 0..2 * IN_THE_AIR {
        goes(&mut air, &gpu, &beside, By::Beside);
        air.after(&gpu.queue, By::Beside).unwrap();
        goes(&mut air, &gpu, &gpu.queue, By::Engine);
    }
    assert_eq!(air.settles(queues, LONG), Ok(None), "{}", air.line());
}

// ---- All of it, in play form ----------------------------------------------------------------------------------------------------------------

/// What is read from the environment once, as run 69 had it. (Streamline is not there, so that nobody steps in for us.)
const PLAY: [(&str, &str); 5] =
    [("LARP_X_FG_DIRECT", "1"), ("LARP_X_FG_INLINE", "1"), ("LARP_X_FG_OWN", "1"), ("LARP_PC_RENDER_OVERLAP_GENERATED", "0"), ("LARP_NATIVE_STREAMLINE", "0")];
const NOT_IN_PLAY: [&str; 9] = [
    "LARP_PRESENT_QUEUE",
    "LARP_PRESENT_UNLOCKED",
    "LARP_SWAP_BUFFERS",
    "LARP_PC_RENDER_BESIDE",
    "LARP_PC_RENDER_OVERLAP",
    "LARP_OVERLAP_DLSS",
    "LARP_X_FG_LINE",
    "LARP_X_FG_AHEAD",
    "LARP_XESS_FG",
];
const ALONE: &str = "TEQUILA_SWITCH_ALONE";
/// No frame takes so long, not even one with which the card stands and is let go ([`PATIENCE`], twice).
const LIMIT: Duration = Duration::from_secs(25);

/// What is tried now, and since when.
static AT: Mutex<(String, Option<Instant>)> = Mutex::new((String::new(), None));

/// True in a process that has only this test. Else it is run there, and has to pass.
fn is_alone(test: &str) -> bool {
    if std::env::var(ALONE).is_ok_and(|v| v == "1") {
        std::thread::spawn(|| {
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let (what, since) = lock(&AT).clone();
                if since.is_some_and(|since| since.elapsed() > LIMIT) {
                    eprintln!("HANGS: {what}");
                    // SAFETY: this process, which is the test's own. (Whoever stands may have any lock, so nothing is asked of anybody.)
                    let _ = unsafe { TerminateProcess(GetCurrentProcess(), 101) };
                }
            }
        });
        return true;
    }
    let name = format!("{}::{test}", module_path!().split_once("::").unwrap().1);
    let mut run = Command::new(std::env::current_exe().unwrap());
    run.args([name.as_str(), "--exact", "--nocapture", "--test-threads=1"]).envs(PLAY).env(ALONE, "1");
    NOT_IN_PLAY.iter().for_each(|name| _ = run.env_remove(name));
    let ran = run.output().unwrap();
    let says = String::from_utf8_lossy(&ran.stdout) + String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success() && says.contains("1 passed"), "{says}");
    println!("{says}");
    false
}

/// What the player has chosen.
#[derive(Clone, Copy, PartialEq)]
struct Chosen {
    each: u32,
    /// DLSS's level: which of [`LEVELS`] it draws at.
    level: usize,
    /// The picture's size: which of [`SIZES`].
    size: usize,
}

const SIZES: [[u32; 2]; 2] = [[96, 54], [128, 72]];
const LEVELS: [[u32; 2]; 2] = [[48, 27], [64, 36]];
/// Frames between two changes: more than there are sets of pictures, twice.
const STAYS: u64 = 10;
const RING: u64 = 4;

impl std::fmt::Display for Chosen {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let ([w, h], [dw, dh]) = (SIZES[self.size], LEVELS[self.level]);
        let each = ["off", "2x", "3x", "4x"][self.each as usize];
        write!(f, "{each} ({w}x{h}, DLSS at {dw}x{dh})")
    }
}

/// Every change of [`pairs`], and behind each of them another level of DLSS and, now and then, a picture of another size.
fn walk() -> Vec<Chosen> {
    let mut all = vec![Chosen { each: 0, level: 0, size: 0 }];
    for (i, (from, to)) in pairs().into_iter().enumerate() {
        let mut goes = |change: &dyn Fn(&mut Chosen)| {
            let last = all[all.len() - 1];
            let mut next = last;
            change(&mut next);
            if next != last {
                all.push(next);
            }
        };
        goes(&|c| c.each = from);
        goes(&|c| c.each = to);
        goes(&|c| c.level = 1 - c.level);
        if i % 3 == 2 {
            goes(&|c| c.size = 1 - c.size);
        }
    }
    all
}

#[test]
fn the_walk_has_every_switch() {
    let went: Vec<_> = walk().windows(2).map(|w| (w[0].each, w[1].each)).collect();
    assert!(pairs().iter().all(|pair| went.contains(pair)));
}

struct Unseen;

impl Shots for Unseen {
    fn wants(&self, _: u64) -> bool {
        false
    }
    fn take(&self, _: u64, _: Taken) {
        unreachable!()
    }
}

/// One window for all of it, as in play: other buffers only come if the last ones have really gone.
fn window(_: [u32; 2]) -> Option<usize> {
    static ONE: OnceLock<usize> = OnceLock::new();
    Some(*ONE.get_or_init(|| {
        // SAFETY: a plain creation, with a class of the system's.
        let made = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 128, 72, None, None, None, None) };
        made.unwrap().0 as usize
    }))
}

/// The engine's side: a list for each frame, and the card no more than two frames behind.
struct Play {
    screen: Screen,
    gpu: Gpu,
    lists: Vec<(ID3D12CommandAllocator, ID3D12GraphicsCommandList)>,
    fence: ID3D12Fence,
    n: u64,
    /// Depth and movements for each of [`LEVELS`].
    copies: Vec<Arc<Copies>>,
    _held: (Vec<Arc<Tex>>, [ID3D12Resource; 2]),
}

impl Play {
    fn new() -> Option<Play> {
        const BYTES: u64 = 4 << 20;
        let gpu = Gpu::warp()?;
        NOBODY.store(true, Relaxed);
        generate::offered(Ok((3, 3)));
        generate::ask_generator(Some(1));
        let textures = Arc::new(Textures::new(&gpu.device).unwrap());
        // (Two pictures and two interfaces of each size, which take turns.)
        let make = |size: usize, turn: usize, over: usize| {
            let [w, h] = SIZES[size];
            textures.of(Play::object(size, turn, over), &[3, 0, 0, 0, w, 0, h, 1 | 1 << 16, [24, 28][over], 1, 0, 0, 5, 0]).unwrap()
        };
        let held: Vec<_> = (0..8).map(|i| make(i & 1, i >> 1 & 1, i >> 2)).collect();
        let copies = LEVELS.map(|size| {
            let texture = |format| generate::texture(&gpu.device, &generate::plain(size, format, D3D12_RESOURCE_FLAG_NONE)).unwrap();
            Arc::new(Copies::for_tests(texture(DXGI_FORMAT_R32_FLOAT), texture(DXGI_FORMAT_R16G16_FLOAT)))
        });
        let work = [(); 2].map(|()| committed(&gpu.device, D3D12_HEAP_TYPE_DEFAULT, BYTES, D3D12_RESOURCE_FLAG_NONE));
        // SAFETY: lists of the test's own, each run again only when the card is through with it; what they copy is kept with them.
        let (lists, fence) = unsafe {
            let lists = (0..RING).map(|_| {
                let a: ID3D12CommandAllocator = gpu.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let l: ID3D12GraphicsCommandList = gpu.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &a, None).unwrap();
                l.CopyBufferRegion(&work[1], 0, &work[0], 0, BYTES);
                l.Close().unwrap();
                (a, l)
            });
            (lists.collect(), gpu.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap())
        };
        let screen = Screen::new(&gpu.device, gpu.queue.clone(), textures, Box::new(Unseen), window, |_| Vec::new()).unwrap();
        Some(Play { screen, gpu, lists, fence, n: 0, copies: copies.into(), _held: (held, work) })
    }

    fn object(size: usize, turn: usize, over: usize) -> usize {
        0x1000 * (1 + size + 2 * turn + 4 * over)
    }

    /// One frame. `menu`: nothing was made as large as the screen for it.
    fn frame(&mut self, what: &str, now: Chosen, menu: bool) {
        self.n += 1;
        let n = self.n;
        *lock(&AT) = (format!("{what}, frame {n}"), Some(Instant::now()));
        generate::ask(now.each);
        // SAFETY: a list the card is through with, a fence of ours, and pictures that are there for the call.
        unsafe {
            if n > 2 {
                // (As the engine waits: for as long as it takes. If that is for good, [`is_alone`] ends it.)
                self.fence.SetEventOnCompletion(n - 2, Default::default()).unwrap();
            }
            let at = Instant::now();
            self.gpu.queue.ExecuteCommandLists(&[Some(self.lists[(n % RING) as usize].1.cast().unwrap())]);
            self.gpu.queue.Signal(&self.fence, n).unwrap();
            tickhold::sent(&self.gpu.queue, at);
            if now.each > 0 && !menu {
                let render = LEVELS[now.level];
                let said = Said { render, vectors_size: render, ..SAID_LARGE };
                let view = Some(view_at(n as f32 * 0.1));
                generate::recorded(1 << 43 | n, Inputs { copies: self.copies[now.level].clone(), moves: true, said, view, consumed: Default::default() });
                generate::ran(1 << 43 | n);
            }
            let objects = [0, 1].map(|over| Play::object(now.size, (n & 1) as usize, over));
            let planes = [0, 1].map(|i| Plane { token: 0, count: 1, resources: &objects[i], part: [0; 2], colours: 0, rest: [0; 7] });
            self.screen.show(2, planes.as_ptr());
        }
        std::thread::sleep(Duration::from_millis(6));
    }
}

/// A process of its own changes from each to each, with frames of a menu in between, and every frame comes through in time and is shown.
#[test]
fn every_switch_of_frame_generation_goes_through_in_play() {
    if !is_alone("every_switch_of_frame_generation_goes_through_in_play") {
        return;
    }
    let Some(mut play) = Play::new() else { return };
    let (mut last, mut made) = (None::<Chosen>, 0);
    for now in walk() {
        let what = last.map_or_else(|| format!("the start, {now}"), |last| format!("{last} -> {now}"));
        for i in 0..STAYS {
            play.frame(&what, now, i == 6);
        }
        let s = lock(&play.screen.0);
        assert!(s.whys.is_empty(), "{what}: {:?}", s.whys);
        assert_eq!(s.shown, play.n, "{what}");
        // (That it goes on is not enough: nothing may have stood on the way.)
        assert!(!s.generated.no_queue && generate::wanted() == Ok(now.each), "{what}: the card stood, and was let go: {:?}", generate::wanted());
        // (One picture in line on the engine's queue, more beside the next frame: else this tries something else than play.)
        assert_eq!((s.presents.is_some(), now.each > 1 && s.beside.is_none()), (now.each > 1, false), "{what}");
        assert_eq!(s.generated.made() > made, now.each > 0, "{what}: {} pictures made, {made} before", s.generated.made());
        made = s.generated.made();
        last = Some(now);
    }
    // SAFETY: a plain question.
    unsafe { play.gpu.device.GetDeviceRemovedReason() }.unwrap();
    println!("{} switches, {} frames, {made} pictures made", walk().len() - 1, play.n);
}

/// Should queues ever wait for each other in some other way right after a change: the frame after sees it, lets them go, and generated pictures end instead of
/// the game.
#[test]
fn a_change_that_stands_ends_generated_pictures_and_not_the_game() {
    if !is_alone("a_change_that_stands_ends_generated_pictures_and_not_the_game") {
        return;
    }
    let Some(mut play) = Play::new() else { return };
    let now = Chosen { each: 2, level: 0, size: 0 };
    (0..STAYS).for_each(|_| play.frame("3x", now, false));
    assert_eq!(generate::wanted(), Ok(2));
    {
        let mut s = lock(&play.screen.0);
        let beside = s.beside.clone().expect("a queue beside the engine's");
        // SAFETY: a queue and a fence of the screen's. (Nobody ever sends that.)
        unsafe { beside.Wait(&s.air.fences[By::Window as usize], 1 << 40) }.unwrap();
        s.unproved = PROVED;
    }
    let began = Instant::now();
    (0..2).for_each(|_| play.frame("3x that stands", now, false));
    assert!(began.elapsed() > PATIENCE, "it did not stand: {:?}", began.elapsed());
    assert!(generate::wanted().is_err());
    (0..2 * STAYS).for_each(|_| play.frame("3x that stood", now, false));
    // (The one that saw it is not shown.)
    let s = lock(&play.screen.0);
    assert_eq!((s.shown, s.whys.values().sum::<u64>()), (play.n - 1, 1), "{:?}", s.whys);
    drop(s);
    // And another choice after it is taken as ever.
    for each in [0, 1, 3, 0] {
        (0..STAYS).for_each(|_| play.frame("after it stood", Chosen { each, ..now }, false));
    }
    let s = lock(&play.screen.0);
    assert_eq!((s.shown, s.whys.values().sum::<u64>()), (play.n - 1, 1), "{:?}", s.whys);
}
