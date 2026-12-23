//! What a layout action is built from, whoever asks for it: the running
//! client (`App`) or a headless `hc-tui layout` command. Everything here
//! reads one published view and its projection and returns an
//! [`Action`](crate::operations::Action) or a part of one; nothing connects.
mod closing;
mod creation;

pub(crate) use creation::{Place, fresh_workspace, opaque_id, program_env, raw_id, suggested_name};

use crate::chrome::snapshot::ClientShellWorkspace;
use crate::operations::{Change, Edit};
use crate::project::{Projection, layout_key};
use crate::structure::{Adoption, Tree};
use hc_proto::watch::View;
use std::collections::{BTreeMap, BTreeSet};

/// One consistent reading of the layout.
#[derive(Clone, Copy)]
pub(crate) struct LayoutRead<'a> {
    pub view: &'a View,
    /// `view` projected with `focused` selected.
    pub projection: &'a Projection,
    /// The terminal an action starts from: the focused one in the client,
    /// the one named on the command line otherwise.
    pub focused: Option<&'a str>,
}

impl LayoutRead<'_> {
    /// Every terminal's incarnation (`created_ms`), for an edit to tell a
    /// replacement from the terminal a closed marker names.
    pub(crate) fn incarnations(&self) -> BTreeMap<String, u64> {
        incarnations(self.view)
    }

    /// An edit of the tab that holds `focused`.
    pub(crate) fn layout_edit(&self, change: Change) -> Option<Edit> {
        let snapshot = &self.projection.snapshot;
        let tab = snapshot.focused_tab_id.as_ref()?;
        let space = snapshot.focused_workspace_id.as_ref()?;
        let machine = self.focused.and_then(crate::project::machine_of);
        Some(Edit {
            tab: layout_key(machine, tab),
            space: layout_key(machine, space),
            fallback: self.projection.layouts.get(tab)?.root.clone()?,
            incarnations: self.incarnations(),
            occupied: occupied_tabs(self.view),
            change,
        })
    }

    /// An edit that opens a new tab, built from nothing but the terminals'
    /// incarnations: the placeholder fallback is replaced by the new tab's
    /// layout when the edit applies, and the caller sets the tab and space.
    fn new_tab_edit(&self, change: Change) -> Edit {
        Edit {
            tab: String::new(),
            space: String::new(),
            fallback: Tree::pane("pending-created-terminal"),
            incarnations: self.incarnations(),
            occupied: occupied_tabs(self.view),
            change,
        }
    }
}

fn incarnations(view: &View) -> BTreeMap<String, u64> {
    let terminals = view.inventory.terminals().iter();
    terminals
        .map(|(id, t)| (id.clone(), t.created_ms))
        .collect()
}

/// The layout key of every tab a terminal is labelled into.
pub(crate) fn occupied_tabs(view: &View) -> BTreeSet<String> {
    let terminals = view.inventory.terminals().values();
    terminals
        .map(|terminal| {
            let (space, _) = crate::project::space_of(terminal);
            let tab = crate::project::tab_key_of(terminal);
            let machine = crate::project::machine_of(&terminal.address);
            layout_key(machine, &format!("{space}/{tab}"))
        })
        .collect()
}

/// Where a rename of `workspace` is stored, and the adoption holding the
/// name it has now.
pub(crate) fn workspace_rename(
    machine: Option<String>,
    workspace: &ClientShellWorkspace,
) -> (String, Adoption) {
    let id = &workspace.workspace_id;
    let key = layout_key(machine.as_deref(), id);
    let proposal = Adoption {
        machine,
        space: raw_id(id, "space").unwrap_or_else(|| id.clone()),
        name: workspace.label.clone(),
        custom_label: workspace.custom_label,
        ..Default::default()
    };
    (key, proposal)
}
