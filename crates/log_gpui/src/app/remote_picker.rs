//! Logic: choosing files on a Server: browse folders over SFTP, type a path,
//! or type a glob. The chosen files and Live Globs are added to a New Log
//! Space or to a Remote Log Space.

use super::AppView;
use crate::remote::browse::{
    DirEntry, Resolved, SortKey, SortOrder, dirname, filter_entries, join, list_dir, resolve_input, sort_entries,
};
use crate::remote::{ConnectError, Server, ServerStore};
use gpui::{AppContext as _, Context, Entity, Window};
use gpui_component::input::{InputEvent, InputState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerTarget {
    NewSpace,
    AddTo(String),
    /// Edit one member of a Remote Log Space with the dialog that added it.
    Edit { space_id: String, member: EditMember },
}

/// The member of a Remote Log Space an Edit dialog changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditMember {
    /// A Remote File, by `file_id`.
    File(String),
    /// A Live Glob, by `glob_id`.
    Glob(String),
    /// A Remote Command, by `file_id`.
    Command(String),
}

/// What the member was when its Edit dialog opened: Save is off while the
/// dialog still says the same.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditOriginal {
    /// The file or glob (not for a Remote Command).
    pub staged: Option<Staged>,
    /// Starting Time of a Remote File, as stored.
    pub start_time: String,
    /// Server and command of a Remote Command, and the Command Preset it was
    /// written from.
    pub command: Option<(String, String, Option<crate::remote::PresetFields>)>,
}

/// What an edited Live Glob would do, shown before Save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobPreview {
    /// The glob the plan is for.
    pub staged: Staged,
    /// `None` while the folder is listed.
    pub plan: Option<crate::workspace::log_space::GlobEditPlan>,
    pub error: Option<String>,
}

impl GlobPreview {
    /// `+N files · −M files · K kept`.
    pub fn summary(&self) -> Option<String> {
        let plan = self.plan.as_ref()?;
        let files = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
        Some(format!("+{} · \u{2212}{} · {} kept", files(plan.add.len()), files(plan.remove.len()), plan.keep.len()))
    }
}

/// Something chosen in the picker, waiting for Done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Staged {
    File { server_id: String, path: String },
    Glob { server_id: String, dir: String, pattern: String },
}

impl Staged {
    pub fn server_id(&self) -> &str {
        match self {
            Staged::File { server_id, .. } | Staged::Glob { server_id, .. } => server_id,
        }
    }

    /// The path, or the glob as typed.
    pub fn path(&self) -> String {
        match self {
            Staged::File { path, .. } => path.clone(),
            Staged::Glob { dir, pattern, .. } => join(dir, pattern),
        }
    }

    pub fn is_glob(&self) -> bool {
        matches!(self, Staged::Glob { .. })
    }

    pub fn set_server_id(&mut self, id: &str) {
        match self {
            Staged::File { server_id, .. } | Staged::Glob { server_id, .. } => *server_id = id.to_string(),
        }
    }
}

/// The most rows of a folder drawn at once; the filter narrows the rest.
pub const MAX_PICKER_ROWS: usize = 2_000;

/// What the picker adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PickerTab {
    #[default]
    Files,
    Command,
}

/// The small sign-in form shown when the agent was refused by a Server
/// made by Quick Connect: a password or a key file typed here.
pub struct QuickLogin {
    pub server_id: String,
    pub server_name: String,
    pub use_key: bool,
    pub remember: bool,
    /// Password, or key passphrase (created while rendering).
    pub secret: Option<Entity<InputState>>,
    pub key_path: Option<Entity<InputState>>,
    pub error: Option<String>,
}

pub struct RemotePicker {
    pub tab: PickerTab,
    /// The Quick Connect field.
    pub quick_input: Option<Entity<InputState>>,
    /// Servers made by Quick Connect and not saved yet; saved when a file of
    /// theirs is added with Done.
    pub quick_servers: Vec<Server>,
    /// Typed secrets of those Servers, with "Remember", for the save.
    pub quick_secrets: std::collections::HashMap<String, (String, bool)>,
    /// What to add once the Quick Connect Server is connected.
    pub quick_pending: Option<String>,
    pub quick_login: Option<QuickLogin>,
    /// The Command tab.
    pub command: super::remote_command::CommandForm,
    pub target: PickerTarget,
    pub server_id: Option<String>,
    pub dir: String,
    pub entries: Vec<DirEntry>,
    /// What the picker is waiting on, if anything.
    pub busy: Option<PickerBusy>,
    pub error: Option<String>,
    /// What the last add did ("Added 3 files"), shown muted.
    pub info: Option<String>,
    /// What was chosen so far, on any Server.
    pub staged: Vec<Staged>,
    pub sort: SortOrder,
    /// What the filter field holds.
    pub filter: String,
    /// The path field, created while rendering.
    pub input: Option<Entity<InputState>>,
    pub filter_input: Option<Entity<InputState>>,
    /// Starting Time for the files added, as typed (empty: the last lines).
    pub start_time: String,
    pub start_input: Option<Entity<InputState>>,
    /// The search field of the Server chooser.
    pub server_search: Option<Entity<InputState>>,
    /// The fields are emptied at the next render (it needs a window).
    pub clear_input: bool,
    pub clear_filter: bool,
    /// Text to put in the path field and the Starting Time field at the next
    /// render (an Edit dialog opens with the member's values).
    pub set_input: Option<String>,
    pub set_start: Option<String>,
    /// Edit only: what the member was.
    pub original: Option<EditOriginal>,
    /// Edit of a Live Glob: what the glob typed now would do.
    pub glob_preview: Option<GlobPreview>,
    /// Done was pressed with a path typed and not added yet: it is checked
    /// first, and Done goes on once it is added.
    confirm_after_resolve: bool,
    /// Only the answers to the latest check and the latest preview count: a
    /// dialog closed or changed meanwhile drops them.
    resolve_request: u64,
    preview_request: u64,
    /// Only the answer to the latest request is shown.
    request: u64,
}

