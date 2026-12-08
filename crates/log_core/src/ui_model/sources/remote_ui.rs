//! Servers, the SSH hub and what goes with them, without the dialogs that
//! hold native inputs (the Server form, the picker, the sign-in and secret
//! prompts, the Open in Full dialog): those stay with the shell until the
//! 3.7b rewrite gives them `TextField`s, and the shell reports which of them
//! is open (`ShellDialogs`).

use crate::remote::{HostKeyRequest, KnownHosts, Keychain, RemoteHub, SecretStore, ServerStore, SignInRequest};
use crate::workspace::session::app_data_dir;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub fn servers_path() -> PathBuf {
    app_data_dir().join("servers.json")
}

pub fn known_hosts_path() -> PathBuf {
    app_data_dir().join("known_hosts.json")
}

/// The Rotated Files next to the files about to be downloaded, to tick.
pub struct DownloadOptions {
    pub space_name: String,
    pub files: Vec<crate::workspace::log_space::LogFile>,
    /// Per file, its Rotated Files newest first and which are ticked.
    pub rotated: Vec<Vec<crate::remote::rotated::RotatedFile>>,
    pub ticked: Vec<Vec<bool>>,
}

/// A download in progress, or just finished.
pub struct DownloadState {
    /// The Log Space the files came from (names the new Imported Log Space).
    pub space_name: String,
    pub dir: PathBuf,
    /// Local names, in order.
    pub names: Vec<String>,
    pub progress: Arc<crate::remote::download::Progress>,
    /// `None` while running.
    pub outcome: Option<Result<Vec<String>, String>>,
}

/// Which dialogs that hold native inputs are open, as the shell reports them
/// (they are not in the model yet). Read by `dialog_flags`, which Escape uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShellDialogs {
    pub sign_in: bool,
    pub secret_prompt: bool,
    pub servers_dialog: bool,
    pub ssh_import: bool,
    pub server_form: bool,
    pub remote_picker: bool,
}

/// Servers, the hub and the data of the dialogs that go with them.
pub struct RemoteUi {
    pub servers: ServerStore,
    /// The same Servers, read by the sources when they connect.
    pub shared_servers: Arc<Mutex<ServerStore>>,
    pub hub: Option<Arc<RemoteHub>>,
    pub known_hosts: Arc<Mutex<KnownHosts>>,
    /// Host keys waiting for the user's answer, the first one shown.
    pub host_prompts: VecDeque<HostKeyRequest>,
    /// Sign-in Prompts waiting for the user, the first one shown.
    pub sign_in_prompts: VecDeque<SignInRequest>,
    pub download: Option<DownloadState>,
    /// The Rotated Files to tick before a download.
    pub download_options: Option<DownloadOptions>,
    /// Remote Files chosen for the New Log Space being made, as
    /// `(server id, server name, path)`.
    pub new_space_files: Vec<(String, String, String)>,
    /// Live Globs chosen for the New Log Space, as `(server id, server name,
    /// folder, pattern)`.
    pub new_space_globs: Vec<(String, String, String, String)>,
    /// Starting Time of each Remote File chosen for the New Log Space, by
    /// `(server id, path)`: the one typed in the picker that added it.
    pub new_space_starts: HashMap<(String, String), String>,
    /// What the file picker remembers, and where it is written.
    pub picker_state: crate::remote::picker_state::PickerState,
    pub picker_state_path: PathBuf,
    /// Remote Commands chosen for the New Log Space: `(server id, server name,
    /// command, preset)`.
    pub new_space_commands: Vec<(String, String, String, Option<crate::remote::PresetFields>)>,
    pub secrets: Arc<dyn SecretStore>,
}

impl RemoteUi {
    pub fn load() -> Self {
        Self::with_paths(&servers_path(), &known_hosts_path(), Arc::new(Keychain))
    }

    pub fn with_paths(servers: &std::path::Path, known: &std::path::Path, secrets: Arc<dyn SecretStore>) -> Self {
        let store = ServerStore::load(servers);
        // Next to `servers.json`.
        let picker_state_path = servers.with_file_name("picker_state.json");
        Self {
            shared_servers: Arc::new(Mutex::new(store.clone())),
            servers: store,
            hub: None,
            known_hosts: Arc::new(Mutex::new(KnownHosts::load(known))),
            host_prompts: VecDeque::new(),
            sign_in_prompts: VecDeque::new(),
            download: None,
            download_options: None,
            new_space_files: Vec::new(),
            new_space_globs: Vec::new(),
            new_space_starts: HashMap::new(),
            picker_state: crate::remote::picker_state::PickerState::load(&picker_state_path),
            picker_state_path,
            new_space_commands: Vec::new(),
            secrets,
        }
    }
}
