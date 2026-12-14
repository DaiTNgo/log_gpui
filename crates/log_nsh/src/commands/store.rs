//! Writing Terminal Commands and Command Sets back to their `commands.toml`
//! (the Terminal reads them, `terminal::load`). The file is edited in place
//! with `toml_edit`, so what the user wrote by hand (comments, order, other
//! keys) stays.

use crate::device::Kind;
use std::path::{Path, PathBuf};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, value};

/// What a command is, as the file holds it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CmdText {
    pub name: String,
    pub args: String,
    pub about: String,
    /// Its steps, one per line.
    pub run: Vec<String>,
    pub key: String,
    /// The Connection Types it runs on (none: every type), written as `types = ["ssh"]`.
    pub types: Vec<Kind>,
    /// Ask before running, written as `ask = true`.
    pub ask: bool,
}

fn read_doc(f: &Path) -> Result<DocumentMut, String> {
    let text = std::fs::read_to_string(f).unwrap_or_default();
    text.parse::<DocumentMut>().map_err(|e| format!("{}: {}", f.display(), e.message()))
}

fn write_doc(f: &Path, doc: &DocumentMut) -> Result<(), String> {
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    log_core::fs_util::write_atomic(f, doc.to_string().as_bytes()).map_err(|e| format!("{}: {e}", f.display()))
}

fn commands(doc: &mut DocumentMut) -> &mut ArrayOfTables {
    if !doc.contains_key("command") || doc["command"].as_array_of_tables().is_none() {
        doc["command"] = Item::ArrayOfTables(ArrayOfTables::new());
    }
    doc["command"].as_array_of_tables_mut().expect("just made")
}

fn name_of(t: &Table) -> String {
    t.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().trim_start_matches('/').to_string()
}

fn fill(t: &mut Table, c: &CmdText) {
    t["name"] = value(c.name.clone());
    for (k, v) in [("args", &c.args), ("about", &c.about), ("key", &c.key)] {
        if v.is_empty() {
            t.remove(k);
        } else {
            t[k] = value(v.clone());
        }
    }
    // Written only when set, as `key`.
    if c.types.is_empty() {
        t.remove("types");
    } else {
        let mut a = Array::new();
        for k in &c.types {
            a.push(k.word());
        }
        t["types"] = value(a);
    }
    if c.ask {
        t["ask"] = value(true);
    } else {
        t.remove("ask");
    }
    // `description` is the old name of `about`.
    if t.contains_key("description") {
        t.remove("description");
    }
    let steps: Vec<&String> = c.run.iter().filter(|s| !s.trim().is_empty()).collect();
    t["run"] = match steps.as_slice() {
        [one] => value(one.as_str()),
        many => {
            let mut a = Array::new();
            for s in many {
                a.push(s.as_str());
            }
            value(a)
        }
    };
}

/// Puts `c` in `f`: in place of the command called `old` (or `c.name`), else at the end.
pub fn put(f: &Path, old: Option<&str>, c: &CmdText) -> Result<(), String> {
    let mut doc = read_doc(f)?;
    let list = commands(&mut doc);
    let find = old.unwrap_or(&c.name);
    let at = list.iter().position(|t| name_of(t) == find);
    match at {
        Some(i) => fill(list.get_mut(i).expect("found"), c),
        None => {
            let mut t = Table::new();
            fill(&mut t, c);
            list.push(t);
        }
    }
    write_doc(f, &doc)
}

/// Takes the command `name` out of `f`; what it was, to put back.
pub fn remove(f: &Path, name: &str) -> Result<Option<(usize, CmdText)>, String> {
    let mut doc = read_doc(f)?;
    let list = commands(&mut doc);
    let Some(i) = list.iter().position(|t| name_of(t) == name) else { return Ok(None) };
    let t = list.get(i).expect("found");
    let was = CmdText {
        name: name.to_string(),
        args: t.get("args").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        about: t.get("about").or_else(|| t.get("description")).and_then(|v| v.as_str()).unwrap_or("").to_string(),
        run: match t.get("run") {
            Some(v) if v.is_str() => vec![v.as_str().unwrap_or("").to_string()],
            Some(v) => v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default(),
            None => Vec::new(),
        },
        key: t.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        types: t.get("types").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().and_then(super::model::kind_of_word)).collect()).unwrap_or_default(),
        ask: t.get("ask").and_then(|v| v.as_bool()).unwrap_or(false),
    };
    list.remove(i);
    write_doc(f, &doc)?;
    Ok(Some((i, was)))
}

