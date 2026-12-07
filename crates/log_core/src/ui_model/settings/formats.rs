//! Log Formats. The library lives beside the Servers and is shared by every
//! Project; which format a Log Space or Source File uses belongs to the
//! Project. Each cached file remembers the format it was read with; a file
//! whose format changed is read again from its stored lines (in the
//! background when the user changes it), keeping line numbers and Markers.

use crate::log_format::{CompiledFormat, FormatChoice, LogFormatStore, compile_template, resolve};
use crate::workspace::log_space::LogSpace;
use crate::workspace::project::Project;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// The library and its compiled templates.
pub struct FormatLibrary {
    pub store: LogFormatStore,
    path: PathBuf,
    compiled: HashMap<String, (String, Arc<CompiledFormat>)>,
    /// Bumped by every change of a choice; a background read of an older
    /// one is dropped.
    pub generation: u64,
    /// Whether files are being read again with a changed format.
    pub reading: bool,
    /// The fields of the formats the open view uses, as Field Columns.
    pub view_fields: Vec<String>,
}

impl FormatLibrary {
    pub fn load(path: PathBuf) -> Self {
        Self { store: LogFormatStore::load(&path), path, compiled: HashMap::new(), generation: 0, reading: false, view_fields: Vec::new() }
    }

    /// A library of `store` that saves to `path`.
    pub fn with_store(store: LogFormatStore, path: PathBuf) -> Self {
        Self { store, path, compiled: HashMap::new(), generation: 0, reading: false, view_fields: Vec::new() }
    }

    pub fn save(&self) {
        if let Err(e) = self.store.save_to(&self.path) {
            eprintln!("could not save Log Formats: {e}");
        }
    }

    /// The compiled template of the format `id`, if it compiles.
    pub fn compiled(&mut self, id: &str) -> Option<Arc<CompiledFormat>> {
        let format = self.store.get(id)?;
        if let Some((template, c)) = self.compiled.get(id) {
            if *template == format.template {
                return Some(c.clone());
            }
        }
        let c = Arc::new(compile_template(&format.template).ok()?);
        self.compiled.insert(id.to_string(), (format.template.clone(), c.clone()));
        Some(c)
    }

    /// The format a file of `space` is read with, by the resolution order,
    /// given the Project's choices.
    pub fn wanted_format(&self, project: Option<&Project>, space: &LogSpace, file_id: &str, file_name: &str) -> Option<String> {
        let choices = project.map(|p| p.format_choices.clone()).unwrap_or_default();
        resolve(&self.store.formats, &choices, &space.id, file_id, file_name).map(|f| f.id.clone())
    }

    /// The files of `space` and the format each should be read with.
    pub fn wanted_formats(&self, project: Option<&Project>, space: &LogSpace) -> Vec<(String, Option<String>)> {
        space
            .files
            .iter()
            .map(|f| (f.file_id.clone(), self.wanted_format(project, space, &f.file_id, &f.display_name)))
            .collect()
    }

    /// A read with a changed format ended: older reads are dropped.
    pub fn finish_reading(&mut self) {
        self.generation += 1;
        self.reading = false;
    }
}

/// Where a Log Format is chosen, for the question before deleting it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatUse {
    pub project: String,
    /// The Log Space, or "space / file".
    pub place: String,
}

/// Where the format `id` is chosen, in every Project.
pub fn log_format_uses(projects: &[Project], id: &str) -> Vec<FormatUse> {
    let chosen = FormatChoice::Format(id.to_string());
    let mut uses = Vec::new();
    for p in projects {
        for space in &p.log_spaces {
            if p.format_choices.spaces.get(&space.id) == Some(&chosen) {
                uses.push(FormatUse { project: p.name.clone(), place: space.name.clone() });
            }
            for f in &space.files {
                if p.format_choices.files.get(&f.file_id) == Some(&chosen) {
                    uses.push(FormatUse { project: p.name.clone(), place: format!("{} / {}", space.name, f.display_name) });
                }
            }
        }
    }
    uses
}

/// The Log Format a Source File is read with (a Log Space: the one chosen
/// for it, else the one of its first file that has one).
pub fn applied_format_id(library: &LogFormatStore, project: &Project, space_id: &str, file_id: Option<&str>) -> Option<String> {
    let choices = &project.format_choices;
    let space = project.log_spaces.iter().find(|s| s.id == space_id)?;
    let of_file = |file_id: &str, name: &str| resolve(&library.formats, choices, space_id, file_id, name).map(|f| f.id.clone());
    match file_id {
        Some(file_id) => of_file(file_id, &space.file(file_id)?.display_name),
        None => match choices.spaces.get(space_id) {
            Some(FormatChoice::Format(id)) if library.get(id).is_some() => Some(id.clone()),
            Some(_) => None,
            None => space.files.iter().find_map(|f| of_file(&f.file_id, &f.display_name)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_compiles_a_template_once_per_change() {
        let mut store = LogFormatStore::default();
        let id = store.add("Access", "%{TIMESTAMP:timestamp} %{GREEDY:message}", vec!["access*.log".into()]);
        let mut lib = FormatLibrary::with_store(store, PathBuf::from("/nonexistent/formats.json"));
        let a = lib.compiled(&id).expect("compiles");
        assert!(Arc::ptr_eq(&a, &lib.compiled(&id).unwrap()));
        lib.store.update(&id, "Access", "%{LEVEL:level} %{GREEDY:message}", vec![]);
        assert!(!Arc::ptr_eq(&a, &lib.compiled(&id).unwrap()), "the template changed");
        assert!(lib.compiled("missing").is_none());
    }

    #[test]
    fn finishing_a_read_drops_the_older_ones() {
        let mut lib = FormatLibrary::with_store(LogFormatStore::default(), PathBuf::new());
        lib.reading = true;
        lib.finish_reading();
        assert_eq!((lib.generation, lib.reading), (1, false));
    }
}
