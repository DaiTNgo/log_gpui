//! `list_commands` and `run_command` (tasks 4.2, 4.3). STUB: replaced by
//! the real tools on merge; only the signatures are fixed here.

use super::bridge::WsHandle;

#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct RunCommand {
    /// The Command's id, as list_commands gives it.
    pub id: String,
}

pub async fn list_commands(ui: &WsHandle) -> Result<serde_json::Value, String> {
    let _ = ui;
    Err("list_commands is not available yet".to_string())
}

pub async fn run_command(ui: &WsHandle, a: RunCommand) -> Result<serde_json::Value, String> {
    let control = ui.on_ui(|w| w.set.prefs.with_untracked(|p| p.switch(crate::prefs::MCP_CONTROL))).await.map_err(|e| e.to_string())?;
    if !control {
        return Err("Allow control is off".to_string());
    }
    let _ = a.id;
    Err("run_command is not available yet".to_string())
}
