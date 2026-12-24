//! `HC_TUI_RELAUNCH`: when a package manager repoints the installed command,
//! the client replaces itself with it at a quiet moment. Terminals live in the
//! core, so they carry on.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hc_proto::endpoint::Env;

use super::App;
use super::install_flow::Install;

const VARIABLE: &str = "HC_TUI_RELAUNCH";
const CHECK_EVERY: Duration = Duration::from_secs(15);
/// No input for this long counts as quiet.
const QUIET: Duration = Duration::from_secs(3);
/// How often to look for a quiet moment while a new version waits.
const RETRY: Duration = Duration::from_secs(1);

/// Where a command leads; `None` while it cannot be told, as in mid-switch.
type Resolve = Box<dyn Fn(&Path) -> Option<PathBuf>>;

#[derive(Default)]
pub(super) struct Relaunch {
    watch: Option<Watch>,
    last_input: Option<Instant>,
}

struct Watch {
    command: PathBuf,
    started_as: PathBuf,
    resolve: Resolve,
    due: Instant,
    pending: bool,
}

impl Watch {
    fn start(command: PathBuf, resolve: Resolve, now: Instant) -> Option<Self> {
        let started_as = resolve(&command)?;
        Some(Self {
            command,
            started_as,
            resolve,
            due: now + CHECK_EVERY,
            pending: false,
        })
    }

    /// Whether this is a check that finds another version installed.
    fn replaced(&mut self, now: Instant) -> bool {
        if now < self.due {
            return false;
        }
        let found = (self.resolve)(&self.command);
        if let Some(target) = &found {
            self.pending = *target != self.started_as;
        }
        self.due = now + if self.pending { RETRY } else { CHECK_EVERY };
        // A command that just resolved is one `exec` can find.
        found.is_some() && self.pending
    }
}

impl App {
    /// A client that did not restart itself was opened by a person, whose
    /// window takes the size of what it first shows.
    pub(crate) fn note_launch(&mut self, env: &Env, pid: u32) {
        if !crate::restart::is_restart(env, pid) {
            self.sizing.open_window();
        }
    }

    /// Watches the command `HC_TUI_RELAUNCH` names; unset or empty is off.
    pub(crate) fn set_relaunch(&mut self, env: &Env) {
        // A relative name would be searched on `PATH` by `exec`, not here.
        let command = env
            .get(OsStr::new(VARIABLE))
            .map(PathBuf::from)
            .filter(|command| command.is_absolute());
        if let Some(command) = command {
            let resolve: Resolve = Box::new(|path| std::fs::canonicalize(path).ok());
            self.watch_installed(command, resolve, Instant::now());
        }
    }

    pub(super) fn watch_installed(&mut self, command: PathBuf, resolve: Resolve, now: Instant) {
        self.relaunch.watch = Watch::start(command, resolve, now);
    }

    pub(super) fn relaunch_deadline(&self) -> Option<Instant> {
        self.relaunch.watch.as_ref().map(|watch| watch.due)
    }

    pub(super) fn note_user_input(&mut self, event: &super::UiEvent, now: Instant) {
        use super::UiEvent as E;
        if matches!(event, E::Key(_) | E::Text(_) | E::Paste(_) | E::Mouse(_)) {
            self.relaunch.last_input = Some(now);
        }
    }

    /// Asks the run loop to end in a restart once a new version is installed
    /// and nothing would be lost. Never a reason to redraw.
    pub(super) fn tick_relaunch(&mut self, now: Instant) {
        let Some(watch) = self.relaunch.watch.as_mut() else {
            return;
        };
        if !watch.replaced(now) {
            return;
        }
        let command = watch.command.clone();
        if self.quiet_for_relaunch(now) {
            self.restart = Some(command);
            self.quitting = true;
        }
    }

    fn quiet_for_relaunch(&self, now: Instant) -> bool {
        let idle = self
            .relaunch
            .last_input
            .is_none_or(|at| now.saturating_duration_since(at) >= QUIET);
        let unsent = self.prefix.armed() || self.pane.input_backlog().0 > 0;
        let waiting = self.popup_pending.is_some()
            || self.image_read.is_some()
            || self.pending_actions > 0
            || self.worktree_remove_wait.is_some()
            || self.install.as_ref().is_some_and(Install::running);
        let pressed = self.workspace_press.is_some() || self.tab_press.is_some();
        idle && !unsent
            && !waiting
            && !pressed
            && self.nothing_in_progress()
            && self.at_live_bottom()
    }

    /// Whether the focused pane shows its newest line: a new client would.
    fn at_live_bottom(&self) -> bool {
        self.focused
            .as_deref()
            .and_then(|id| self.displayed_pane(id))
            .and_then(|pane| pane.vt_ref())
            .and_then(hc_vt::Vt::scrollbar)
            .is_none_or(|bar| bar.offset + bar.len >= bar.total)
    }
}
