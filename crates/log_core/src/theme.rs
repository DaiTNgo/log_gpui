//! The color themes the app offers: the name of the choice, which is an app
//! setting saved in the session. How a UI draws it is the UI crate's.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AppTheme {
    #[default]
    Dark,
    /// The dark theme with lighter surfaces, borders and text.
    DarkBright,
    Light,
}

