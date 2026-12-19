//! The Reader Plugins the user installed (change `reader-plugins`, ADR-0037), as the
//! app finds and loads them: the store under the app's config folder, compiled modules
//! cached under its cache folder, each plugin loaded once and shared by the reader
//! workers until it is installed again or removed.

use log_core::plugin::{LoadedPlugin, PluginStore};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// Where installed plugins live: `<config>/plugins/<name>/`.
pub fn store() -> PluginStore {
    PluginStore::new(crate::picker::config_dir().join("plugins"))
}

/// Compiled modules (`.cwasm`), made again when missing.
fn cache_dir() -> PathBuf {
    crate::picker::cache_dir().join("plugin-modules")
}

static LOADED: Mutex<Option<HashMap<String, Arc<LoadedPlugin>>>> = Mutex::new(None);
/// Why the last [`load`] of a plugin failed, for the Plugins page (it never compiles a
/// plugin to say so): cleared by a load that works and by [`forget`].
static FAILED: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn note_failed(name: &str, why: Option<&str>) {
    let mut f = FAILED.lock().unwrap();
    let f = f.get_or_insert_with(HashMap::new);
    match why {
        Some(w) => {
            f.insert(name.to_string(), w.to_string());
        }
        None => {
            f.remove(name);
        }
    }
}

/// The plugin `name`, loaded (compiled, or taken from the cache) the first time it is
/// asked for. `Err` says why it cannot be used, as a diagnostic shows it: not
/// installed, wrong contract version, not a component, imports outside the contract.
pub fn load(name: &str) -> Result<Arc<LoadedPlugin>, String> {
    if let Some(p) = LOADED.lock().unwrap().get_or_insert_with(HashMap::new).get(name) {
        return Ok(p.clone());
    }
    let dir = store().dir(name);
    if !dir.join(log_core::plugin::manifest::MANIFEST_FILE).is_file() {
        return Err(format!("{name} is not installed"));
    }
    let cache = cache_dir();
    let loaded = LoadedPlugin::load(&dir, Some(&cache)).map_err(|e| format!("{name}: {e}")).inspect_err(|e| note_failed(name, Some(e)))?;
    if loaded.manifest.name != name {
        let why = format!("{name}: its plugin.toml names {}", loaded.manifest.name);
        note_failed(name, Some(&why));
        return Err(why);
    }
    note_failed(name, None);
    let loaded = Arc::new(loaded);
    LOADED.lock().unwrap().get_or_insert_with(HashMap::new).insert(name.to_string(), loaded.clone());
    Ok(loaded)
}

/// Forgets the loaded plugin `name` (installed again, Reload, removed): the next
/// [`load`] reads it from its folder again.
pub fn forget(name: &str) {
    if let Some(m) = LOADED.lock().unwrap().as_mut() {
        m.remove(name);
    }
    note_failed(name, None);
}

/// Why the plugin `name` could not be loaded the last time it was asked for (a wrong
/// `.wasm`, imports outside the contract); `None` if it loaded or was not asked for
/// since it was installed or reloaded. Cheap: nothing is compiled.
pub fn load_error(name: &str) -> Option<String> {
    FAILED.lock().unwrap().as_ref().and_then(|f| f.get(name).cloned())
}

/// The loaded plugin `name`, if a reader already loaded it (nothing is compiled here):
/// its version as the app runs it.
pub fn loaded(name: &str) -> Option<Arc<LoadedPlugin>> {
    LOADED.lock().unwrap().as_ref().and_then(|m| m.get(name).cloned())
}
