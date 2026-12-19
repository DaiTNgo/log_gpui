//! A plugin's `plugin.toml` (design decision 3):
//!
//! ```toml
//! name    = "logcat-otel"
//! kind    = "reader"
//! version = "0.1.0"
//! api     = "logapp:telemetry@0.1.0"
//! wasm    = "logcat_otel.wasm"
//! suggest = ["builtin-logcat"]   # Log Formats to offer it to, shown when installing
//! [config]
//! tag = { type = "string", default = "OTel", label = "Log tag" }
//! ```
//!
//! A plugin never picks its files: a manifest with globs or a first-line pattern is
//! refused (ADR-0037); the Log Format chooses the plugin.

use std::fmt;
use std::path::Path;

use super::{API_PACKAGE, API_VERSIONS};

/// The manifest's file name in a plugin's folder.
pub const MANIFEST_FILE: &str = "plugin.toml";

/// What a plugin does. Only Reader Plugins for now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Reader,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Reader => "reader",
        }
    }
}

/// The type of one setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    /// `type = "string"`
    Text,
    /// `type = "number"`
    Number,
    /// `type = "bool"`
    Toggle,
}

/// One setting of `[config]`, in the manifest's order.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    pub key: String,
    pub kind: SettingKind,
    /// A JSON value of `kind`.
    pub default: serde_json::Value,
    /// What the Log Format editor shows; the key when the manifest has none.
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    /// Also the plugin's folder name and how a Log Format names it.
    pub name: String,
    pub kind: Kind,
    /// The plugin's own version, shown in the Plugins page and in diagnostics.
    pub version: String,
    /// The contract it was built for, as written (`logapp:telemetry@0.1.0`).
    pub api: String,
    /// The component's file name, next to the manifest.
    pub wasm: String,
    /// Ids of Log Formats the plugin suggests reading with it.
    pub suggest: Vec<String>,
    pub config: Vec<Setting>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ManifestError {
    /// Could not read the file.
    Read(String),
    /// Not TOML.
    Toml(String),
    /// A key every manifest needs is missing or not a string.
    Missing(&'static str),
    /// A key the manifest may not have (globs, a first-line pattern) or does not know.
    NotAllowed(String),
    Kind(String),
    /// Built for a contract the app does not have.
    Api {
        needs: String,
        app: String,
    },
    Name(String),
    Version(String),
    Wasm(String),
    Suggest,
    Setting {
        key: String,
        reason: String,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Read(e) => write!(f, "cannot read {MANIFEST_FILE}: {e}"),
            ManifestError::Toml(e) => write!(f, "{MANIFEST_FILE} is not valid TOML: {e}"),
            ManifestError::Missing(key) => write!(f, "{MANIFEST_FILE} has no `{key}`"),
            ManifestError::NotAllowed(key) if is_detection_key(key) => {
                write!(
                    f,
                    "`{key}` is not allowed: a Log Format chooses the plugin, a plugin never picks its files"
                )
            }
            ManifestError::NotAllowed(key) => write!(f, "unknown key `{key}` in {MANIFEST_FILE}"),
            ManifestError::Kind(k) => write!(f, "kind `{k}` is not supported (only `reader`)"),
            ManifestError::Api { needs, app } => write!(f, "needs API {needs} (app: {app})"),
            ManifestError::Name(n) => {
                write!(
                    f,
                    "name `{n}` must be 1–64 lowercase letters, digits, `-` or `_`"
                )
            }
            ManifestError::Version(v) => write!(f, "version `{v}` is not like 1.2.3"),
            ManifestError::Wasm(w) => write!(
                f,
                "wasm `{w}` must be a `.wasm` file name next to {MANIFEST_FILE}"
            ),
            ManifestError::Suggest => write!(f, "`suggest` must be a list of Log Format ids"),
            ManifestError::Setting { key, reason } => write!(f, "setting `{key}`: {reason}"),
        }
    }
}

impl std::error::Error for ManifestError {}

/// Keys of first-line or file-name detection, refused with their own reason.
fn is_detection_key(key: &str) -> bool {
    matches!(
        key,
        "glob"
            | "globs"
            | "files"
            | "patterns"
            | "first-line"
            | "first_line"
            | "firstLine"
            | "detect"
            | "match"
    )
}

