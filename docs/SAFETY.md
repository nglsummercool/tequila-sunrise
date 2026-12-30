# Is it safe? Check it yourself

You should not have to take our word for it. This page says what is in here, what it does to your PC, and how to look for yourself.

## What is in here

- **No ready-made programs.** There is no `.exe` and no `.dll`. You get source text, and `setup.ps1` builds the game's program from it on your own PC.
- **15 small files that are not text:** 11 programs for the graphics card (`.dxil`) and 4 lists of what they read (`.bindings`). A program like that runs on the graphics card and can only read and write what the game hands it. It cannot open files or use the internet.
- **Everything else can be read:** Rust, HLSL, PowerShell, one C# file, two short `.bat` files that only start `play.ps1`, and one patch file with our changes to Tequila.

## What it does on your PC

| | |
|---|---|
| **Internet** | `setup.ps1` fetches two things, both from [Tequila's own page](https://github.com/recompdev/tequila): the official release, which is refused if its SHA-256 is not the expected one, and the source at one fixed commit. While building, Rust's `cargo` also fetches the libraries Tequila lists in its `Cargo.lock`. The code we added has no internet calls. Tequila and its launcher have their own, and we did not change those |
| **Administrator** | Our scripts never ask for it. If one that claims to be ours does, stop. (The build tools in [INSTALL.md](../INSTALL.md) are Microsoft's and others', and Windows does ask when you install those) |
| **Windows settings** | None are changed: no registry, no firewall, no antivirus, no tasks at start-up. `-ExecutionPolicy Bypass` in the `.bat` files counts for that one start only |
| **Your saves** | They are copied, and the original stays where it is. `play.ps1` makes another copy before each start and keeps the last ten |
| **Your game files** | Only read. The changes are made in memory while the game runs |
| **Keys** | Two keys are looked at, F2 (records a moment for measuring) and Insert (marks a story bug), and they only count while the game is in front |

## How to check

1. **Read the scripts first.** `setup.ps1`, `play.ps1` and `programs/make-programs.ps1` are what you start yourself, and they are short.
2. **Scan the folder with Windows Defender.** Right-click it and pick "Scan with Microsoft Defender", or in PowerShell, from inside the folder:
   ```powershell
   & "$env:ProgramFiles\Windows Defender\MpCmdRun.exe" -Scan -ScanType 3 -File "$PWD" -DisableRemediation
   ```
3. **Use a second scanner** such as [VirusTotal](https://www.virustotal.com). It shares what you upload with other companies, so never send it your saves or anything from the game.
4. **Scan again after building**, this time the `port` folder.
5. **Rebuild the graphics programs.** Seven of the 11 have their exact `dxc` command at the top of their source: `lamps_join.hlsl`, `parts.hlsl`, `screen.hlsl` and `shrink.hlsl` in `native/crates/tequila-pc/shaders`, once the setup has put the source together. The other four, in `programs/own`, come out of `make-pack`. `dxc -dumpbin <file>` lists what is inside any of them.
6. **Ask an AI or somebody who can code.** "Read this project and tell me whether anything in it could harm my PC or send my data somewhere" is a good start.

## What we checked

- Windows Defender found nothing in this folder (30 December 2026).
- We rebuilt the seven graphics programs from their sources. Two came out the same to the byte. In the other five only the compiler's version stamp and the checksum differ.

## What we cannot promise

- **Nobody outside this project has checked it.** A clean scan is a good sign and no proof.
- **A false alarm is possible.** The program you build loads the game and changes it in memory, and some scanners do not like that. Do not switch your antivirus off for it. Look at what it names, and if you are not sure, leave it.
- **Get it only from this page.** A ready-made `.exe` of this from anywhere else is not from us.

Found something that looks wrong? Open an issue and say which file and line.