/// A Set's own keys: the Projects it is used in and the Devices it runs on.
pub fn set_meta(f: &Path, projects: Option<&[PathBuf]>, devices: Option<&[String]>) -> Result<(), String> {
    let mut doc = read_doc(f)?;
    if let Some(p) = projects {
        let mut a = Array::new();
        for x in p {
            a.push(x.to_string_lossy().to_string());
        }
        doc["projects"] = value(a);
    }
    if let Some(d) = devices {
        if d.is_empty() {
            doc.remove("devices");
        } else {
            let mut a = Array::new();
            for x in d {
                a.push(x.as_str());
            }
            doc["devices"] = value(a);
        }
    }
    write_doc(f, &doc)
}

/// A new, empty Set file (it must not exist yet).
pub fn create(f: &Path, projects: &[PathBuf], devices: &[String]) -> Result<(), String> {
    if f.exists() {
        return Err(format!("{} is already there", f.display()));
    }
    set_meta(f, Some(projects), Some(devices))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("log_nsh_store_{}_{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d.join("commands.toml")
    }

    #[test]
    fn edits_keep_comments_and_order() {
        let f = tmp("keep");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "# mine\nlaunch = \"x {screen}\"\n\n[[command]]\nname = \"a\"\nrun = \"echo a\"\n\n[[command]]\nname = \"b\"\nrun = \"echo b\"\n").unwrap();
        put(&f, Some("a"), &CmdText { name: "a2".into(), about: "A".into(), run: vec!["echo 1".into(), "echo 2".into()], ..Default::default() }).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.starts_with("# mine\n"));
        assert!(text.find("a2").unwrap() < text.find("\"b\"").unwrap());
        let (i, was) = remove(&f, "a2").unwrap().unwrap();
        assert_eq!(i, 0);
        assert_eq!(was.run, vec!["echo 1", "echo 2"]);
        assert!(!std::fs::read_to_string(&f).unwrap().contains("a2"));
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    #[test]
    fn types_and_ask_are_written_only_when_set() {
        let f = tmp("types");
        let c = CmdText { name: "restart".into(), run: vec!["sudo systemctl restart api".into()], types: vec![Kind::Ssh, Kind::Adb], ask: true, ..Default::default() };
        put(&f, None, &c).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains("types = [\"ssh\", \"adb\"]") && text.contains("ask = true"), "{text}");
        // It reads back as it was written.
        let (cmds, _) = super::super::model::parse(&text, super::super::model::Source::Built).unwrap();
        assert_eq!(cmds[0].types, vec![Kind::Ssh, Kind::Adb]);
        assert!(cmds[0].ask);
        // Taken out: what it was, to put back.
        let (_, was) = remove(&f, "restart").unwrap().unwrap();
        assert_eq!(was, c);
        // Unset: the keys go.
        put(&f, None, &CmdText { ask: false, types: Vec::new(), ..c }).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(!text.contains("types") && !text.contains("ask"), "{text}");
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }

    #[test]
    fn a_set_keeps_its_projects_and_devices() {
        let f = tmp("set");
        create(&f, &[PathBuf::from("/p/one")], &["prod-2".to_string()]).unwrap();
        assert!(create(&f, &[], &[]).is_err());
        put(&f, None, &CmdText { name: "x".into(), run: vec!["ls".into()], ..Default::default() }).unwrap();
        let text = std::fs::read_to_string(&f).unwrap();
        assert!(text.contains("projects = [\"/p/one\"]"));
        assert!(text.contains("devices = [\"prod-2\"]"));
        let _ = std::fs::remove_dir_all(f.parent().unwrap());
    }
}
