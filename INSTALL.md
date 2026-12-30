# Setting it up, step by step

Plan an hour or two. Most of that is waiting.

## 1. What the build needs

Your own copy of the game (version 1.0.2.1), an NVIDIA RTX card with **Resizable BAR** switched on in the BIOS, and:

| What | Where from |
|---|---|
| Git | <https://git-scm.com/download/win> |
| Rust | <https://rustup.rs> (the usual choices are right) |
| Visual Studio 2022 Build Tools, with "Desktop development with C++" | <https://visualstudio.microsoft.com/downloads/>, under "Tools for Visual Studio" |

Open a new PowerShell window afterwards, so that it finds them. About 25 GB of free space is needed. You do not need to install Tequila yourself: the setup fetches the official release 1.0.0 from [its own page](https://github.com/recompdev/tequila) and checks it.

## 2. Build it

Download this repository (green **Code** button, **Download ZIP**, unpack it) or clone it. Open PowerShell in its folder:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
```

```powershell
.\setup.ps1 -Game "D:\Games\My game"
```

Put your own folder there. If you already play with Tequila, add `-Tequila "D:\Tequila"`: then your saves, DLSS and Streamline are copied from there. The script

1. checks that everything is there,
2. fetches the official Tequila 1.0.0 and its source, and puts our changes on the source,
3. builds `tequila.exe` (add `-Fast` for a quicker build that runs a little slower),
4. puts it into the folder `port`, with Tequila's own launcher beside it,
5. makes the programs for your graphics card out of your own game (10 to 40 minutes), and then our changes to them (`port\tequila-sunrise\programs`, about a minute). `make-programs.log` in there says which could not be made, and why.

Run it again after you put in a new graphics card, because the programs are made for one kind of card.

It stops with a plain sentence if something is missing. You can run it again at any time.

## 3. Play

1. `PLAY.bat` opens Tequila's launcher.
2. The first time: look at the **Runtimes** page and get **DLSS** and **Streamline** there if they are missing.
3. Press **Play**.

- `PLAY.bat`: everything.
- `PLAY-NO-EXTRAS.bat`: the speed and picture fixes alone.

The first start prepares your card's programs. That can take half an hour. Your saves are a copy, in `port\data`: what you play here does not touch the ones of another Tequila.

## 4. Settings that make sense

| Card | Start with |
|---|---|
| 16 GB and more | High to ultra, DLSS ultra quality or quality |
| 12 GB | High, DLSS quality |
| 8 to 10 GB | Medium to high, textures one step lower, DLSS balanced |

Set the frame rate limit a little under your screen's refresh rate. Turn frame generation on only when you have 50 real frames or more.

## Updating

Get the new version of this repository and run `setup.ps1` again. Your saves and settings in `port\data` stay. Do not let the launcher in `port` update itself: that would put plain Tequila in the place of this build. Wait until this page names the new version.
