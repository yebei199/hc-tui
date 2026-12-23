//! Taking over the shared focus, which a client does once: when it starts.
//!
//! The terminals are published before the layout document that names the
//! focus. A local core sends both within a few milliseconds, so the first
//! frame waits for the document instead of opening the first pane in between.
//! A slow core shows the first pane after all, and the focus moves when the
//! document arrives, unless the user did something by then.
use super::input::{MouseEventKind, UiEvent};
use super::{App, Instant, shared};
use hc_proto::watch::Link;
use std::time::Duration;

/// How long the first frame may wait for the layout document.
const WAIT: Duration = Duration::from_millis(50);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartupFocus {
    /// Nothing is known yet.
    #[default]
    Open,
    /// Terminals are there and no pane is shown before this instant.
    Waiting(Instant),
    /// The first pane is shown for lack of better; the shared focus may still
    /// replace it.
    Provisional,
    /// The shared focus was taken over, or the user was faster.
    Settled,
}

impl App {
    /// Whether the layout document is still on its way for the first time.
    /// Until it was read, the view says nothing about names or adoptions.
    pub(super) fn layout_unread(&self) -> bool {
        let document = self.view.documents.get(&shared::key());
        document.is_some_and(|doc| !doc.read && doc.error.is_none() && doc.value.is_null())
    }

    /// Whether to show no pane for now.
    pub(super) fn awaits_shared_focus(&self) -> bool {
        self.shared_focus_deadline().is_some()
    }

    pub(super) fn shared_focus_deadline(&self) -> Option<Instant> {
        match self.startup_focus {
            StartupFocus::Waiting(until) if self.focused.is_none() => Some(until),
            _ => None,
        }
    }

    /// The wait is over: show the first pane.
    pub(super) fn expire_shared_focus(&mut self, now: Instant) {
        if self.shared_focus_deadline().is_some_and(|due| now >= due) {
            self.startup_focus = StartupFocus::Provisional;
            self.reconcile_published_view();
        }
    }

    /// The user types, pastes or clicks: whatever is shown is theirs now.
    pub(super) fn settle_startup_focus(&mut self, event: &UiEvent) {
        let acts = match event {
            UiEvent::Key(_) | UiEvent::Text(_) | UiEvent::Paste(_) => true,
            UiEvent::Mouse(mouse) => matches!(mouse.kind, MouseEventKind::Down(_)),
            _ => false,
        };
        if acts {
            let waited = self.awaits_shared_focus();
            self.startup_focus = StartupFocus::Settled;
            if waited {
                self.reconcile_published_view();
            }
        }
    }

    /// Whether the shared focus replaces a pane that is shown already. Asked
    /// before every use of the layout document, true at most once.
    pub(super) fn takes_shared_focus(&mut self) -> bool {
        use StartupFocus::{Open, Provisional, Settled, Waiting};
        if self.startup_focus == Settled || self.sizing.chose_focus() {
            self.startup_focus = Settled;
            return false;
        }
        let provisional = self.startup_focus == Provisional;
        if self.layout_unread() {
            let coming = matches!(self.view.rpc, Link::Online | Link::Connecting { .. });
            self.startup_focus = match self.startup_focus {
                Open if coming => Waiting(Instant::now() + WAIT),
                Waiting(until) if coming => Waiting(until),
                _ => Provisional,
            };
            return false;
        }
        match self.view.documents.get(&shared::key()) {
            Some(doc) if doc.error.is_some() => self.startup_focus = Provisional,
            None if self.focused.is_none() => {}
            _ => self.startup_focus = Settled,
        }
        provisional && self.startup_focus == Settled
    }
}
