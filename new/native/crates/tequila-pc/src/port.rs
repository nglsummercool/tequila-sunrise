//! Our switches when no start script sets them: the file `tequila-sunrise\switches.txt` beside the folder of the program (or in it). So the build runs whole from
//! Tequila's own launcher, or from any other start.
//!
//! A line is `NAME = value`; what the environment has already goes before it (the launcher's Debug tab, a start script). `{home}` stands for the folder of the
//! file. `#` begins a remark. Behind `[unless some-file.txt | what it is]` stand the lines of a part that is new or dear to take back: they count as long as that
//! file is not in the folder. `[always]` ends such a part.
//!
//! AFTER A CRASH: a run that ends with one, or with the card gone, leaves [`ENDED`] in the folder. The next start then switches the first part off that is still on,
//! in the order of the file, by making its file with the reason in it. One part at a time; to have it back, delete its file.
//!
//! `LARP_X_PORT=0`: the file is not read.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const FOLDER: &str = "tequila-sunrise";
const FILE: &str = "switches.txt";
const ENDED: &str = "ended-badly.txt";
const SEEN: &str = "ended-badly-last.txt";

/// What was done, for the log: it is not there yet when the switches are set.
static SAID: OnceLock<Vec<String>> = OnceLock::new();
static HOME: OnceLock<PathBuf> = OnceLock::new();

/// Before anything of ours asks the environment, and before there is a second thread.
pub(crate) fn begins() {
    if std::env::var("LARP_X_PORT").is_ok_and(|v| matches!(v.trim(), "0" | "off")) {
        return;
    }
    let Some(home) = std::env::current_exe().ok().and_then(|exe| home_of(exe.parent()?)) else { return };
    let mut said = Vec::new();
    for (name, value) in switches(&home, |name| std::env::var_os(name).is_some(), &mut said) {
        // SAFETY: the process has this one thread so far.
        unsafe { std::env::set_var(name, value) };
    }
    let _ = SAID.set(said);
    let _ = HOME.set(home);
}

/// Once there is a log.
pub(crate) fn tells() {
    SAID.get().into_iter().flatten().for_each(|line| tracing::info!("our switches: {line}"));
}

/// The run ends with a crash or without the card. (Little is sure by now: a file, and nothing else.)
pub(crate) fn crashed(what: &str) {
    if let Some(home) = HOME.get() {
        let _ = std::fs::write(home.join(ENDED), what);
    }
}

fn home_of(program: &Path) -> Option<PathBuf> {
    [program.parent().map(|above| above.join(FOLDER)), Some(program.join(FOLDER))].into_iter().flatten().find(|home| home.join(FILE).is_file())
}

/// A part of the file: the file that switches it off and what it is, or `None` for what always counts; and its lines.
struct Part<'a> {
    unless: Option<(&'a str, &'a str)>,
    lines: Vec<(&'a str, &'a str)>,
}

fn parts<'a>(text: &'a str, said: &mut Vec<String>) -> Vec<Part<'a>> {
    let mut parts = vec![Part { unless: None, lines: Vec::new() }];
    for (n, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(head) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let head = head.trim();
            let unless = head.strip_prefix("unless ").map(|rest| {
                let (file, what) = rest.split_once('|').unwrap_or((rest, rest));
                (file.trim(), what.trim())
            });
            // (A name of a file and no way to somewhere else.)
            let sound = unless.is_none_or(|(file, _)| !file.is_empty() && !file.contains(['/', '\\', ':']) && file.ends_with(".txt"));
            if (unless.is_none() && head != "always") || !sound {
                said.push(format!("line {}: nobody knows what `{line}` means, what stands behind it is left out", n + 1));
                parts.push(Part { unless: Some(("", "")), lines: Vec::new() });
                continue;
            }
            parts.push(Part { unless, lines: Vec::new() });
            continue;
        }
        match line.split_once('=').map(|(name, value)| (name.trim(), value.trim())) {
            Some((name, value)) if ours(name) && !value.is_empty() => parts.last_mut().expect("there is one from the start").lines.push((name, value)),
            _ => said.push(format!("line {}: `{line}` is no switch", n + 1)),
        }
    }
    parts.retain(|part| part.unless != Some(("", "")));
    parts
}

