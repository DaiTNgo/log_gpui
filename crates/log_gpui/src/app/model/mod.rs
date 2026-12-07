//! `AppModel`: the state of the app, partitioned by owning group (P0.2 of
//! migrate-to-native-shell). `AppView` holds one, plus what only GPUI needs.
//! See `openspec/changes/migrate-to-native-shell/ui-model-map.md` section 1.
//!
//! It lives in `log_gpui` for now: its fields name types (`FilterScan`,
//! `LiveRuntime`, `RemoteUi`, ...) that move to `log_core::ui_model::<dir>`
//! with their group (3.2 to 3.8). Each group moves its `State` then; the join
//! step moves `AppModel` itself.

pub mod workspace;
pub mod view;
pub mod query;
pub mod histogram;
pub mod focus;
pub mod sources;
pub mod settings;

pub struct AppModel {
    pub workspace: workspace::State,
    pub view: view::State,
    pub query: query::State,
    pub histogram: histogram::State,
    pub focus: focus::State,
    pub sources: sources::State,
    pub settings: settings::State,
}

/// The `Cx` a command on `AppModel` gets.
pub type Cx = log_core::ui_model::Cx<AppModel>;

impl log_core::ui_model::ports::WithCx for AppModel {
    type Cx<'a> = Cx;
}
