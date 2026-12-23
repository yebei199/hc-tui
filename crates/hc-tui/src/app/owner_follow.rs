//! Floats, popups and the peek stay with the tab they opened over while that
//! tab changes its identity. The first tab or split made in a folder space
//! labels every terminal of the space, so its tabs get new ids although
//! nothing on screen moved; a lookup under the old id finds the tab gone.
use super::App;
use super::float::FloatKey;
use crate::chrome::snapshot::{
    ClientEndpointId, ClientEndpointStatus, ClientShellEndpoint, ClientShellSnapshot,
};
use crate::project::{Projection, layout_key};

/// What `machine`'s endpoint shows; `None` while that is unknown.
fn shown<'a>(
    endpoints: &'a [ClientShellEndpoint],
    machine: Option<&str>,
) -> Option<&'a ClientShellSnapshot> {
    let id = machine.map_or(ClientEndpointId::Local, |m| {
        ClientEndpointId::Remote(m.to_owned())
    });
    endpoints
        .iter()
        .find(|e| e.endpoint_id == id && e.status == ClientEndpointStatus::Online)?
        .snapshot
        .as_deref()
}

impl App {
    /// Runs right after a new projection replaced `old`, before anything
    /// compares owners with the focused tab.
    pub(super) fn follow_moved_tabs(&mut self, old: &Projection) {
        let (before, now) = (&old.snapshot, &self.projection.snapshot);
        // The focused pane is the same, so nobody switched tabs.
        if before.focused_pane_id.is_some() && before.focused_pane_id == now.focused_pane_id {
            let popup = self.popup.as_mut().map(|popup| &mut popup.owner_tab);
            let peek = self.peek.as_mut().map(|peek| &mut peek.owner_tab);
            for owner in popup.into_iter().chain(peek) {
                if owner.is_some() && *owner == before.focused_tab_id {
                    owner.clone_from(&now.focused_tab_id);
                }
            }
        }
        let owners = self
            .floats
            .keys()
            .chain(self.popup.as_ref().and_then(|popup| popup.key.as_ref()))
            .map(|key| key.owner.clone())
            .chain(self.popup_pending.as_ref().map(|p| p.owner.clone()))
            .collect::<std::collections::BTreeSet<_>>();
        for owner in owners {
            if let Some(new) = self.moved_tab(&owner, Some(old)) {
                self.rename_owner(&owner, &new);
            }
        }
    }

    /// The key `owner`'s tab has now, when it is no longer shown under its
    /// old one: the tab that shows its terminals, or the one the layout
    /// document says it became, which a client started later knows too.
    pub(super) fn moved_tab(&mut self, owner: &str, old: Option<&Projection>) -> Option<String> {
        let (machine, tab) = Self::owner_parts(owner)?;
        let document = self.project_cache.own_document(&self.view);
        let now = shown(&self.projection.endpoints, machine)?;
        if now.tabs.iter().any(|t| t.tab_id == tab) {
            return None;
        }
        old.and_then(|old| shown(&old.endpoints, machine))
            .and_then(|before| {
                let held = before.panes.iter().filter(|pane| pane.tab_id == tab);
                held.filter_map(|pane| now.panes.iter().find(|p| p.pane_id == pane.pane_id))
                    .map(|pane| layout_key(machine, &pane.tab_id))
                    .next()
            })
            .or_else(|| {
                document.adopted_tab(owner).filter(|key| {
                    now.tabs
                        .iter()
                        .any(|t| layout_key(machine, &t.tab_id) == *key)
                })
            })
    }

    fn rename_owner(&mut self, owner: &str, new: &str) {
        let keys = self.floats.keys().filter(|key| key.owner == owner);
        for key in keys.cloned().collect::<Vec<_>>() {
            let moved = FloatKey {
                owner: new.to_owned(),
                command: key.command.clone(),
            };
            // One tab has one float per binding; the other one loses its tab.
            if !self.floats.contains_key(&moved)
                && let Some(entry) = self.floats.remove(&key)
            {
                self.floats.insert(moved, entry);
            }
        }
        let shown = self.popup.as_mut().and_then(|popup| popup.key.as_mut());
        let pending = self.popup_pending.as_mut().map(|p| &mut p.owner);
        for key in shown.map(|key| &mut key.owner).into_iter().chain(pending) {
            if key == owner {
                *key = new.to_owned();
            }
        }
    }

    /// Whether this client already shows or parks the float `terminal`.
    pub(super) fn holds_float(&self, terminal: &str) -> bool {
        self.floats.values().any(|entry| entry.terminal == terminal)
            || self
                .popup
                .as_ref()
                .is_some_and(|popup| popup.persistent && popup.terminal == terminal)
    }
}