fn ours(name: &str) -> bool {
    ["LARP_", "TEQUILA_"].iter().any(|start| name.strip_prefix(start).is_some_and(|rest| !rest.is_empty())) && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// What the file in `home` sets, where `there` does not know the name yet.
fn switches(home: &Path, there: impl Fn(&str) -> bool, said: &mut Vec<String>) -> Vec<(String, String)> {
    let text = match std::fs::read_to_string(home.join(FILE)) {
        Ok(text) => text,
        Err(why) => {
            said.push(format!("{FILE} cannot be read: {why}"));
            return Vec::new();
        }
    };
    let parts = parts(&text, said);
    let off = |file: &str| home.join(file).exists();
    if let Ok(why) = std::fs::read_to_string(home.join(ENDED)) {
        match parts.iter().filter_map(|part| part.unless).find(|(file, _)| !off(file)) {
            Some((file, what)) => match std::fs::write(home.join(file), format!("The last run ended badly with this on: {what}.\r\n{why}\r\nDelete this file to have it back.\r\n")) {
                Ok(()) => said.push(format!("the last run ended badly ({why}): from now on without {what} ({file})")),
                Err(e) => said.push(format!("the last run ended badly ({why}), and {file} cannot be made: {e}")),
            },
            None => said.push(format!("the last run ended badly ({why}), and no part is left that could be switched off")),
        }
        let _ = std::fs::rename(home.join(ENDED), home.join(SEEN));
    }
    let folder = home.to_string_lossy();
    let (mut set, mut before) = (Vec::<(String, String)>::new(), 0);
    for part in &parts {
        if let Some((file, what)) = part.unless
            && off(file)
        {
            said.push(format!("off: {what} ({file})"));
            continue;
        }
        for &(name, value) in &part.lines {
            if there(name) {
                before += 1;
                continue;
            }
            let value = value.replace("{home}", &folder);
            match set.iter_mut().find(|(known, _)| known == name) {
                Some(known) => known.1 = value,
                None => set.push((name.into(), value)),
            }
        }
    }
    said.push(format!("{} set by {}, {before} were set before", set.len(), home.join(FILE).display()));
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str, text: &str) -> Home {
            let at = std::env::temp_dir().join(format!("port-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&at);
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join(FILE), text).unwrap();
            Home(at)
        }

        fn set(&self, there: &[&str]) -> (Vec<(String, String)>, Vec<String>) {
            let mut said = Vec::new();
            (switches(&self.0, |name| there.contains(&name), &mut said), said)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const TEXT: &str = "\u{feff}# ours\r\nLARP_X_ONE = 1\r\nLARP_X_WAY = {home}\\programs\r\n[unless two-off.txt | the second]\r\nLARP_X_TWO = 2+3, 4\r\n[unless three-off.txt | the third]\r\nLARP_X_THREE = 3\r\nLARP_X_ONE = 3\r\n[always]\r\nLARP_X_LAST = on\r\n";

    fn names(set: &[(String, String)]) -> Vec<&str> {
        set.iter().map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn a_file_of_switches_is_read_and_what_is_set_already_stays() {
        let home = Home::new("read", TEXT);
        let (set, said) = home.set(&[]);
        assert_eq!(names(&set), ["LARP_X_ONE", "LARP_X_WAY", "LARP_X_TWO", "LARP_X_THREE", "LARP_X_LAST"], "{said:?}");
        assert_eq!(set[0].1, "3", "the later line has the last word");
        assert_eq!(set[1].1, format!("{}\\programs", home.0.display()));
        assert_eq!(set[2].1, "2+3, 4");
        let (set, said) = home.set(&["LARP_X_ONE", "LARP_X_LAST"]);
        assert_eq!(names(&set), ["LARP_X_WAY", "LARP_X_TWO", "LARP_X_THREE"]);
        assert!(said.last().unwrap().contains("3 were set before"), "{said:?}");
    }

    #[test]
    fn a_crash_takes_one_part_away_at_a_time() {
        let home = Home::new("crash", TEXT);
        for (without, left) in [(vec!["LARP_X_TWO"], 4), (vec!["LARP_X_TWO", "LARP_X_THREE"], 3), (vec!["LARP_X_TWO", "LARP_X_THREE"], 3)] {
            std::fs::write(home.0.join(ENDED), "a crash at place").unwrap();
            let (set, said) = home.set(&[]);
            assert!(set.len() == left && without.iter().all(|gone| !names(&set).contains(gone)), "{set:?} {said:?}");
            // (Told once: the start behind it takes nothing more.)
            assert!(!home.0.join(ENDED).exists() && home.0.join(SEEN).exists());
            assert_eq!(home.set(&[]).0, set);
        }
        std::fs::remove_file(home.0.join("two-off.txt")).unwrap();
        assert!(names(&home.set(&[]).0).contains(&"LARP_X_TWO"), "back when its file is gone");
    }

    #[test]
    fn what_nobody_knows_is_left_out_and_said() {
        let home = Home::new("odd", "PATH = C:\\\nLARP_X_A =\nLARP_x = 1\n[unless ..\\a.txt | way out]\nLARP_X_B = 1\n[never]\nLARP_X_C = 1\n[always]\nLARP_X_D = 1\n");
        let (set, said) = home.set(&[]);
        assert_eq!(names(&set), ["LARP_X_D"], "{said:?}");
        assert_eq!(said.len(), 3 + 2 + 1, "{said:?}");
        assert!(Home::new("none", "").set(&[]).0.is_empty());
    }

    #[test]
    fn the_folder_stands_beside_that_of_the_program_or_in_it() {
        let home = Home::new("where", "");
        let program = home.0.join("native");
        assert_eq!(home_of(&program), None);
        for at in [program.join(FOLDER), home.0.join(FOLDER)] {
            std::fs::create_dir_all(&at).unwrap();
            assert_eq!(home_of(&program), None, "without the file there is none");
            std::fs::write(at.join(FILE), "LARP_X_A = 1").unwrap();
            assert_eq!(home_of(&program), Some(at.clone()));
            std::fs::remove_file(at.join(FILE)).unwrap();
        }
    }
}
