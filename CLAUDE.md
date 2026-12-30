# For Claude: setting this port up on somebody's PC

You are in a repository with changes for the native PC version of Tequila. The person wants to play. Read `INSTALL.md` first. It has the steps for people, and this file has what you need besides.

## Rules

- **Ask before you install anything** (Git, Rust, Build Tools). Say what it is, where it comes from and how large it is.
- **Never change or delete** the game's folder, the Tequila folder, saves or `settings.ini`. What this port makes goes into `port\`, `official\` and `source\` in this folder. The person's saves are copied into `port\data`, and the game saves there from then on: never delete that folder.
- **Never look for, download or point to game files**, keys or ready made packs. If the person has no copy of the game of their own, stop there.
- Do not change the BIOS, the driver, Windows or security settings yourself. Say what would help and let the person do it.
- Do not start the game yourself. Tell the person when it is ready.
- Do not post logs or upload files anywhere.

## Steps

1. Ask for the game's folder if it is not given, and whether there is a Tequila already (its saves, DLSS and Streamline are copied from there).
2. Check, and report what is missing:
   - `git`, `cargo`, and the C++ tools (`vswhere.exe -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64`).
   - An NVIDIA RTX card: `nvidia-smi --query-gpu=name,memory.total,driver_version --format=csv`. With a GTX, AMD or Intel card stop and say why (`README.md`, "Which cards").
   - Resizable BAR: `nvidia-smi -q -d MEMORY`, "BAR1 Memory Usage", Total. 256 MiB means it is off, or the card has none (RTX 20). Then Tequila starts its older engine and this port changes nothing: say so before the long build.
   - 25 GB of free space.
3. Run `.\setup.ps1 -Game "<folder>"`, with `-Tequila "<folder>"` if there is one. The build takes 10 to 60 minutes and the card's programs 10 to 40 more: run it in the background. `-Fast` is quicker. This script is new, and has not been run from start to end on a second PC: if a step fails, read it, mend it in this folder and go on.
4. Run `.\play.ps1 -ShowOnly` and tell the person in plain words what was picked for their PC (the lines "chosen for this PC").
5. Tell them to start `PLAY.bat` and press Play in the launcher, or `PLAY-NO-EXTRAS.bat` for the fixes without achievements, outfits, race boost and story watcher.

## When it goes wrong

| What you see | What to do |
|---|---|
| `git apply` fails | `source\` is not at the right commit or has CRLF line ends. With the person's yes delete `source\` and run `setup.ps1` again |
| No saves in the game | They were not found. Run `setup.ps1` again with `-Data` after the person says yes to removing the empty `port\data\7952987A` |
| The launcher offers an update | Not in `port`: it would put plain Tequila in the place of this build |
| `C1056: cannot update the time date stamp field` | A virus scanner held the file. Run `setup.ps1` again |
| `cargo` cannot find `link.exe` | The C++ tools are missing or incomplete |
| The game closes before it shows anything | Read the last 40 lines of `port\logs\tequila-native.log`. Then `.\play.ps1 -Processor off` |
| "Resizable BAR" in `port\logs\chosen.txt` | It is off in the BIOS. The person can switch it on, together with "Above 4G Decoding" |
| Slow or stuttering in the first minutes | Programs are still being prepared. The second session is better |
| It runs, but slower than plain Tequila | Compare the same place twice, then try `-Processor safe`, then `off`. Report both numbers |

## What is where

- `patches/tequila.patch`: our changes to files Tequila has. `new/`: files Tequila does not have.
- `setup.ps1` builds, `play.ps1` starts, `tools/pick-card.ps1` picks by card, memory, screen and processor.
- Every part has its own switch, a variable that begins with `LARP_X_`. They are set in `switches.txt`, in groups. `play.ps1` copies it to `port\tequila-sunrise\switches.txt` with what fits the PC behind it, and the game's library reads it there. Take a line out and that part is off.
- The switch for the processor work: `new/native/crates/tequila-pc/src/processor.rs`.
