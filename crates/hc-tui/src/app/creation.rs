//! Create neutral labeled terminals without rewriting the foreign document.
use super::*;
use crate::operations::{Action, Creation};
pub(crate) use crate::placement::suggested_name;
use crate::placement::{LayoutRead, Place, fresh_workspace};
pub(super) use crate::placement::{program_env, raw_id};
use std::collections::BTreeMap;

/// The environment variables a custom command gets about the terminal that
/// was focused when its key was pressed (hc-tui's own; herdr defines no
/// source-pane variables). Ids are valid on the machine the command runs
/// on: a remote terminal's `<machine>/` prefix is stripped.
///
/// - `HC_FOCUSED_TERMINAL`: the terminal id, e.g. `t7`.
/// - `HC_FOCUSED_MACHINE`: the machine name, empty for this computer.
/// - `HC_FOCUSED_SPACE` / `HC_FOCUSED_TAB`: its `herdr.space` / `herdr.tab`
///   label values, when it has them.
///
/// Empty when nothing is focused. `HC_TERMINAL_ID` and
/// `HC_TERMINAL_SOCKET` belong to the command's own terminal and are never
/// touched.
pub(super) fn focused_env(
    address: Option<&str>,
    labels: Option<&BTreeMap<String, String>>,
) -> BTreeMap<String, String> {
    let Some(address) = address else {
        return BTreeMap::new();
    };
    let (machine, terminal) = address.split_once('/').unwrap_or(("", address));
    let mut env = BTreeMap::from([
        ("HC_FOCUSED_TERMINAL".to_owned(), terminal.to_owned()),
        ("HC_FOCUSED_MACHINE".to_owned(), machine.to_owned()),
    ]);
    for (name, label) in [
        ("HC_FOCUSED_SPACE", "herdr.space"),
        ("HC_FOCUSED_TAB", "herdr.tab"),
    ] {
        if let Some(value) = labels.and_then(|labels| labels.get(label)) {
            env.insert(name.to_owned(), value.clone());
        }
    }
    env
}

/// `value` as one single-quoted POSIX shell word.
pub(super) fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// `export NAME='value' ...; ` for a `machine.exec` line, which has no
/// environment parameter. Empty when there is nothing to export.
pub(super) fn export_prefix(env: &BTreeMap<String, String>) -> String {
    if env.is_empty() {
        return String::new();
    }
    let assignments = env
        .iter()
        .map(|(name, value)| format!("{name}={}", shell_quote(value)))
        .collect::<Vec<_>>()
        .join(" ");
    format!("export {assignments}; ")
}

impl App {
    /// The variables for a command started now: the focused terminal's.
    pub(super) fn focused_command_env(&self) -> BTreeMap<String, String> {
        let terminal = self
            .focused
            .as_deref()
            .and_then(|id| self.view.inventory.get(id));
        focused_env(
            self.focused.as_deref(),
            terminal.map(|terminal| &terminal.labels),
        )
    }

    pub(super) fn creation(
        &self,
        vertical: Option<bool>,
        zoomed: bool,
    ) -> Result<Creation, String> {
        self.creation_in(None, vertical, zoomed)
    }

