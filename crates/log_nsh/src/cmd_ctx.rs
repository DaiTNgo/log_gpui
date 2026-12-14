//! What a Command of the Command Palette runs on (openspec agent-group-mcp,
//! design decision 4; task 4.1): the window, the View it acts on, the
//! `args` it was given and who asked.
//!
//! One function per Command, whoever calls it: a Shortcut and the Command
//! Palette call it on the View shown with no `args` ([`Ctx::shown`]); MCP's
//! `run_command` on the View of its `target` with the `args` it was sent
//! (checked first by `cmd_args::check`). With no `args` a Command that asks
//! opens its dialog, picker or field; the dialog, once confirmed, calls the
//! same function again with the `args` filled in ([`Ctx::with_args`]).
//!
//! A View not on screen (an Agent Tab in the background) has only its own
//! signals: a Command acting for it sets that View's `selected`
//! ([`Ctx::show_line`]), never the window's list, and says nothing on the
//! status bar ([`Ctx::note`] gives the text back instead).

use crate::state::{TabView, ViewId, Ws};
use serde_json::{Value, json};

/// Why a Command acting on a log has none.
pub const NO_LOG: &str = "no Log Space shows in this tab";

/// Why a Command that acts on the window (its docks, the Bottom View, a
/// field, a picker) does not run for a View that is not on screen.
pub const OFF_SCREEN: &str = "acts on the window: it runs only on the tab shown";

/// Why nothing runs on the user's View while an Agent Tab shows: the user's
/// view is then kept in its Log Space, not in signals.
pub const USER_HIDDEN: &str = "the user's tab is not shown now (an Agent Tab is)";

/// One run of a Command.
#[derive(Clone)]
pub struct Ctx {
    pub w: Ws,
    /// The View it acts on: the user's (`ViewId::USER`) or an Agent Tab's.
    pub view: ViewId,
    /// Its arguments, an object by name (`Value::Null`: none, from a
    /// Shortcut or the Command Palette: a Command that asks, asks).
    pub args: Value,
    /// The agent that called it over MCP (None: the user).
    pub actor: Option<String>,
}

impl Ctx {
    /// The user's run: on the View shown, no `args` (a Shortcut, the Command Palette).
    pub fn shown(w: Ws) -> Ctx {
        Ctx { w, view: w.shown.get_untracked(), args: Value::Null, actor: None }
    }

    /// A run on View `view` with `args` (MCP's `run_command`).
    pub fn on(w: Ws, view: ViewId, args: Value, actor: Option<String>) -> Ctx {
        Ctx { w, view, args, actor }
    }

    /// The same run with `args`: a dialog confirmed calls its Command again with this.
    pub fn with_args(&self, args: Value) -> Ctx {
        Ctx { args, ..self.clone() }
    }

    /// Whether its View is the one the window shows (its list, docks and
    /// fields are then this View's).
    pub fn on_screen(&self) -> bool {
        self.w.shown.get_untracked() == self.view
    }

    /// Its View now. `Err` when it is the user's while an Agent Tab shows,
    /// or an Agent Tab closed since.
    pub fn tab_view(&self) -> Result<TabView, String> {
        if self.view.is_user() && !self.on_screen() {
            return Err(USER_HIDDEN.into());
        }
        self.w.view(self.view).ok_or_else(|| format!("there is no Agent Tab with view {} now (it was closed)", self.view.0))
    }

    /// The window, for what only the View on screen has (the list's
    /// scroll, the docks, the Bottom View, a field to focus, a picker).
    pub fn window(&self) -> Result<Ws, String> {
        if self.on_screen() { Ok(self.w) } else { Err(OFF_SCREEN.into()) }
    }

    /// Whether it was given any argument: a Command that asks, asks only without.
    pub fn has_args(&self) -> bool {
        self.args.as_object().is_some_and(|m| m.values().any(|v| !v.is_null()))
    }

    /// Argument `name`, if given (null counts as not given).
    pub fn arg(&self, name: &str) -> Option<&Value> {
        self.args.get(name).filter(|v| !v.is_null())
    }

    /// Argument `name` as text.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.arg(name).and_then(Value::as_str)
    }

    /// Argument `name` as true or false.
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.arg(name).and_then(Value::as_bool)
    }

    /// Selects line `n` of its View: on screen, the window's list scrolls to
    /// it as well (`Ws::show_line`); else only the View's `selected` is set
    /// (the list goes there when the tab shows, `Ws::show_view`).
    pub fn show_line(&self, n: usize) {
        if self.on_screen() {
            self.w.show_line(n);
        } else if let Ok(v) = self.tab_view() {
            v.selected.set(Some(n));
        }
    }

    /// Says `text` on the status bar when its View is on screen; either way
    /// gives it back as the run's result (`{"message": text}`), so a caller
    /// on a View in the background gets it. An agent's change inside an
    /// Agent Tab is not said, even while that tab shows (spec `agent-group`:
    /// only what an agent does to the user's tab or to shared things is);
    /// on the user's tab it is said with the agent's name first.
    pub fn note(&self, text: String) -> Value {
        if self.on_screen() && (self.actor.is_none() || self.view.is_user()) {
            acting(self.actor.as_deref(), || self.w.say(text.clone()));
        }
        self.told(&text);
        json!({ "message": text })
    }

    /// [`Ctx::note`] for a change of something every View shares (a Live
    /// Log Space's lines: Clear, Pause, Load more): an agent's is said on
    /// the status bar, with its name, wherever it ran; the user's as `note`.
    pub fn shared_note(&self, text: String) -> Value {
        if self.actor.is_none() {
            return self.note(text);
        }
        acting(self.actor.as_deref(), || self.w.say(text.clone()));
        self.told(&text);
        json!({ "message": text })
    }

    /// An agent's run said `text`: kept for the MCP call waiting on it
    /// (a Command whose work ends later, Next Error finding none).
    fn told(&self, text: &str) {
        if self.actor.is_some() {
            let (view, text) = (self.view, text.to_string());
            self.w.groups.said.update(|s| *s = (s.0 + 1, view, text));
        }
    }
}

thread_local! {
    /// The agent whose MCP call runs now on the UI thread (None: the user).
    static ACTOR: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` as agent `actor` did it (None: as the user): what it says on the
/// status bar (`Ws::say`, `Ws::did`) starts with the agent's name
/// ([`by_agent`]), so the user knows who changed their tab or a shared
/// thing (design decision 9, task 8.1). Work `f` leaves to run later (a
/// task) says it as the user unless it goes through its `Ctx`.
pub fn acting<R>(actor: Option<&str>, f: impl FnOnce() -> R) -> R {
    /// Puts the actor before back, also when `f` panics (the bridge goes on).
    struct Back(Option<String>);
    impl Drop for Back {
        fn drop(&mut self) {
            let before = self.0.take();
            ACTOR.with(|a| *a.borrow_mut() = before);
        }
    }
    let _back = Back(ACTOR.with(|a| a.replace(actor.map(str::to_string))));
    f()
}

/// `text` as the status bar says it: "Claude Code: Cleared gw-01" while an
/// agent's call runs ([`acting`]), else `text`.
pub fn by_agent(text: String) -> String {
    ACTOR.with(|a| match a.borrow().as_deref() {
        Some(name) if !text.starts_with(&format!("{name}: ")) => format!("{name}: {text}"),
        _ => text,
    })
}