/// What the picker waits on, said in the words the user sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerBusy {
    /// Listing a folder (`None`: the home folder). Its rows are hidden
    /// meanwhile, so a row of the folder being left cannot be clicked.
    Listing(Option<String>),
    /// Checking what was typed: a path, or a glob to match.
    Resolving(String),
}

impl PickerBusy {
    pub fn label(&self) -> String {
        match self {
            PickerBusy::Listing(Some(dir)) => format!("Listing {dir}\u{2026}"),
            PickerBusy::Listing(None) => "Listing the home folder\u{2026}".into(),
            PickerBusy::Resolving(text) if is_glob(text) => format!("Matching {}\u{2026}", text.trim()),
            PickerBusy::Resolving(text) => format!("Checking {}\u{2026}", text.trim()),
        }
    }
}

fn is_glob(text: &str) -> bool {
    text.contains(['*', '?', '['])
}

/// What one add did, for the line under the path field.
pub fn added_message(added_files: usize, skipped_files: usize, added_globs: usize, skipped_globs: usize) -> Option<String> {
    let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let mut parts = Vec::new();
    if added_files > 0 {
        parts.push(plural(added_files, "file", "files"));
    }
    if added_globs > 0 {
        parts.push(plural(added_globs, "Live Glob", "Live Globs"));
    }
    let skipped = skipped_files + skipped_globs;
    let already = (skipped > 0).then(|| format!("{skipped} already chosen"));
    match (parts.is_empty(), already) {
        (true, None) => None,
        (true, Some(already)) => Some(format!("Nothing new: {already}")),
        (false, None) => Some(format!("Added {}", parts.join(" and "))),
        (false, Some(already)) => Some(format!("Added {} ({already})", parts.join(" and "))),
    }
}

impl RemotePicker {
    /// The line the file list shows instead of rows, if any: what it is
    /// loading, or why it is empty.
    pub fn list_notice(&self) -> Option<String> {
        match &self.busy {
            Some(busy @ PickerBusy::Listing(_)) => return Some(busy.label()),
            _ => {}
        }
        if !self.visible_entries().is_empty() {
            return None;
        }
        if self.entries.is_empty() {
            Some("This folder is empty".into())
        } else {
            Some("Nothing in this folder matches the filter".into())
        }
    }

    /// Whether the folder's rows are drawn (not while another is listed).
    pub fn shows_rows(&self) -> bool {
        !matches!(self.busy, Some(PickerBusy::Listing(_)))
    }

    pub fn is_staged(&self, server_id: &str, path: &str) -> bool {
        self.staged
            .iter()
            .any(|s| matches!(s, Staged::File { server_id: sid, path: p } if sid == server_id && p == path))
    }

    /// The listing after the filter and the sort.
    pub fn visible_entries(&self) -> Vec<&DirEntry> {
        let mut entries = filter_entries(&self.entries, &self.filter);
        sort_entries(&mut entries, self.sort);
        entries
    }
}

/// What a request to a Server found.
enum Listing {
    Dir {
        dir: String,
        entries: Vec<DirEntry>,
        /// The remembered folder that could not be opened, when this is home.
        unavailable: Option<String>,
    },
}

type LoadError = (String, Option<ConnectError>);

fn describe(e: ConnectError) -> String {
    e.message()
}

async fn home_dir(sftp: &russh_sftp::client::SftpSession) -> Result<String, LoadError> {
    sftp.canonicalize(".").await.map_err(|e| (e.to_string(), None))
}

/// How a load treats a failure.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LoadKind {
    /// The user chose a Server: open its remembered folder, home when it is
    /// gone.
    Open,
    /// The user moved within the Server: on failure stay where they are.
    Navigate,
}

impl AppView {
    /// Open the picker for a New Log Space or for an existing Remote Log
    /// Space. Without any Server it opens the Servers dialog instead.
    pub fn open_remote_picker(&mut self, target: PickerTarget, cx: &mut Context<Self>) {
        if self.model.sources.remote.servers.servers.is_empty() {
            self.open_servers_dialog(cx);
            self.new_server_form(cx);
            return;
        }
        let locked = self.picker_device_for(&target);
        let first = locked.unwrap_or_else(|| self.model.sources.remote.servers.servers[0].id.clone());
        self.remote_gui.picker = Some(RemotePicker {
            tab: PickerTab::Files,
            quick_input: None,
            quick_servers: Vec::new(),
            quick_secrets: Default::default(),
            quick_pending: None,
            quick_login: None,
            command: Default::default(),
            target,
            server_id: None,
            dir: "/".into(),
            entries: Vec::new(),
            busy: None,
            info: None,
            error: None,
            staged: Vec::new(),
            sort: self.model.sources.remote.picker_state.sort,
            filter: String::new(),
            input: None,
            filter_input: None,
            start_time: String::new(),
            start_input: None,
            server_search: None,
            clear_input: false,
            clear_filter: false,
            set_input: None,
            set_start: None,
            original: None,
            glob_preview: None,
            confirm_after_resolve: false,
            resolve_request: 0,
            preview_request: 0,
            request: 0,
        });
        self.picker_select_server(&first, cx);
    }

    pub fn close_remote_picker(&mut self, cx: &mut Context<Self>) {
        self.remote_gui.picker = None;
        cx.notify();
    }

