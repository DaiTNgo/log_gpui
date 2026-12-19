//! The installed plugins: `<app data>/plugins/<name>/`, each a folder with `plugin.toml`
//! and its `.wasm` (design decision 3). The app ships none.
//!
//! - Installing copies a folder or unpacks a `.zip` holding one; installing a plugin of
//!   a name already there updates it.
//! - Removing moves the folder under `.removed/`, so it can be undone until
//!   [`PluginStore::purge_removed`] (at the next start).
//! - Only the user installs or removes plugins: nothing here is reachable from the
//!   MCP Server.

use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::host::{LoadError, wasm_kind};
use super::manifest::{MANIFEST_FILE, Manifest, ManifestError};

/// Folders under the store's root that are not plugins.
const REMOVED: &str = ".removed";
const INCOMING: &str = ".incoming";
/// A plugin folder or `.zip` larger than this is refused.
const MAX_BYTES: u64 = 256 << 20;
const MAX_FILES: usize = 1000;

/// The plugins folder.
#[derive(Debug, Clone)]
pub struct PluginStore {
    root: PathBuf,
}

/// One folder of the store, read or not.
#[derive(Debug, Clone)]
pub struct Listed {
    /// The folder's name.
    pub name: String,
    pub dir: PathBuf,
    /// Why it cannot be used, shown in the Plugins page.
    pub manifest: Result<Manifest, ManifestError>,
}

#[derive(Debug, Clone)]
pub struct Installed {
    pub manifest: Manifest,
    pub dir: PathBuf,
    /// A plugin of that name was there and is replaced (an update).
    pub replaced: bool,
}

/// A removed plugin, to undo with [`PluginStore::undo_remove`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    pub name: String,
    kept: PathBuf,
}

#[derive(Debug)]
pub enum InstallError {
    Io(io::Error),
    /// Neither a folder nor a `.zip`.
    NotPlugin,
    /// No `plugin.toml` in the folder or the `.zip` (or in its one top folder).
    NoManifest,
    Manifest(ManifestError),
    /// The `.wasm` the manifest names is missing or not a component.
    Wasm(String),
    Zip(String),
    TooLarge,
    /// A plugin of that name is already there (undoing a removal).
    Exists(String),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InstallError::Io(e) => write!(f, "{e}"),
            InstallError::NotPlugin => write!(f, "choose a plugin folder or a .zip"),
            InstallError::NoManifest => write!(f, "no {MANIFEST_FILE} in it"),
            InstallError::Manifest(e) => e.fmt(f),
            InstallError::Wasm(e) => write!(f, "{e}"),
            InstallError::Zip(e) => write!(f, "cannot unpack: {e}"),
            InstallError::TooLarge => write!(f, "larger than {} MB", MAX_BYTES >> 20),
            InstallError::Exists(n) => write!(f, "a plugin named {n} is installed"),
        }
    }
}

impl std::error::Error for InstallError {}

impl From<io::Error> for InstallError {
    fn from(e: io::Error) -> Self {
        InstallError::Io(e)
    }
}

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

impl PluginStore {
    /// The store at `root` (`<app data>/plugins`); made when the first plugin is installed.
    pub fn new(root: impl Into<PathBuf>) -> PluginStore {
        PluginStore { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of the plugin `name`.
    pub fn dir(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// Every plugin folder, by name; ones whose manifest does not read say why.
    pub fn list(&self) -> Vec<Listed> {
        let Ok(entries) = fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut out: Vec<Listed> = entries
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                if name.starts_with('.') {
                    return None;
                }
                let dir = e.path();
                let manifest = Manifest::read_dir(&dir).and_then(|m| {
                    if m.name == name {
                        Ok(m)
                    } else {
                        Err(ManifestError::Name(format!("{} (folder {name})", m.name)))
                    }
                });
                Some(Listed {
                    name,
                    dir,
                    manifest,
                })
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// The manifest of the plugin in folder or `.zip` `from`, read without installing it:
    /// what the app shows before the user confirms an install. Checked as
    /// [`PluginStore::install`] checks it (manifest, `.wasm` a component).
    pub fn peek(&self, from: &Path) -> Result<Manifest, InstallError> {
        let meta = fs::metadata(from)?;
        if meta.is_dir() {
            return check_top(&plugin_top(from)?);
        }
        if !from.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            return Err(InstallError::NotPlugin);
        }
        let incoming = self.root.join(INCOMING);
        fs::create_dir_all(&incoming)?;
        let staging = incoming.join(format!("peek-{}", stamp()));
        let result = unzip(from, &staging).and_then(|()| check_top(&plugin_top(&staging)?));
        let _ = fs::remove_dir_all(&staging);
        result
    }

    /// Installs the plugin in folder or `.zip` `from`; one of the same name is replaced.
    /// The manifest is checked (contract version, no globs) and the `.wasm` must be a
    /// component; compiling it is left to loading.
    pub fn install(&self, from: &Path) -> Result<Installed, InstallError> {
        let incoming = self.root.join(INCOMING);
        fs::create_dir_all(&incoming)?;
        let staging = incoming.join(format!("{}", stamp()));
        let result = self.install_via(from, &staging);
        let _ = fs::remove_dir_all(&staging);
        result
    }

    fn install_via(&self, from: &Path, staging: &Path) -> Result<Installed, InstallError> {
        let meta = fs::metadata(from)?;
        if meta.is_dir() {
            let mut budget = (MAX_BYTES, MAX_FILES);
            copy_dir(from, staging, &mut budget)?;
        } else if from
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            unzip(from, staging)?;
        } else {
            return Err(InstallError::NotPlugin);
        }
        let top = plugin_top(staging)?;
        let manifest = check_top(&top)?;

        let dir = self.dir(&manifest.name);
        let replaced = dir.exists();
        if replaced {
            let old = self
                .root
                .join(REMOVED)
                .join(format!("{}-{}-update", manifest.name, stamp()));
            fs::create_dir_all(old.parent().expect("has a parent"))?;
            fs::rename(&dir, &old)?;
            if let Err(e) = fs::rename(&top, &dir) {
                let _ = fs::rename(&old, &dir);
                return Err(e.into());
            }
            let _ = fs::remove_dir_all(&old);
        } else {
            fs::rename(&top, &dir)?;
        }
        Ok(Installed {
            manifest,
            dir,
            replaced,
        })
    }

    /// Removes the plugin `name`; [`PluginStore::undo_remove`] puts it back.
    pub fn remove(&self, name: &str) -> Result<Removed, InstallError> {
        let dir = self.dir(name);
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) || !dir.is_dir() {
            return Err(InstallError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no plugin named {name}"),
            )));
        }
        let kept = self.root.join(REMOVED).join(format!("{name}-{}", stamp()));
        fs::create_dir_all(kept.parent().expect("has a parent"))?;
        fs::rename(&dir, &kept)?;
        Ok(Removed {
            name: name.to_string(),
            kept,
        })
    }

    /// Puts a removed plugin back, unless one of that name was installed since.
    pub fn undo_remove(&self, removed: &Removed) -> Result<(), InstallError> {
        let dir = self.dir(&removed.name);
        if dir.exists() {
            return Err(InstallError::Exists(removed.name.clone()));
        }
        fs::rename(&removed.kept, &dir)?;
        Ok(())
    }

    /// Deletes removed plugins and installs left half-way: at start, when no Undo is
    /// offered any more.
    pub fn purge_removed(&self) {
        for d in [REMOVED, INCOMING] {
            let _ = fs::remove_dir_all(self.root.join(d));
        }
    }
}