impl Manifest {
    /// Reads `<dir>/plugin.toml`.
    pub fn read_dir(dir: &Path) -> Result<Manifest, ManifestError> {
        let text = std::fs::read_to_string(dir.join(MANIFEST_FILE))
            .map_err(|e| ManifestError::Read(e.to_string()))?;
        Manifest::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| ManifestError::Toml(e.message().to_string()))?;
        for key in table.keys() {
            if !matches!(
                key.as_str(),
                "name" | "kind" | "version" | "api" | "wasm" | "suggest" | "config" | "description"
            ) {
                return Err(ManifestError::NotAllowed(key.clone()));
            }
        }
        let text_of = |key: &'static str| -> Result<String, ManifestError> {
            match table.get(key) {
                Some(toml::Value::String(s)) if !s.trim().is_empty() => Ok(s.trim().to_string()),
                _ => Err(ManifestError::Missing(key)),
            }
        };

        let name = text_of("name")?;
        if !valid_name(&name) {
            return Err(ManifestError::Name(name));
        }
        let kind = match text_of("kind")?.as_str() {
            "reader" => Kind::Reader,
            other => return Err(ManifestError::Kind(other.to_string())),
        };
        let version = text_of("version")?;
        if !valid_version(&version) {
            return Err(ManifestError::Version(version));
        }
        let api = text_of("api")?;
        check_api(&api)?;
        let wasm = text_of("wasm")?;
        if !valid_wasm_name(&wasm) {
            return Err(ManifestError::Wasm(wasm));
        }
        let suggest = match table.get("suggest") {
            None => Vec::new(),
            Some(toml::Value::Array(items)) => items
                .iter()
                .map(|v| v.as_str().map(str::to_string).ok_or(ManifestError::Suggest))
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(ManifestError::Suggest),
        };
        let config = match table.get("config") {
            None => Vec::new(),
            Some(toml::Value::Table(t)) => t
                .iter()
                .map(|(k, v)| setting(k, v))
                .collect::<Result<_, _>>()?,
            Some(_) => {
                return Err(ManifestError::Setting {
                    key: "config".into(),
                    reason: "must be a table".into(),
                });
            }
        };
        Ok(Manifest {
            name,
            kind,
            version,
            api,
            wasm,
            suggest,
            config,
        })
    }

    /// The JSON object handed to the plugin as `settings`: every setting's default,
    /// replaced by the Log Format's value where it has one of the right type.
    pub fn settings_json(
        &self,
        values: Option<&serde_json::Map<String, serde_json::Value>>,
    ) -> String {
        let mut out = serde_json::Map::new();
        for s in &self.config {
            let v = values
                .and_then(|m| m.get(&s.key))
                .filter(|v| kind_matches(s.kind, v))
                .unwrap_or(&s.default);
            out.insert(s.key.clone(), v.clone());
        }
        serde_json::Value::Object(out).to_string()
    }
}