    /// The layout as this client shows it now.
    pub(super) fn layout_read(&self) -> LayoutRead<'_> {
        LayoutRead {
            view: &self.view,
            projection: &self.projection,
            focused: self.focused.as_deref(),
        }
    }

    /// `creation`, in the space and tab of `target` instead of the focused
    /// ones (see [`LayoutRead::creation`]).
    pub(super) fn creation_in(
        &self,
        target: Option<(&str, &str)>,
        vertical: Option<bool>,
        zoomed: bool,
    ) -> Result<Creation, String> {
        let place = vertical.map_or(Place::Tab, |vertical| Place::Split {
            vertical,
            ratio: 0.5,
            zoomed,
        });
        let mut creation = self.layout_read().creation(target, place)?;
        creation.params.display = self.host_facts.display();
        creation.register_herdr_app = self.shell.register_herdr_app_terminals && vertical.is_none();
        Ok(creation)
    }
    /// A brand-new workspace: one terminal, one tab, fresh stable space and
    /// tab identities, and an adoption entry recording its label — the
    /// reference's `Method::WorkspaceCreate` plus its workspace-label write.
    pub(super) fn workspace_creation(&self) -> Result<(Creation, String), String> {
        let machine = self.workspace_action_machine();
        self.workspace_creation_on_machine(machine.as_deref())
    }

    /// The `new workspace` action's machine. A sidebar highlight — the
    /// Navigate/mobile picker's selected row, drawn as the sidebar's
    /// selected workspace — names the machine to create on. Otherwise the
    /// active machine: the focused pane's, or the active endpoint when
    /// nothing is focused.
    fn workspace_action_machine(&self) -> Option<String> {
        if let Some(target) = &self.navigate_target {
            return match &target.endpoint_id {
                crate::chrome::snapshot::ClientEndpointId::Local => None,
                crate::chrome::snapshot::ClientEndpointId::Remote(name) => Some(name.clone()),
            };
        }
        self.focused
            .as_ref()
            .and_then(|id| self.view.inventory.get(id))
            .and_then(|terminal| terminal.address.split_once('/').map(|(m, _)| m.to_owned()))
            .or_else(|| match &self.projection.active_endpoint_id {
                crate::chrome::snapshot::ClientEndpointId::Local => None,
                crate::chrome::snapshot::ClientEndpointId::Remote(name) => Some(name.clone()),
            })
    }

    /// A workspace on `machine` (`None` = this computer), created the way
    /// `workspace_creation` creates one on the active machine. When the
    /// focused terminal already lives on that machine, its live folder
    /// names and places the new workspace; otherwise — a machine the
    /// client has no cwd fact for, including an empty one — the terminal
    /// starts in that machine's home (`on` routes the run) and the label
    /// follows the spawned folder.
    pub(super) fn workspace_creation_on_machine(
        &self,
        machine: Option<&str>,
    ) -> Result<(Creation, String), String> {
        let terminal = self
            .focused
            .as_ref()
            .and_then(|id| self.view.inventory.get(id));
        let focused_machine = terminal.and_then(|t| t.address.split_once('/').map(|(m, _)| m));
        let (cwd, suggested, adoption_name) = match terminal.filter(|_| focused_machine == machine)
        {
            Some(terminal) => {
                let snapshot = &self.projection.snapshot;
                let workspace = snapshot
                    .focused_workspace_id
                    .as_ref()
                    .and_then(|id| snapshot.workspaces.iter().find(|w| &w.workspace_id == id));
                // The reference creates the new workspace where the focused
                // terminal works now (`resolved_new_workspace_cwd_from_tab`);
                // without a live folder, the focused workspace's
                // `new_workspace_cwd` (checkout root, else its folder).
                let live = terminal
                    .foreground
                    .as_ref()
                    .map(|f| f.cwd.clone())
                    .filter(|cwd| !cwd.is_empty());
                let cwd = match (live, workspace) {
                    (Some(live), _) => live,
                    (None, Some(workspace)) if !workspace.new_workspace_cwd.is_empty() => {
                        workspace.new_workspace_cwd.clone()
                    }
                    _ => terminal.cwd.clone(),
                };
                let suggested = suggested_name(&cwd);
                (Some(cwd), suggested.clone(), suggested)
            }
            None => (None, "workspace".to_owned(), String::new()),
        };
        let creation = self.fresh_workspace_creation(machine, cwd, adoption_name)?;
        Ok((creation, suggested))
    }

    /// A brand-new workspace on an explicit checkout path — the worktree
    /// actions (issue #129). The adoption name stays empty so the label
    /// follows the checkout folder and the space nests under its repo by
    /// checkout facts (herdr-app leaves the space unnamed).
    pub(super) fn worktree_workspace_creation(
        &self,
        machine: Option<&str>,
        cwd: &str,
    ) -> Result<Creation, String> {
        self.fresh_workspace_creation(machine, Some(cwd.to_owned()), String::new())
    }

    /// The shared fresh-workspace builder (see [`fresh_workspace`]).
    fn fresh_workspace_creation(
        &self,
        machine: Option<&str>,
        cwd: Option<String>,
        adoption_name: String,
    ) -> Result<Creation, String> {
        let mut creation = fresh_workspace(&self.view, machine, cwd, adoption_name)?;
        creation.params.display = self.host_facts.display();
        creation.register_herdr_app = self.shell.register_herdr_app_terminals;
        Ok(creation)
    }
    pub(super) fn split_pane(&mut self, vertical: bool) {
        match self.creation(Some(vertical), false) {
            Ok(creation) => self.submit_action(Action::Create(Box::new(creation))),
            Err(error) => self.show_notice("Split unavailable", &error),
        }
    }
}
