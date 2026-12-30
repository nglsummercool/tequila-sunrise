//! Whose own clothes something of the list stands for in what the title has stored: a small file beside the settings, so that the old ones can come back
//! after any number of starts. One line for each character: the character, the stored outfit's name, `own` and its old pieces, `stored` and what is there now.
use std::fmt::Write as _;
use std::path::Path;

pub(super) const FILE: &str = "my-old-clothes.txt";
/// Above so many lines those go whose old clothes stand in a later one too.
pub(super) const MOST: usize = 60;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Mine {
    pub(super) character: u32,
    pub(super) name: u32,
    pub(super) own: Vec<[u32; 2]>,
    pub(super) stored: Vec<[u32; 2]>,
}

fn of(line: &str) -> Option<Mine> {
    let number = |word: &str| u32::from_str_radix(word, 16).ok();
    let pieces = |word: &str| word.split(',').map(|pair| pair.split_once(':').and_then(|(a, b)| Some([number(a)?, number(b)?]))).collect::<Option<Vec<_>>>();
    match line.split_whitespace().collect::<Vec<_>>()[..] {
        [character, name, "own", own, "stored", stored] => Some(Mine { character: number(character)?, name: number(name)?, own: pieces(own)?, stored: pieces(stored)? }),
        _ => None,
    }
}

/// What was written down. None: it cannot be read, and must not be written over. Of one with lines that cannot be understood a copy is kept.
pub(super) fn read(file: &Path) -> Option<Vec<Mine>> {
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(e) => {
            tracing::warn!("dress: the old clothes ({}): {e}; nothing is stored in this run", file.display());
            return None;
        }
    };
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#'));
    let all: Vec<Option<Mine>> = lines.map(of).collect();
    if all.contains(&None) {
        let copy = file.with_extension("bad.txt");
        let done = std::fs::copy(file, &copy);
        tracing::warn!("dress: lines of {} cannot be understood: a copy is {} ({done:?})", file.display(), copy.display());
        done.ok()?;
    }
    Some(all.into_iter().flatten().collect())
}

/// Written beside it first, so that there is always a whole one.
pub(super) fn write(file: &Path, all: &[Mine]) -> std::io::Result<()> {
    let mut text = String::from("# The clothes your characters had before an outfit of the list was stored in their place. The first line of the list brings them back.\r\n");
    let pieces = |all: &[[u32; 2]]| all.iter().map(|[a, b]| format!("{a:08x}:{b:08x}")).collect::<Vec<_>>().join(",");
    for Mine { character, name, own, stored } in all {
        let _ = write!(text, "{character:08x} {name:08x} own {} stored {}\r\n", pieces(own), pieces(stored));
    }
    let new = file.with_extension("new");
    std::fs::write(&new, text)?;
    std::fs::rename(&new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_read_as_it_was_written_and_a_broken_line_loses_no_other() {
        let folder = std::env::temp_dir().join(format!("dress-mine-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(FILE);
        assert_eq!(read(&file), Some(Vec::new()), "there is none");
        let one = Mine { character: 0xc0de, name: 0x3db5_f65a, own: vec![[1, 2], [0xffff_ffff, 0]], stored: vec![[7, 8]] };
        let all = vec![one.clone(), Mine { character: 1, ..one }];
        write(&file, &all[..1]).unwrap();
        write(&file, &all).unwrap();
        assert_eq!(read(&file).as_ref(), Some(&all));
        let good = std::fs::read_to_string(&file).unwrap();
        for text in ["0000c0de 3db5f65a own 1:2", "x y own 1:2 stored 1:2", "1 2 own 1 stored 1:2"] {
            let text = format!("{good}{text}\r\n");
            std::fs::write(&file, &text).unwrap();
            assert_eq!(read(&file).as_ref(), Some(&all), "{text}");
            assert_eq!(std::fs::read_to_string(folder.join("my-old-clothes.bad.txt")).unwrap(), text);
        }
        write(&file, &[]).unwrap();
        assert_eq!(read(&file), Some(Vec::new()));
        // One that cannot be read (here: a folder in its place) is no empty one.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert_eq!(read(&file), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