/// `logapp:telemetry@<version>` with a version the app has.
fn check_api(api: &str) -> Result<(), ManifestError> {
    let app = API_VERSIONS.join(", ");
    let Some((package, version)) = api.split_once('@') else {
        return Err(ManifestError::Api {
            needs: api.to_string(),
            app,
        });
    };
    if package != API_PACKAGE {
        return Err(ManifestError::Api {
            needs: api.to_string(),
            app,
        });
    }
    if !API_VERSIONS.contains(&version) {
        return Err(ManifestError::Api {
            needs: version.to_string(),
            app,
        });
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        && !name.starts_with(['-', '_'])
}

fn valid_version(v: &str) -> bool {
    let core = v.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// A plain file name ending in `.wasm`: no folder, no `..`.
fn valid_wasm_name(w: &str) -> bool {
    w.len() > 5 && w.ends_with(".wasm") && !w.contains(['/', '\\', ':']) && !w.starts_with('.')
}

fn kind_matches(kind: SettingKind, v: &serde_json::Value) -> bool {
    match kind {
        SettingKind::Text => v.is_string(),
        SettingKind::Number => v.is_number(),
        SettingKind::Toggle => v.is_boolean(),
    }
}

fn setting(key: &str, v: &toml::Value) -> Result<Setting, ManifestError> {
    let bad = |reason: &str| ManifestError::Setting {
        key: key.to_string(),
        reason: reason.to_string(),
    };
    let toml::Value::Table(t) = v else {
        return Err(bad(
            "must be a table like { type = \"string\", default = \"\" }",
        ));
    };
    for k in t.keys() {
        if !matches!(k.as_str(), "type" | "default" | "label") {
            return Err(bad(&format!("unknown key `{k}`")));
        }
    }
    let kind = match t.get("type").and_then(|v| v.as_str()) {
        Some("string") => SettingKind::Text,
        Some("number") => SettingKind::Number,
        Some("bool") => SettingKind::Toggle,
        _ => return Err(bad("`type` must be \"string\", \"number\" or \"bool\"")),
    };
    let default = match (kind, t.get("default")) {
        (SettingKind::Text, None) => serde_json::Value::String(String::new()),
        (SettingKind::Number, None) => serde_json::Value::from(0),
        (SettingKind::Toggle, None) => serde_json::Value::Bool(false),
        (SettingKind::Text, Some(toml::Value::String(s))) => serde_json::Value::String(s.clone()),
        (SettingKind::Number, Some(toml::Value::Integer(n))) => serde_json::Value::from(*n),
        (SettingKind::Number, Some(toml::Value::Float(n))) => serde_json::Number::from_f64(*n)
            .map(serde_json::Value::Number)
            .ok_or_else(|| bad("`default` is not a finite number"))?,
        (SettingKind::Toggle, Some(toml::Value::Boolean(b))) => serde_json::Value::Bool(*b),
        _ => return Err(bad("`default` is not of its `type`")),
    };
    let label = match t.get("label") {
        None => key.to_string(),
        Some(toml::Value::String(s)) => s.clone(),
        Some(_) => return Err(bad("`label` must be a string")),
    };
    Ok(Setting {
        key: key.to_string(),
        kind,
        default,
        label,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
name    = "logcat-otel"
kind    = "reader"
version = "0.1.0"
api     = "logapp:telemetry@0.1.0"
wasm    = "logcat_otel.wasm"
suggest = ["builtin-logcat"]
[config]
tag  = { type = "string", default = "OTel", label = "Log tag" }
year = { type = "number", default = 2026 }
"#;

    #[test]
    fn reads_a_manifest() {
        let m = Manifest::parse(GOOD).unwrap();
        assert_eq!(m.name, "logcat-otel");
        assert_eq!(m.suggest, ["builtin-logcat"]);
        assert_eq!(
            m.config.iter().map(|s| s.key.as_str()).collect::<Vec<_>>(),
            ["tag", "year"]
        );
        assert_eq!(m.config[1].label, "year");
        let mut values = serde_json::Map::new();
        values.insert("tag".into(), "Trace".into());
        values.insert("year".into(), "not a number".into());
        let s: serde_json::Value = serde_json::from_str(&m.settings_json(Some(&values))).unwrap();
        assert_eq!(s, serde_json::json!({ "tag": "Trace", "year": 2026 }));
    }

    #[test]
    fn refuses_an_old_api() {
        let text = GOOD.replace("@0.1.0", "@0.0.1");
        let e = Manifest::parse(&text).unwrap_err();
        assert_eq!(e.to_string(), "needs API 0.0.1 (app: 0.1.0)");
    }

    #[test]
    fn refuses_globs() {
        let text = GOOD.replace("[config]", "globs = [\"*.log\"]\n[config]");
        let e = Manifest::parse(&text).unwrap_err();
        assert_eq!(e, ManifestError::NotAllowed("globs".into()));
        assert!(e.to_string().contains("a Log Format chooses the plugin"));
    }

    #[test]
    fn refuses_a_wasm_path() {
        let text = GOOD.replace("logcat_otel.wasm", "../evil.wasm");
        assert!(matches!(
            Manifest::parse(&text),
            Err(ManifestError::Wasm(_))
        ));
    }
}
