# Tequila Sunrise: speed and picture fixes on top of Tequila

This is a set of changes for the **native PC version** of [Tequila](https://github.com/recompdev/tequila) by recompdev. Tequila makes a Windows program out of your own copy of the game. This project is made to let that program run faster and steadier. It also repairs parts of the picture and adds a few extras you can leave out.

**It is built on top of Tequila v1.0.0** (commit `e5ae11a`), and you play it from Tequila's own launcher. Without Tequila there would be nothing here. Tequila itself stands on the work of many others, and their names are in [ATTRIBUTION.md](ATTRIBUTION.md).

> **You need your own copy of the game.** There are no game files here and no help in finding any. Tequila itself is fetched from its own page by the setup.
> **NVIDIA RTX cards only.** For AMD Radeon cards look at other projects.
> Not affiliated with Rockstar Games, Take-Two, NVIDIA or Tequila. Single player only.

## What it does better

Each part was tried with and without on one PC. The numbers below are from benches there, against Tequila 0.7.1, on which most of this was made. Version 1.0.0 brought some of the same savings by itself, so the gain over it is smaller. A run side by side with plain Tequila has not been made, so there is no overall figure.

| | What it does |
|---|---|
| **Busy scenes** | The frame is prepared by six threads in place of five, and each step costs less: on a test bench draws take 36 % less processor time, lighting calls 29 to 50 % less |
| **Graphics card** | Passes that change nothing in the picture are left out, waits between jobs are exact, and small jobs start as soon as what they read is there |
| **Triangles nobody sees** | Compute throws them away before they are drawn, for buildings, people, plants and grass |
| **Loading while you drive** | Twelve loading threads, what the game waits for goes first, and pieces already unpacked are kept in memory. That copy takes 66 ms for 2 GB in place of 95 on the bench |
| **Frame generation** | Runs inside the frame's own order, so the card stands idle less |
| **Stutters** | Fewer from pictures, files and pipelines that were made in the middle of a frame |
| **Far trees and plants** | Tequila 1.0.0 draws finer models a third farther away. Here buildings, cars and people get that, and plants go by your draw distance alone, because their leaves cost 0.5 to 1.1 ms a frame. |
| **Picture** | Sharp textures at an angle on every surface, reflections with a ray for every pixel, and small things near you no longer vanish for one picture |
| **Story bugs** | 72 small repairs of the game's own mission scripts: spoken lines that never come, orders that go to the wrong person, trains that stand still, a partner who does not come when called |
| **Crashes** | Six repairs of places where the game itself can crash or hang |
| **Settings** | Several high and ultra levels that were quietly held back can be used |
| **Other PCs** | The start looks at your card, memory, screen and processor and picks what fits. A part that was never measured on your card takes turns with the old way, and only what is not slower stays |
| **Failed starts** | If a start does not reach the game, the next one runs with less of the processor work, all by itself |

The whole list is in [docs/WHAT-CHANGED.md](docs/WHAT-CHANGED.md).

### Measured numbers

All from **one PC**: RTX 5080 (16 GB), a 16 core Ryzen with 3D cache, 64 GB, 2560x1440, high and ultra settings, ray tracing on. Real frames only, generated ones are not counted.

Frames a second in play, from the time of every single frame:

| Session | Highest | Fastest tenth | Average | Middle | Slowest tenth | 1 % low | 0.1 % low | Lowest |
|---|---|---|---|---|---|---|---|---|
| DLSS ultra quality, free roaming | 101 | 90 | 71 | 71 | 59 | 45 | 32 | 51 |
| DLSS ultra quality, police shootouts | 103 | 93 | 69 | 71 | 54 | 36 | 22 | 43 |
| DLSS ultra quality, draw distance 125 % | 90 | 84 | 66 | 66 | 55 | 42 | 27 | 51 |
| Moved onto Tequila 1.0.0, first session, DLSS ultra quality, 125 % | 76 | 74 | 61 | 62 | 52 | 40 | 33 | 43 |
| Tequila 1.0.0, second session, plants made cheaper | 77 | 74 | 60 | 61 | 51 | 37 | 23 | 46 |
| Native 1440p without upscaling, first version | 64 | 63 | 53 | 54 | 46 | 31 | 17 | 45 |
| Native 1440p without upscaling, a later version | 85 | 73 | 60 | 60 | 51 | 39 | 24 | 47 |

- **Highest** and **lowest**: the best and the worst five seconds of the session.
- **Fastest** and **slowest tenth**: one frame in ten was at least this fast, or this slow or slower.
- **1 % low** and **0.1 % low**: the average of the slowest frames, one in a hundred and one in a thousand. These are the short stutters, so they can be under the lowest five seconds.
- Menus, the map and loading screens are left out, and so are the moments in which a setting was changed. A menu over the game runs at the cap of 144 fps, which would make the highest number look far better than play is. We checked what is left against DLSS, which is only told of frames that show the world: both counts agree to within 1 %.
- The first native session is only three minutes long and the two on 1.0.0 are nine and two, the others are 12 to 43 minutes.
- The first three rows and the native ones are the port on Tequila 0.7.1. 1.0.0 draws more (finer models farther away, leaf shapes in ray tracing) and some of our quicker programs had not come along. Most of them are back since those two sessions, and that has no session of its own yet.
- 2x frame generation was on for nearly all of the 125 % session and about a quarter of the shootouts. Generated frames are not in these numbers, but making them costs some real ones.

Please read them with care:

- They come from real play, so no two sessions show the same places.
- The newest parts (grass, steadier frame generation, loading order, story and crash repairs) are younger than these sessions, so they are not in the numbers.
- There is **no side by side test against plain Tequila**.
- That PC used about 750 changed programs for the graphics card. `setup.ps1` makes most of them on your PC, out of what it made from your own game and a file with our changes (`programs/programs.edits`). Some are too close to newly written ones to be told as changes, so they are left out and your gain on the graphics card will be somewhat smaller.
- **No other card has been tried.** The table below is what the code asks for, not what was seen.

## Which cards

| Card | What to expect |
|---|---|
| RTX 50, 40, 30 with Resizable BAR on | Everything your card can do is used |
| RTX 30 to 50 with Resizable BAR off | Tequila starts its older engine, and this port changes nothing there. Switch it on in the BIOS, together with "Above 4G Decoding" |
| RTX 20 | No Resizable BAR on these cards, so the same: use plain Tequila |
| 8 GB cards | Smaller buffers are picked by themselves. Keep textures and ray tracing moderate |
| GTX 10 and 16 | Cannot run it: they lack mesh shaders or fast ray tracing |
| AMD Radeon, Intel Arc | Not supported |

Processor: AVX2 is needed. With fewer than 16 threads the game keeps its own five threads that prepare a frame. Memory: 16 GB is the least, 32 GB is better.

## Is it safe?

There are no ready-made programs in here. It is source text that your own PC builds, its scripts never ask for administrator rights, and they change no Windows settings. You do not have to believe that: **[docs/SAFETY.md](docs/SAFETY.md)** says what it does on your PC and how to scan and check it yourself.

## Set it up

The short way, if you know your way around:

```powershell
.\setup.ps1 -Game "D:\Games\My game"
.\PLAY.bat
```

Step by step, with everything you need to install first: **[INSTALL.md](INSTALL.md)**.

### Let Claude do it

If you have [Claude Code](https://claude.com/claude-code), open it in this folder and paste this:

```text
Set this port up on my PC. Read CLAUDE.md and INSTALL.md first and follow them.
My own copy of the game is in: <game folder>
My Tequila, if I have one, is in: <folder with tequila-launcher.exe>
Check what is missing, tell me before you install anything, run setup.ps1, and fix what goes wrong.
Do not change my saves, my game folder or my Tequila folder. Tell me when I can start PLAY.bat.
```

## With or without the extras

| File | What starts |
|---|---|
| `PLAY.bat` | Tequila's launcher, with everything on. Press Play there |
| `PLAY-NO-EXTRAS.bat` | **The speed and picture fixes alone.** No achievements, no outfits menu, no race boost, no story watcher |

The extras: achievements with pop-ups, a menu of story and side mission outfits (F4), rivals in races that catch up with only 30 % of their usual boost, and a watcher that writes down when a mission hangs. **An outfit you put on is kept in your save.** A copy of your saves is made before every start (`port\save-copies`, the last ten).

## The processor switch

`processor.txt` lies beside your `settings.ini`. Its first line says how much of the processor work runs:

| Word | What runs |
|---|---|
| `auto` | Everything your processor has room for (the default) |
| `safe` | The cheaper steps only. The game's threads and their order stay as they are |
| `off` | Most of our processor work off, and Tequila's own job order too |

If a start never reaches the game, the next one goes one step down by itself. After a crash the next start leaves out one of the newer parts, and says which in `port\tequila-sunrise`: delete that file to have the part back. Write `auto` there again to go back. For one start only: `.\play.ps1 -Processor safe`. This was tested by holding one processor to 4, 6 and 8 cores, not on other processors.

## If something goes wrong

1. Try `PLAY-NO-EXTRAS.bat`, then `.\play.ps1 -Processor off`.
2. Look at the last lines of `port\logs\tequila-native.log`. `port\logs\chosen.txt` says what was picked for your PC.
3. Start plain Tequila (`official\tequila-launcher.exe`). If the fault is there too, it is not from here.

**Before you post a log, look through it:** it can have folder names with your Windows name in them.

To remove it, delete the folder. Your game and any other Tequila stay as they are. **What you played here is saved in `port\data`, so copy that first** if you want to keep it.

## Known limits

- The story repairs change how some missions run, so your saves can differ from the unrepaired game. `play.ps1` copies your saves before every start (`port\save-copies`, the last ten). To leave the repairs out, take the line `LARP_X_SCRIPT_REPAIRS` out of `switches.txt`.
- Tried on one PC only, and the way from an empty folder to a running game has not been tried on a second one. `setup.ps1` for Tequila 1.0.0 is new: its steps are the ones that PC was built with, but the script as a whole has not been run from start to end yet.
- The game must be version 1.0.2.1, as Tequila's native version asks for.
- Ray-traced shadows of lamps stay off: the game shows blocky squares there.
- A new graphics driver means the programs are prepared again, once.

## Licence

GPL-3.0-or-later, as Tequila: [LICENSE](LICENSE). You may use, change and share it under the same licence, and the credits have to stay.
