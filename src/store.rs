//! Characters saved as JSON files, one per character, in a data folder. All of them are held
//! in memory; each change writes that character's file to a temporary file first, then renames
//! it over the old one, so a crash never leaves half a file.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

use uuid::Uuid;

use crate::errors::CustomError;
use crate::models::CharacterSheet;

struct Store {
    dir: PathBuf,
    sheets: Mutex<HashMap<Uuid, CharacterSheet>>,
}

static STORE: OnceLock<Store> = OnceLock::new();

/// Where characters are kept: `DC_HEROES_DATA` if set, otherwise the user's data folder
/// (e.g. `~/.local/share`, `~/Library/Application Support` or `%APPDATA%`).
pub fn default_dir() -> PathBuf {
    std::env::var_os("DC_HEROES_DATA").map(PathBuf::from).unwrap_or_else(|| {
        directories::ProjectDirs::from("", "", "DC Heroes Character Generator")
            .map_or_else(|| PathBuf::from("characters"), |dirs| dirs.data_dir().join("characters"))
    })
}

/// Opens the store in `dir`, loading every character file there. A file that cannot be read
/// is reported and skipped. Later calls keep the store already open.
pub fn init(dir: &Path) -> Result<(), CustomError> {
    if STORE.get().is_some() {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    let mut sheets = HashMap::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "json") {
            match read(&path) {
                Ok(sheet) => {
                    sheets.insert(sheet.character.id, sheet);
                }
                Err(err) => eprintln!("Skipped {}: {err}", path.display()),
            }
        }
    }
    let _ = STORE.set(Store { dir: dir.to_owned(), sheets: Mutex::new(sheets) });
    Ok(())
}

fn read(path: &Path) -> Result<CharacterSheet, CustomError> {
    Ok(serde_json::from_slice::<CharacterSheet>(&fs::read(path)?)?.linked())
}

fn store() -> Result<&'static Store, CustomError> {
    STORE.get().ok_or_else(|| CustomError::new(500, "The character store is not open".to_owned()))
}

impl Store {
    fn lock(&self) -> MutexGuard<'_, HashMap<Uuid, CharacterSheet>> {
        // A panic while holding the lock leaves the map as it was before the change.
        self.sheets.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn path(&self, sheet: &CharacterSheet) -> PathBuf {
        self.dir.join(format!("{}.json", sheet.character.slug))
    }

    fn write(&self, sheet: &CharacterSheet) -> Result<(), CustomError> {
        let path = self.path(sheet);
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, serde_json::to_vec_pretty(sheet)?)?;
        fs::rename(&temp, &path)?;
        Ok(())
    }
}

/// The characters folder.
pub fn dir() -> Result<PathBuf, CustomError> {
    Ok(store()?.dir.clone())
}

/// Every character.
pub fn all() -> Result<Vec<CharacterSheet>, CustomError> {
    Ok(store()?.lock().values().cloned().collect())
}

/// The first character matching `test`, or "not found".
pub fn find(test: impl Fn(&CharacterSheet) -> bool) -> Result<CharacterSheet, CustomError> {
    store()?.lock().values().find(|s| test(s)).cloned().ok_or_else(not_found)
}

pub fn not_found() -> CustomError {
    CustomError::new(404, "Record not found".to_owned())
}

/// Saves a new character.
pub fn insert(sheet: CharacterSheet) -> Result<CharacterSheet, CustomError> {
    let store = store()?;
    let mut sheets = store.lock();
    store.write(&sheet)?;
    sheets.insert(sheet.character.id, sheet.clone());
    Ok(sheet)
}

/// Changes a character with `change` and saves it. Nothing is saved if `change` fails.
pub fn change<T>(id: Uuid, change: impl FnOnce(&mut CharacterSheet) -> Result<T, CustomError>) -> Result<T, CustomError> {
    let store = store()?;
    let mut sheets = store.lock();
    let mut sheet = sheets.get(&id).cloned().ok_or_else(not_found)?;
    let result = change(&mut sheet)?;
    store.write(&sheet)?;
    sheets.insert(id, sheet);
    Ok(result)
}

/// Deletes a character and its file.
pub fn remove(id: Uuid) -> Result<(), CustomError> {
    let store = store()?;
    let mut sheets = store.lock();
    let sheet = sheets.remove(&id).ok_or_else(not_found)?;
    fs::remove_file(store.path(&sheet))?;
    Ok(())
}