    /// Create the fields of a freshly opened picker, and empty them when asked.
    pub fn sync_remote_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_command_form(window, cx);
        self.sync_quick_connect(window, cx);
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        if picker.clear_input {
            picker.clear_input = false;
            if let Some(input) = picker.input.clone() {
                input.update(cx, |state, cx| state.set_value(gpui::SharedString::from(""), window, cx));
            }
        }
        if picker.clear_filter {
            picker.clear_filter = false;
            if let Some(input) = picker.filter_input.clone() {
                input.update(cx, |state, cx| state.set_value(gpui::SharedString::from(""), window, cx));
            }
        }
        if picker.input.is_none() {
            let input =
                cx.new(|cx| InputState::new(window, cx).placeholder("/var/log/app/*.log or /var/log/app.log"));
            cx.subscribe_in(&input, window, |this: &mut Self, _input, event: &InputEvent, _window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.picker_add_typed(cx);
                }
            })
            .detach();
            picker.input = Some(input);
        }
        if picker.server_search.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search Servers"));
            cx.subscribe_in(&input, window, |this: &mut Self, input, event: &InputEvent, _window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    let query = input.read(cx).value().to_string();
                    let first = crate::remote::server_search::first_match(&this.model.sources.remote.servers.servers, &query)
                        .map(|s| s.id.clone());
                    if let Some(id) = first {
                        this.picker_select_server(&id, cx);
                    }
                }
                _ => {}
            })
            .detach();
            picker.server_search = Some(input);
        }
        if picker.filter_input.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter this folder"));
            cx.subscribe_in(&input, window, |this: &mut Self, input, event: &InputEvent, _window, cx| {
                if let InputEvent::Change = event {
                    let text = input.read(cx).value().to_string();
                    if let Some(picker) = this.remote_gui.picker.as_mut() {
                        picker.filter = text;
                    }
                    cx.notify();
                }
            })
            .detach();
            picker.filter_input = Some(input);
        }
        if picker.start_input.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder("Optional: 1h, 30m, 2d, 10:42, 2026-10-19 10:00")
            });
            cx.subscribe_in(&input, window, |this: &mut Self, input, event: &InputEvent, _window, cx| {
                if let InputEvent::Change = event {
                    let text = input.read(cx).value().to_string();
                    if let Some(picker) = this.remote_gui.picker.as_mut() {
                        picker.start_time = text;
                    }
                    cx.notify();
                }
            })
            .detach();
            picker.start_input = Some(input);
        }
        if let (Some(input), true) = (picker.input.clone(), picker.set_input.is_some()) {
            let text = picker.set_input.take().unwrap_or_default();
            input.update(cx, |state, cx| state.set_value(text, window, cx));
        }
        if let (Some(input), true) = (picker.start_input.clone(), picker.set_start.is_some()) {
            let text = picker.set_start.take().unwrap_or_default();
            input.update(cx, |state, cx| state.set_value(text, window, cx));
        }
    }

    /// Whether the Starting Time typed in the picker can be read.
    pub fn picker_start_error(&self) -> Option<String> {
        let picker = self.remote_gui.picker.as_ref()?;
        let text = picker.start_time.trim();
        if text.is_empty() || crate::remote::starting_time::is_readable(text) {
            return None;
        }
        Some(crate::remote::starting_time::StartError::Invalid.to_string())
    }

    /// The Device a target Log Space listens to, if it has one already: a
    /// Log Space follows one Device only (L22). An Edit leaves out the
    /// member being edited, so a space's only member can move.
    pub fn picker_device_for(&self, target: &PickerTarget) -> Option<String> {
        let (space_id, except) = match target {
            PickerTarget::NewSpace => return self.new_space_device(),
            PickerTarget::AddTo(space_id) => (space_id, None),
            PickerTarget::Edit { space_id, member } => (
                space_id,
                Some(match member {
                    EditMember::File(id) | EditMember::Glob(id) | EditMember::Command(id) => id.as_str(),
                }),
            ),
        };
        self.active_project()?.log_space(space_id)?.device(except).map(str::to_string)
    }

    /// The Device the picker is held to: the target Log Space's, or else
    /// the one of what was chosen so far.
    pub fn picker_locked_server(&self) -> Option<String> {
        let picker = self.remote_gui.picker.as_ref()?;
        self.picker_device_for(&picker.target)
            .or_else(|| picker.staged.first().map(|s| s.server_id().to_string()))
    }

    /// Why another Server cannot be chosen now, if it cannot.
    pub fn picker_lock_reason(&self) -> Option<String> {
        let locked = self.picker_locked_server()?;
        let device = self.picker_server(&locked).map(|s| s.name).unwrap_or(locked);
        let picker = self.remote_gui.picker.as_ref()?;
        let space = match &picker.target {
            PickerTarget::AddTo(id) | PickerTarget::Edit { space_id: id, .. } => {
                self.active_project().and_then(|p| p.log_space(id)).map(|s| s.name.clone())
            }
            PickerTarget::NewSpace => None,
        };
        Some(match space {
            Some(name) => format!("{name} listens to {device} only"),
            None => format!("A Log Space listens to one Device: remove the files of {device} to choose another"),
        })
    }

    pub fn picker_select_server(&mut self, server_id: &str, cx: &mut Context<Self>) {
        if self.picker_locked_server().is_some_and(|locked| locked != server_id) {
            let reason = self.picker_lock_reason();
            if let Some(picker) = self.remote_gui.picker.as_mut() {
                picker.error = reason;
            }
            cx.notify();
            return;
        }
        let remembered = self.model.sources.remote.picker_state.last_dir(server_id).map(str::to_string);
        let on_files = if let Some(picker) = self.remote_gui.picker.as_mut() {
            picker.server_id = Some(server_id.to_string());
            picker.entries.clear();
            picker.error = None;
            picker.command.suggestions.clear();
            picker.command.suggestions_error = None;
            picker.tab == PickerTab::Files
        } else {
            false
        };
        if on_files {
            self.load_picker_dir(remembered, LoadKind::Open, cx);
        } else {
            self.command_load_suggestions(cx);
            cx.notify();
        }
    }

    /// List `dir` (the Server's home folder when `None`). A failure leaves
    /// the folder that was open as it was.
    pub fn picker_load(&mut self, dir: Option<String>, cx: &mut Context<Self>) {
        self.load_picker_dir(dir, LoadKind::Navigate, cx);
    }

    fn load_picker_dir(&mut self, dir: Option<String>, kind: LoadKind, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        let Some(server_id) = picker.server_id.clone() else { return };
        picker.busy = Some(PickerBusy::Listing(dir.clone()));
        picker.error = None;
        picker.request += 1;
        let request = picker.request;
        let hub = self.remote_hub(cx);
        let store: ServerStore = self.picker_store();
        let task = hub.spawn({
            let hub = hub.clone();
            let server_id = server_id.clone();
            async move {
                let session = hub.session(&store, &server_id).await.map_err(|e| (e.message(), Some(e)))?;
                let sftp = session.open_sftp().await.map_err(|e| (e, None))?;
                let (dir, unavailable, entries) = match dir {
                    Some(dir) => match list_dir(&sftp, &dir).await {
                        Ok(entries) => (dir, None, entries),
                        Err(_) if kind == LoadKind::Open => {
                            let home = home_dir(&sftp).await?;
                            let entries = list_dir(&sftp, &home).await.map_err(|e| (e, None))?;
                            (home, Some(dir), entries)
                        }
                        Err(message) => return Err((message, None)),
                    },
                    None => {
                        let home = home_dir(&sftp).await?;
                        let entries = list_dir(&sftp, &home).await.map_err(|e| (e, None))?;
                        (home, None, entries)
                    }
                };
                Ok::<_, LoadError>(Listing::Dir { dir, entries, unavailable })
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let server = this.remote_gui.picker.as_ref().and_then(|p| p.server_id.clone());
                let Some(picker) = this.remote_gui.picker.as_mut() else { return };
                if picker.request != request {
                    return;
                }
                picker.busy = None;
                match result {
                    Ok(Ok(Listing::Dir { dir, entries, unavailable })) => {
                        let changed = picker.dir != dir || picker.server_id != server;
                        picker.dir = dir.clone();
                        picker.entries = entries;
                        if changed || kind == LoadKind::Open {
                            picker.filter.clear();
                            picker.clear_filter = true;
                        }
                        picker.error = unavailable.map(|old| format!("{old} is no longer available"));
                        if let Some(server_id) = server {
                            if !crate::remote::quick::is_temporary(&server_id) {
                                this.model.sources.remote.picker_state.set_last_dir(&server_id, &dir);
                                this.save_picker_state();
                            }
                            // A Quick Connect string waits for this connection.
                            if let Some(path) = this.remote_gui.picker.as_mut().and_then(|p| p.quick_pending.take()) {
                                this.picker_add_text_on(path, vec![server_id], cx);
                            }
                        }
                    }
                    Ok(Err((message, connect))) => {
                        if kind == LoadKind::Open {
                            picker.entries.clear();
                        }
                        picker.error = Some(message);
                        match (connect, server) {
                            (Some(ConnectError::NeedsSecret { server_id, .. }), Some(_)) => {
                                if !crate::remote::quick::is_temporary(&server_id) {
                                    this.open_secret_prompt(&server_id, cx);
                                }
                            }
                            (Some(ConnectError::AgentRejected { .. } | ConnectError::AgentUnavailable { .. }), Some(sid))
                                if crate::remote::quick::is_temporary(&sid) =>
                            {
                                this.open_quick_login(&sid);
                            }
                            _ => {}
                        }
                    }
                    Err(e) => {
                        picker.error = Some(format!("Could not reach the server: {e}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Write what the picker remembers.
    pub(crate) fn save_picker_state(&self) {
        let _ = self.model.sources.remote.picker_state.save_to(&self.model.sources.remote.picker_state_path);
    }

    pub fn picker_open_dir(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_ref() else { return };
        let dir = join(&picker.dir, name);
        self.picker_load(Some(dir), cx);
    }

    pub fn picker_up(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_ref() else { return };
        let parent = dirname(&picker.dir);
        self.picker_load(Some(parent), cx);
    }

    /// The shortcut to the Server's home folder.
    pub fn picker_go_home(&mut self, cx: &mut Context<Self>) {
        self.picker_load(None, cx);
    }

    /// The shortcut to `/var/log`.
    pub fn picker_go_var_log(&mut self, cx: &mut Context<Self>) {
        self.picker_load(Some("/var/log".to_string()), cx);
    }

    /// Click a column header: sort by it, or flip the direction.
    pub fn picker_sort_by(&mut self, key: SortKey, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        picker.sort = picker.sort.toggled(key);
        self.model.sources.remote.picker_state.sort = picker.sort;
        self.save_picker_state();
        cx.notify();
    }

    /// Tick or untick a file of the listing.
    pub fn picker_toggle_file(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        let Some(server_id) = picker.server_id.clone() else { return };
        let path = join(&picker.dir, name);
        let item = Staged::File { server_id, path };
        if let Some(EditOriginal { staged, .. }) = picker.original.as_ref() {
            // An Edit holds one file: the one ticked replaces it. A Live Glob
            // is not turned into a file.
            if matches!(staged, Some(Staged::File { .. })) {
                picker.staged = vec![item];
                picker.error = None;
            }
            cx.notify();
            return;
        }
        if let Some(pos) = picker.staged.iter().position(|s| *s == item) {
            picker.staged.remove(pos);
        } else {
            picker.staged.push(item);
        }
        cx.notify();
    }

    pub fn picker_unstage(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(picker) = self.remote_gui.picker.as_mut() {
            if index < picker.staged.len() {
                picker.staged.remove(index);
            }
        }
        cx.notify();
    }

    /// Add what the path field holds.
    pub fn picker_add_typed(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_ref() else { return };
        let Some(input) = picker.input.clone() else { return };
        let text = input.read(cx).value().to_string();
        self.picker_add_text(text, cx);
    }

    /// Click a Recent Path: it goes to the waiting list as if typed again.
    pub fn picker_add_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(server_id) = self.remote_gui.picker.as_ref().and_then(|p| p.server_id.clone()) else { return };
        let Some(recent) = self.model.sources.remote.picker_state.recent(&server_id).get(index).cloned() else { return };
        self.picker_add_text(recent.path, cx);
    }

    pub fn picker_remove_recent(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(server_id) = self.remote_gui.picker.as_ref().and_then(|p| p.server_id.clone()) else { return };
        self.model.sources.remote.picker_state.remove_recent(&server_id, index);
        self.save_picker_state();
        cx.notify();
    }

    pub fn picker_clear_recent(&mut self, cx: &mut Context<Self>) {
        let Some(server_id) = self.remote_gui.picker.as_ref().and_then(|p| p.server_id.clone()) else { return };
        self.model.sources.remote.picker_state.clear_recent(&server_id);
        self.save_picker_state();
        cx.notify();
    }

    /// Check `text` on the selected Server; what passes goes to the waiting
    /// list, a failure is reported with the Server's name.
    pub fn picker_add_text(&mut self, text: String, cx: &mut Context<Self>) {
        if text.trim().is_empty() {
            return;
        }
        let Some(selected) = self.remote_gui.picker.as_ref().and_then(|p| p.server_id.clone()) else { return };
        self.picker_add_text_on(text, vec![selected], cx);
    }

    /// Like `picker_add_text`, on exactly these Servers (the first is the
    /// selected one).
    pub fn picker_add_text_on(&mut self, text: String, targets: Vec<String>, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        let Some(selected) = targets.first().cloned() else { return };
        picker.busy = Some(PickerBusy::Resolving(text.clone()));
        picker.error = None;
        picker.info = None;
        picker.resolve_request += 1;
        let resolve = picker.resolve_request;
        let hub = self.remote_hub(cx);
        let store: ServerStore = self.picker_store();
        let tasks: Vec<_> = targets
            .into_iter()
            .map(|sid| {
                let task = hub.spawn({
                    let (hub, store, text, sid) = (hub.clone(), store.clone(), text.clone(), sid.clone());
                    async move {
                        let session = hub.session(&store, &sid).await.map_err(describe)?;
                        let sftp = session.open_sftp().await?;
                        // `~/…` is the user's home folder on that Server.
                        let text = match text.trim().strip_prefix("~/") {
                            Some(rest) => join(&home_dir(&sftp).await.map_err(|e| e.0)?, rest),
                            None => text,
                        };
                        resolve_input(&sftp, &text).await
                    }
                });
                (sid, task)
            })
            .collect();
        cx.spawn(async move |this, cx| {
            let mut results = Vec::new();
            for (sid, task) in tasks {
                results.push((sid, task.await));
            }
            this.update(cx, |this, cx| {
                // A dialog closed or reopened meanwhile ignores the answer.
                if this.remote_gui.picker.as_ref().is_some_and(|p| p.resolve_request == resolve) {
                    this.picker_resolved(&selected, results, cx)
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// What checking the typed text found on each Server: files and Live
    /// Globs go to the waiting list, a folder of the selected Server opens.
    #[allow(clippy::type_complexity)]
    pub fn picker_resolved(
        &mut self,
        selected: &str,
        results: Vec<(String, Result<Result<Resolved, String>, tokio::task::JoinError>)>,
        cx: &mut Context<Self>,
    ) {
        let names: Vec<(String, String)> = results
            .iter()
            .map(|(sid, _)| (sid.clone(), self.picker_server(sid).map(|s| s.name).unwrap_or_default()))
            .collect();
        let name_of = |sid: &str| names.iter().find(|(s, _)| s == sid).map(|(_, n)| n.clone()).unwrap_or_default();
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        if matches!(picker.busy, Some(PickerBusy::Resolving(_))) {
            picker.busy = None;
        }
        let mut errors = Vec::new();
        let mut open_dir = None;
        let (mut added_files, mut skipped_files, mut added_globs, mut skipped_globs) = (0, 0, 0, 0);
        if picker.original.is_some() {
            let kind_of_original = picker.original.as_ref().and_then(|o| o.staged.as_ref()).map(Staged::is_glob);
            let mut chosen = None;
            for (sid, result) in results {
                match result {
                    Ok(Ok(Resolved::Dir(dir))) => {
                        if sid == selected {
                            open_dir = Some(dir);
                        }
                    }
                    Ok(Ok(Resolved::Files(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            chosen.get_or_insert(Staged::File { server_id: sid.clone(), path });
                        }
                    }
                    Ok(Ok(Resolved::Glob { dir, pattern })) => {
                        chosen.get_or_insert(Staged::Glob { server_id: sid.clone(), dir, pattern });
                    }
                    Ok(Err(message)) => errors.push(format!("{}: {message}", name_of(&sid))),
                    Err(e) => errors.push(format!("{}: Could not reach the server: {e}", name_of(&sid))),
                }
            }
            if let Some(item) = chosen {
                if Some(item.is_glob()) != kind_of_original {
                    errors.push(if item.is_glob() {
                        "A file cannot become a Live Glob: remove it and add the Live Glob".to_string()
                    } else {
                        "A Live Glob cannot become a file: remove it and add the file".to_string()
                    });
                } else {
                    let is_glob = item.is_glob();
                    picker.staged = vec![item];
                    picker.glob_preview = None;
                    if is_glob {
                        self.picker_preview_glob(cx);
                    }
                }
            }
            let Some(picker) = self.remote_gui.picker.as_mut() else { return };
            picker.error = (!errors.is_empty()).then(|| errors.join("\n"));
            if open_dir.is_some() {
                picker.clear_input = true;
            }
            if let Some(dir) = open_dir {
                self.picker_load(Some(dir), cx);
                if !errors.is_empty() {
                    if let Some(picker) = self.remote_gui.picker.as_mut() {
                        picker.error = Some(errors.join("\n"));
                    }
                }
            }
            cx.notify();
            return;
        }
        for (sid, result) in results {
            match result {
                Ok(Ok(Resolved::Dir(dir))) => {
                    if sid == selected {
                        open_dir = Some(dir);
                    }
                }
                Ok(Ok(Resolved::Files(paths))) => {
                    for path in paths {
                        let item = Staged::File { server_id: sid.clone(), path };
                        if picker.staged.contains(&item) {
                            skipped_files += 1;
                        } else {
                            picker.staged.push(item);
                            added_files += 1;
                        }
                    }
                }
                Ok(Ok(Resolved::Glob { dir, pattern })) => {
                    let item = Staged::Glob { server_id: sid.clone(), dir, pattern };
                    if picker.staged.contains(&item) {
                        skipped_globs += 1;
                    } else {
                        picker.staged.push(item);
                        added_globs += 1;
                    }
                }
                Ok(Err(message)) => errors.push(format!("{}: {message}", name_of(&sid))),
                Err(e) => errors.push(format!("{}: Could not reach the server: {e}", name_of(&sid))),
            }
        }
        picker.error = (!errors.is_empty()).then(|| errors.join("\n"));
        picker.info = added_message(added_files, skipped_files, added_globs, skipped_globs);
        // Done waited for the typed path: go on unless it failed or named a
        // folder, which opens instead.
        let confirm = std::mem::take(&mut picker.confirm_after_resolve)
            && errors.is_empty()
            && open_dir.is_none()
            && !picker.staged.is_empty();
        if confirm {
            self.picker_confirm_now(cx);
            return;
        }
        // The typed text stays after an add, to be tweaked; opening a folder
        // empties it.
        if open_dir.is_some() {
            picker.clear_input = true;
        }
        if let Some(dir) = open_dir {
            self.picker_load(Some(dir), cx);
            // The load clears the error; keep what other Servers said.
            if !errors.is_empty() {
                if let Some(picker) = self.remote_gui.picker.as_mut() {
                    picker.error = Some(errors.join("\n"));
                }
            }
        }
        cx.notify();
    }

    /// The path typed in the picker when it is not in the waiting list yet:
    /// Done adds it too.
    pub fn picker_typed_pending(&self, cx: &gpui::App) -> Option<String> {
        let picker = self.remote_gui.picker.as_ref()?;
        let text = picker.input.as_ref()?.read(cx).value().trim().to_string();
        let listed = picker.staged.iter().any(|s| s.path() == text);
        (!text.is_empty() && !listed).then_some(text)
    }

    /// Done: a path still typed in the field is checked and added first,
    /// then everything chosen goes on (`picker_confirm_now`).
    pub fn picker_confirm(&mut self, cx: &mut Context<Self>) {
        if self.picker_start_error().is_some() {
            return;
        }
        if let Some(text) = self.picker_typed_pending(cx) {
            if let Some(picker) = self.remote_gui.picker.as_mut() {
                picker.confirm_after_resolve = true;
            }
            self.picker_add_text(text, cx);
            return;
        }
        self.picker_confirm_now(cx);
    }

    /// The chosen files and Live Globs go to the New Log Space or the
    /// Remote Log Space, and each Server remembers what was really added.
    pub fn picker_confirm_now(&mut self, cx: &mut Context<Self>) {
        if self.picker_start_error().is_some() {
            return;
        }
        let Some(picker) = self.remote_gui.picker.take() else { return };
        let start = picker.start_time.trim().to_string();
        let server_name = |sid: &str| self.model.sources.remote.servers.get(sid).map(|s| s.name.clone());
        let _ = &server_name;
        let mut picker = picker;
        self.save_quick_servers(&mut picker, cx);
        let server_name = |sid: &str| self.model.sources.remote.servers.get(sid).map(|s| s.name.clone());
        let mut files: Vec<(String, String, String)> = Vec::new();
        let mut globs: Vec<(String, String, String, String)> = Vec::new();
        for item in &picker.staged {
            let Some(name) = server_name(item.server_id()) else { continue };
            match item {
                Staged::File { server_id, path } => files.push((server_id.clone(), name, path.clone())),
                Staged::Glob { server_id, dir, pattern } => {
                    globs.push((server_id.clone(), name, dir.clone(), pattern.clone()))
                }
            }
        }
        let mut remembered: Vec<(String, String, bool)> = Vec::new();
        match picker.target {
            PickerTarget::NewSpace => {
                // Local files already chosen: this Log Space follows this computer.
                if let Some(reason) = self.new_space_remote_blocked() {
                    self.model.workspace.notice = Some(reason);
                    cx.notify();
                    return;
                }
                for file in files {
                    // The Starting Time goes with the files of this Add only;
                    // one chosen again takes the new Starting Time.
                    if !start.is_empty() {
                        self.model.sources.remote.new_space_starts.insert((file.0.clone(), file.2.clone()), start.clone());
                    }
                    if !self.model.sources.remote.new_space_files.contains(&file) {
                        remembered.push((file.0.clone(), file.2.clone(), false));
                        self.model.sources.remote.new_space_files.push(file);
                    }
                }
                for glob in globs {
                    if !self.model.sources.remote.new_space_globs.contains(&glob) {
                        remembered.push((glob.0.clone(), join(&glob.2, &glob.3), true));
                        self.model.sources.remote.new_space_globs.push(glob);
                    }
                }
                self.refresh_suggested_name();
            }
            PickerTarget::AddTo(space_id) => {
                remembered = self.add_remote_items_to_space(&space_id, files, globs, cx);
                if !start.is_empty() {
                    self.set_start_time_for_added(&space_id, &remembered, &start);
                }
            }
            // Save has its own button (`picker_save_edit`).
            PickerTarget::Edit { .. } => {}
        }
        for (server_id, path, is_glob) in remembered {
            self.model.sources.remote.picker_state.add_recent(&server_id, &path, is_glob);
        }
        self.save_picker_state();
        cx.notify();
    }

    /// Give the Remote Files just added (`(server id, path, is glob)`) the
    /// Starting Time. Files of a Live Glob are left as they are.
    fn set_start_time_for_added(&mut self, space_id: &str, added: &[(String, String, bool)], start: &str) {
        if let Some(space) = self.active_project_mut().and_then(|p| p.log_space_mut(space_id)) {
            for (server_id, path, is_glob) in added.iter().filter(|a| !a.2) {
                let _ = is_glob;
                if let Some(id) = space.remote_file_id(server_id, path) {
                    space.set_start_time(&id, Some(start.to_string()));
                }
            }
        }
    }

    /// Add Remote Files to a Remote Log Space; files it already has are
    /// skipped with a message.
    pub fn add_remote_files_to_space(
        &mut self,
        space_id: &str,
        files: Vec<(String, String, String)>,
        cx: &mut Context<Self>,
    ) {
        self.add_remote_items_to_space(space_id, files, Vec::new(), cx);
    }

    /// Add Remote Files and Live Globs `(server id, server name, dir,
    /// pattern)` to a Remote Log Space. Returns what was really added, as
    /// `(server id, path or glob, is glob)`.
    pub fn add_remote_items_to_space(
        &mut self,
        space_id: &str,
        files: Vec<(String, String, String)>,
        globs: Vec<(String, String, String, String)>,
        cx: &mut Context<Self>,
    ) -> Vec<(String, String, bool)> {
        use crate::workspace::log_space::AddGlobError;
        self.persist_active_session();
        let mut added = Vec::new();
        let mut notices = Vec::new();
        let mut new_globs = Vec::new();
        if let Some(space) = self.active_project_mut().and_then(|p| p.log_space_mut(space_id)) {
            if let Ok(outcome) = space.add_remote_files(&files) {
                if !outcome.skipped.is_empty() {
                    notices.push(format!("Already in this Log Space: {}", outcome.skipped.join(", ")));
                }
                for (server_id, _, path) in &files {
                    let added_here = space.remote_file_id(server_id, path).is_some_and(|id| outcome.added.contains(&id));
                    if added_here {
                        added.push((server_id.clone(), path.clone(), false));
                    }
                }
            }
            for (server_id, server_name, dir, pattern) in &globs {
                match space.add_live_glob(server_id, dir, pattern) {
                    Ok(glob_id) => {
                        added.push((server_id.clone(), join(dir, pattern), true));
                        new_globs.push(glob_id);
                    }
                    Err(AddGlobError::Duplicate) => {
                        notices.push(format!("Live Glob already in this Log Space: {server_name}:{}", join(dir, pattern)))
                    }
                    Err(AddGlobError::WrongKind) => {}
                }
            }
        }
        if !notices.is_empty() {
            self.model.workspace.notice = Some(notices.join("; "));
        }
        self.refresh_after_space_change(cx);
        if !new_globs.is_empty() {
            self.sync_glob_watchers(cx);
        }
        added
    }
}

// ── Editing a Remote File or a Live Glob ───────────────────────────────────

impl AppView {
    /// Open the dialog that added a Remote File or a Live Glob on it, filled
    /// with its values and holding only it. (A Remote Command opens the
    /// command dialog: `open_remote_command_edit`.)
    pub fn open_remote_edit(&mut self, space_id: &str, member: EditMember, cx: &mut Context<Self>) {
        let (staged, start) = {
            let Some(space) = self.active_project().and_then(|p| p.log_space(space_id)) else { return };
            match &member {
                EditMember::File(file_id) => {
                    let Some(remote) = space.file(file_id).and_then(|f| f.remote.as_ref()) else { return };
                    let Some(path) = remote.path() else { return };
                    (
                        Staged::File { server_id: remote.server_id.clone(), path: path.to_string() },
                        remote.start_time.clone().unwrap_or_default(),
                    )
                }
                EditMember::Glob(glob_id) => {
                    let Some(glob) = space.glob(glob_id) else { return };
                    (
                        Staged::Glob { server_id: glob.server_id.clone(), dir: glob.dir.clone(), pattern: glob.pattern.clone() },
                        String::new(),
                    )
                }
                EditMember::Command(file_id) => {
                    let file_id = file_id.clone();
                    return self.open_remote_command_edit(space_id, &file_id, cx);
                }
            }
        };
        let target = PickerTarget::Edit { space_id: space_id.to_string(), member };
        self.open_remote_picker(target, cx);
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        let (server_id, dir, typed) = match &staged {
            Staged::File { server_id, path } => (server_id.clone(), dirname(path), path.clone()),
            Staged::Glob { server_id, dir, pattern } => (server_id.clone(), dir.clone(), join(dir, pattern)),
        };
        picker.server_id = Some(server_id);
        picker.original = Some(EditOriginal { staged: Some(staged.clone()), start_time: start.clone(), command: None });
        picker.staged = vec![staged];
        picker.start_time = start.clone();
        picker.set_input = Some(typed);
        picker.set_start = Some(start);
        self.load_picker_dir(Some(dir), LoadKind::Open, cx);
    }

    /// Whether this is an Edit dialog.
    pub fn picker_is_edit(&self) -> bool {
        self.remote_gui.picker.as_ref().is_some_and(|p| matches!(p.target, PickerTarget::Edit { .. }))
    }

    /// Whether the dialog says something other than the Remote File or Live
    /// Glob it edits, and the change can be saved: the Live Glob's preview has
    /// arrived.
    pub fn picker_edit_can_save(&self) -> bool {
        let Some(picker) = self.remote_gui.picker.as_ref() else { return false };
        let Some(original) = picker.original.as_ref().filter(|o| o.staged.is_some()) else { return false };
        if picker.busy.is_some() || self.picker_start_error().is_some() {
            return false;
        }
        let [item] = picker.staged.as_slice() else { return false };
        match item {
            Staged::File { .. } => {
                Some(item) != original.staged.as_ref() || picker.start_time.trim() != original.start_time.trim()
            }
            Staged::Glob { .. } => {
                Some(item) != original.staged.as_ref()
                    && picker.glob_preview.as_ref().is_some_and(|p| p.staged == *item && p.plan.is_some())
            }
        }
    }

    /// The warning beside Save, when saving drops something: the Markers of a
    /// Remote File that becomes another file.
    pub fn picker_edit_warning(&self) -> Option<&'static str> {
        let picker = self.remote_gui.picker.as_ref()?;
        let PickerTarget::Edit { space_id, member: EditMember::File(file_id) } = &picker.target else { return None };
        let original = picker.original.as_ref()?.staged.as_ref()?;
        let [item] = picker.staged.as_slice() else { return None };
        if item == original {
            return None;
        }
        let file = self.active_project()?.log_space(space_id)?.file(file_id)?;
        (!file.markers.is_empty()).then_some("Markers on this file will be removed")
    }

    /// List the folder of the Live Glob typed in an Edit dialog and work out
    /// what saving would do. The answer of a dialog changed or closed
    /// meanwhile is dropped.
    pub(crate) fn picker_preview_glob(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.remote_gui.picker.as_mut() else { return };
        let PickerTarget::Edit { space_id, member: EditMember::Glob(glob_id) } = picker.target.clone() else { return };
        let Some(staged) = picker.staged.first().cloned() else { return };
        let Staged::Glob { server_id, dir, pattern } = staged.clone() else { return };
        picker.preview_request += 1;
        let request = picker.preview_request;
        picker.glob_preview = Some(GlobPreview { staged: staged.clone(), plan: None, error: None });
        let hub = self.remote_hub(cx);
        let store: ServerStore = self.picker_store();
        let task = hub.spawn({
            let (hub, server_id, dir) = (hub.clone(), server_id.clone(), dir.clone());
            async move {
                let session = hub.session(&store, &server_id).await.map_err(|e| e.message())?;
                let sftp = session.open_sftp().await?;
                list_dir(&sftp, &dir).await
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.remote_gui.picker.as_ref().is_none_or(|p| p.preview_request != request) {
                    return;
                }
                let preview = match result {
                    Ok(Ok(entries)) => {
                        match this.glob_edit_plan(&space_id, &glob_id, &server_id, &dir, &pattern, &entries) {
                            Some(plan) => GlobPreview { staged: staged.clone(), plan: Some(plan), error: None },
                            None => GlobPreview { staged: staged.clone(), plan: None, error: Some("The Live Glob is gone".into()) },
                        }
                    }
                    Ok(Err(message)) => GlobPreview { staged: staged.clone(), plan: None, error: Some(message) },
                    Err(e) => GlobPreview {
                        staged: staged.clone(),
                        plan: None,
                        error: Some(format!("Could not reach the server: {e}")),
                    },
                };
                if let Some(picker) = this.remote_gui.picker.as_mut() {
                    picker.glob_preview = Some(preview);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Save in an Edit dialog of a Remote File or a Live Glob. A change that
    /// cannot be applied leaves the dialog open with the reason.
    pub fn picker_save_edit(&mut self, cx: &mut Context<Self>) {
        if !self.picker_edit_can_save() {
            return;
        }
        let Some(picker) = self.remote_gui.picker.as_ref() else { return };
        let PickerTarget::Edit { space_id, member } = picker.target.clone() else { return };
        let Some(item) = picker.staged.first().cloned() else { return };
        let result = match (member, item) {
            (EditMember::File(file_id), Staged::File { server_id, path }) => {
                let start = Some(picker.start_time.clone());
                self.apply_remote_file_edit(&space_id, &file_id, &server_id, &path, start, cx)
            }
            (EditMember::Glob(glob_id), Staged::Glob { server_id, dir, pattern }) => {
                let plan = picker.glob_preview.as_ref().and_then(|p| p.plan.clone());
                match plan {
                    Some(plan) => self.apply_live_glob_edit(&space_id, &glob_id, &server_id, &dir, &pattern, &plan, cx),
                    None => return,
                }
            }
            _ => return,
        };
        match result {
            Ok(()) => self.close_remote_picker(cx),
            Err(message) => {
                if let Some(picker) = self.remote_gui.picker.as_mut() {
                    picker.error = Some(message);
                }
                cx.notify();
            }
        }
    }
}
