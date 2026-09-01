//! The spelling dictionary: built from the word lists the machine already
//! has (as Open Project builds its own), cached in the config folder, and
//! loaded off the main thread at start. Until it lands nothing is marked.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use adk_core::spelling::Dictionary;

static DICTIONARY: OnceLock<RwLock<Dictionary>> = OnceLock::new();

fn cache_path() -> Option<PathBuf> {
    Some(crate::settings::config_root()?.join("dictionary.txt"))
}

fn sources() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = [
        "/usr/share/dict/words",
        "/usr/share/dict/american-english",
        "/usr/share/dict/british-english",
        "/usr/share/dict/web2",
        "/usr/share/dict/cracklib-small",
    ]
    .iter()
    .map(PathBuf::from)
    .filter(|p| alterion_fs::path_exists(p))
    .collect();
    for directory in ["/usr/share/hunspell", "/usr/share/myspell/dicts", "/usr/share/myspell"] {
        let Ok(entries) = alterion_fs::read_dir(directory) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if name.ends_with(".dic") && name.starts_with("en") {
                found.push(path);
            }
        }
    }
    // Open Project's downloaded dictionaries, when it has fetched some.
    if let Some(root) = crate::settings::config_root()
        && let Some(parent) = root.parent()
        && let Ok(entries) = alterion_fs::read_dir(parent.join("alterion-open-project").join("dictionaries"))
    {
        found.extend(entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "dic")));
    }
    found
}

fn words_from(path: &Path) -> Vec<String> {
    let Ok(text) = alterion_fs::read_to_string(path) else { return Vec::new() };
    let dic = path.extension().is_some_and(|e| e == "dic");
    text.lines()
        .skip(usize::from(dic))
        .map(|line| line.split('/').next().unwrap_or(line).trim())
        .filter(|w| w.len() >= 2 && w.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-'))
        .map(str::to_lowercase)
        .collect()
}

fn assemble() -> Vec<String> {
    let mut words: HashSet<String> = HashSet::new();
    for source in sources() {
        words.extend(words_from(&source));
    }
    let mut words: Vec<String> = words.into_iter().collect();
    words.sort_unstable();
    if !words.is_empty()
        && let Some(path) = cache_path()
        && let Some(parent) = path.parent()
        && alterion_fs::create_dir_all(parent).is_ok()
    {
        let _ = alterion_fs::write(&path, words.join("\n"));
    }
    words
}

/// Build or read the dictionary on a thread of its own, with the words the
/// user added.
#[cfg(not(target_family = "wasm"))]
pub fn load_in_background(added: Vec<String>) {
    std::thread::Builder::new().name("dictionary".into()).spawn(move || load(added)).ok();
}

/// The browser build has no threads and no word lists of the machine's, so
/// the dictionary is whatever the page's disk has cached plus the words the
/// user added, read at once. With neither, nothing is marked.
#[cfg(target_family = "wasm")]
pub fn load_in_background(added: Vec<String>) {
    load(added);
}

fn load(added: Vec<String>) {
    let cached = cache_path().and_then(|p| alterion_fs::read_to_string(p).ok()).filter(|t| !t.trim().is_empty());
    let words: Vec<String> = match cached {
        Some(text) => text.lines().map(String::from).collect(),
        None if cfg!(target_family = "wasm") => Vec::new(),
        None => assemble(),
    };
    let mut dictionary = Dictionary::from_words(words);
    for w in &added {
        dictionary.add(w);
    }
    let _ = DICTIONARY.set(RwLock::new(dictionary));
}

/// Run `f` with the dictionary, once it has loaded.
pub fn with<R>(f: impl FnOnce(&Dictionary) -> R) -> Option<R> {
    let lock = DICTIONARY.get()?.read().ok()?;
    if lock.is_empty() {
        return None;
    }
    Some(f(&lock))
}

/// Add to Dictionary, for this run (the caller keeps it in the settings).
pub fn add(word: &str) {
    if let Some(lock) = DICTIONARY.get()
        && let Ok(mut d) = lock.write()
    {
        d.add(word);
    }
}