/// The folder holding `plugin.toml`: `dir` itself or its one subfolder (a `.zip` of a folder).
fn plugin_top(dir: &Path) -> Result<PathBuf, InstallError> {
    if dir.join(MANIFEST_FILE).is_file() {
        return Ok(dir.to_path_buf());
    }
    let subs: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| e.file_name() != "__MACOSX")
        .map(|e| e.path())
        .collect();
    match subs.as_slice() {
        [one] if one.join(MANIFEST_FILE).is_file() => Ok(one.clone()),
        _ => Err(InstallError::NoManifest),
    }
}

/// The manifest of the plugin folder `top`, its `.wasm` there and a component.
fn check_top(top: &Path) -> Result<Manifest, InstallError> {
    let manifest = Manifest::read_dir(top).map_err(InstallError::Manifest)?;
    let wasm = top.join(&manifest.wasm);
    let head =
        read_head(&wasm).map_err(|e| InstallError::Wasm(format!("{}: {e}", manifest.wasm)))?;
    wasm_kind(&head)
        .map_err(|e: LoadError| InstallError::Wasm(format!("{}: {e}", manifest.wasm)))?;
    Ok(manifest)
}

fn read_head(path: &Path) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(8);
    fs::File::open(path)?.take(8).read_to_end(&mut head)?;
    Ok(head)
}

/// Copies regular files and folders (not links), within `budget` (bytes, files).
fn copy_dir(from: &Path, to: &Path, budget: &mut (u64, usize)) -> Result<(), InstallError> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let t = e.file_type()?;
        let target = to.join(e.file_name());
        if t.is_dir() {
            copy_dir(&e.path(), &target, budget)?;
        } else if t.is_file() {
            let len = e.metadata()?.len();
            if len > budget.0 || budget.1 == 0 {
                return Err(InstallError::TooLarge);
            }
            budget.0 -= len;
            budget.1 -= 1;
            fs::copy(e.path(), &target)?;
        }
    }
    Ok(())
}

/// Unpacks a `.zip` into `to`: files and folders only, every path inside `to`.
fn unzip(from: &Path, to: &Path) -> Result<(), InstallError> {
    let zip_err = |e: zip::result::ZipError| InstallError::Zip(e.to_string());
    let mut archive = zip::ZipArchive::new(fs::File::open(from)?).map_err(zip_err)?;
    if archive.len() > MAX_FILES {
        return Err(InstallError::TooLarge);
    }
    fs::create_dir_all(to)?;
    let mut left = MAX_BYTES;
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(zip_err)?;
        let is_link = file.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000);
        if is_link {
            continue;
        }
        let Some(rel) = file.enclosed_name() else {
            return Err(InstallError::Zip(format!("unsafe path {:?}", file.name())));
        };
        let target = to.join(rel);
        if file.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }
        if !file.is_file() {
            continue;
        }
        if file.size() > left {
            return Err(InstallError::TooLarge);
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::File::create(&target)?;
        // `take` holds the size to what is left even if the header lied.
        let copied = io::copy(&mut (&mut file).take(left + 1), &mut out)?;
        if copied > left {
            return Err(InstallError::TooLarge);
        }
        left -= copied;
    }
    Ok(())
}
