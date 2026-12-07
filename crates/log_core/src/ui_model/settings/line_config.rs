//! Reading the Detected Fields of the open view's lines. A `key=value` field
//! is read only while its switch in the Columns section is on; when that
//! changes, the open view's lines are read again in the background and its
//! Filter columns detected again. New live lines are read as they come.

use crate::columns::{ColumnSettings, MESSAGE_KEY};
use crate::extract::LineConfig;
use crate::filter_index::FilterIndex;
use crate::model::FieldKey;
use std::sync::Arc;

/// The `LineConfig` in use and the fields it was compiled from, to compile
/// again only when they change.
#[derive(Default)]
pub struct LineCache {
    /// The `key=value` Detected Fields turned on it was compiled with.
    kv: Vec<String>,
    config: Arc<LineConfig>,
    /// Bumped by every change; a background read of an older one is dropped.
    pub generation: u64,
}

impl LineCache {
    /// How lines are read beyond Auto-detect: the `key=value` Detected Fields
    /// whose switch is on. Every Field Column turned on may be a `key=value`
    /// Detected Field; one the line has already (a JSON key, a Log Format's)
    /// is not read again.
    pub fn config(&mut self, settings: &ColumnSettings) -> Arc<LineConfig> {
        let kv = crate::columns::pane_fields(settings.pane.iter().filter(|(_, on)| **on).map(|(k, _)| k.clone()));
        if self.kv != kv {
            self.config = Arc::new(LineConfig::new(&kv));
            self.kv = kv;
        }
        self.config.clone()
    }

    /// The config in use now, without looking at the settings.
    pub fn current(&self) -> Arc<LineConfig> {
        self.config.clone()
    }

    /// The `key=value` fields it reads.
    pub fn fields(&self) -> &[String] {
        &self.kv
    }

    /// The Detected Fields changed: a read of an older generation is dropped.
    pub fn bump(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }
}

/// Why a column a Filter condition is on is not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnreadReason {
    /// It is a `key=value` Detected Field turned off.
    DetectedOff,
    /// No line of the view has it.
    NotRead,
}

impl UnreadReason {
    pub fn text(&self) -> &'static str {
        match self {
            UnreadReason::DetectedOff => "column turned off",
            UnreadReason::NotRead => "no line has it",
        }
    }

    pub fn can_turn_on(&self) -> bool {
        !matches!(self, UnreadReason::NotRead)
    }
}

/// Why the column `key` is not read, when the view has no such column.
pub fn unread_column(index: &FilterIndex, key: &str) -> Option<UnreadReason> {
    // The message is read on every line, but has no values to list.
    if index.column(key).is_some() || key == MESSAGE_KEY {
        return None;
    }
    if index.kv_counts().contains_key(&FieldKey::new(key)) {
        return Some(UnreadReason::DetectedOff);
    }
    Some(UnreadReason::NotRead)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_is_compiled_again_only_when_the_switched_on_fields_change() {
        let mut cache = LineCache::default();
        let mut settings = ColumnSettings::default();
        let first = cache.config(&settings);
        assert!(Arc::ptr_eq(&first, &cache.config(&settings)), "nothing changed");
        settings.set_pane_shown("level", true);
        assert!(Arc::ptr_eq(&first, &cache.config(&settings)), "fixed columns are not read from the text");
        settings.set_pane_shown("user", true);
        let second = cache.config(&settings);
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(cache.fields(), ["user".to_string()]);
        settings.set_pane_shown("user", false);
        assert!(!Arc::ptr_eq(&second, &cache.config(&settings)), "turning it off reads again");
    }

    #[test]
    fn an_unread_column_says_why() {
        let index = FilterIndex::default();
        assert_eq!(unread_column(&index, "message"), None);
        assert_eq!(unread_column(&index, "user"), Some(UnreadReason::NotRead));
        assert!(!UnreadReason::NotRead.can_turn_on());
        assert!(UnreadReason::DetectedOff.can_turn_on());
    }
}
