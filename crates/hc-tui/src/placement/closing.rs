//! What closing panes needs checked and where the focus goes afterwards.
// Derived from herdr src/client/shell/overlay_input.rs and workspace.rs (Apache-2.0).
use super::LayoutRead;
use crate::operations::Action;

impl LayoutRead<'_> {
    /// Build `Action::Close`: identity + incarnation fences, a
    /// foreign-membership check per pane, and a deterministic fallback focus.
    /// `tab` scopes to one tab of the workspace; `None` is the whole space.
    /// `previous` is the pane focused before the current one.
    pub(crate) fn close_action(
        &self,
        previous: Option<&str>,
        workspace_id: &str,
        tab: Option<&str>,
        ids: Vec<String>,
    ) -> Option<Action> {
        if ids.is_empty() {
            return None;
        }
        let snapshot = &self.projection.snapshot;
        let machine = ids
            .first()
            .and_then(|id| id.split_once('/').map(|(m, _)| m.to_owned()));
        let terminals = ids
            .iter()
            .filter_map(|id| {
                self.view
                    .inventory
                    .get(id)
                    .map(|t| (id.clone(), t.created_ms))
            })
            .collect();
        let active_machine = match &self.projection.active_endpoint_id {
            crate::chrome::snapshot::ClientEndpointId::Local => None,
            crate::chrome::snapshot::ClientEndpointId::Remote(name) => Some(name.clone()),
        };
        let fallback = if machine == active_machine {
            self.projection
                .layouts
                .iter()
                .map(|(id, t)| {
                    (
                        crate::project::layout_key(machine.as_deref(), id),
                        t.clone(),
                    )
                })
                .collect()
        } else {
            // Other endpoints do not publish roots here; hide() still prunes.
            Default::default()
        };
        let memberships = snapshot
            .panes
            .iter()
            .filter(|p| ids.contains(&p.pane_id))
            .map(|p| {
                (
                    p.pane_id.clone(),
                    (p.workspace_id.clone(), p.tab_id.clone()),
                )
            })
            .collect();
        let survivors = snapshot
            .panes
            .iter()
            .filter(|p| p.workspace_id == workspace_id)
            .filter(|p| tab.is_none_or(|t| p.tab_id == t))
            .filter(|p| !ids.contains(&p.pane_id))
            .map(|p| p.pane_id.clone())
            .collect::<Vec<_>>();
        let next = if !survivors.is_empty() {
            previous
                .map(str::to_owned)
                .filter(|id| survivors.contains(id))
                .or_else(|| survivors.first().cloned())
        } else if let Some(tab) = tab {
            let tabs = snapshot
                .tabs
                .iter()
                .filter(|t| t.workspace_id == workspace_id)
                .collect::<Vec<_>>();
            let at = tabs.iter().position(|t| t.tab_id == tab).unwrap_or(0);
            let remaining = tabs.iter().filter(|t| t.tab_id != tab).collect::<Vec<_>>();
            remaining
                .get(at.saturating_sub(1).min(remaining.len().saturating_sub(1)))
                .and_then(|t| {
                    self.projection
                        .layouts
                        .get(&t.tab_id)
                        .and_then(|layout| layout.focused.clone())
                        .or_else(|| {
                            snapshot
                                .panes
                                .iter()
                                .find(|p| p.tab_id == t.tab_id)
                                .map(|p| p.pane_id.clone())
                        })
                })
                .or_else(|| {
                    snapshot
                        .panes
                        .iter()
                        .find(|p| !ids.contains(&p.pane_id))
                        .map(|p| p.pane_id.clone())
                })
        } else {
            snapshot
                .panes
                .iter()
                .find(|p| !ids.contains(&p.pane_id))
                .map(|p| p.pane_id.clone())
        };
        Some(Action::Close {
            terminals,
            memberships,
            fallback,
            next,
        })
    }
}
