//! Create neutral labeled terminals without rewriting the foreign document.
use super::LayoutRead;
use crate::operations::{Change, Creation, Edit, Member, Promotion};
use crate::project::layout_key;
use crate::structure::{Adoption, Tree};
use hc_proto::terminal::RunParams;
use hc_proto::watch::View;
use std::collections::BTreeMap;

/// Where a new terminal goes in the workspace it is created in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Place {
    /// A new tab.
    Tab,
    /// A split of the pane the creation starts from.
    Split {
        vertical: bool,
        /// The share the split pane keeps.
        ratio: f32,
        zoomed: bool,
    },
}

pub(crate) fn opaque_id() -> Result<String, String> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
pub(crate) fn raw_id(id: &str, kind: &str) -> Option<String> {
    let tail = id.strip_prefix(kind)?.strip_prefix(':')?;
    let (length, raw) = tail.split_once(':')?;
    (raw.len() == length.parse::<usize>().ok()?).then(|| raw.to_owned())
}

/// herdr's spawned-pane contract (src/pty/backend/unix.rs): `HERDR_ENV=1`
/// tells programs a herdr-family client renders the terminal and forwards
/// their OSC 52 to the host clipboard — Codex only emits it then. Terminal
/// programs the TUI starts get the same marker.
pub(crate) fn program_env() -> BTreeMap<String, String> {
    BTreeMap::from([("HERDR_ENV".into(), "1".into())])
}

/// What every terminal created in the layout starts with: kept, without a
/// parent, removed once it ends, and labelled with its place.
fn run_params(machine: Option<&str>, cwd: Option<String>, space: &str, tab: &str) -> RunParams {
    RunParams {
        on: machine.map(str::to_owned),
        cwd,
        no_parent: true,
        no_notify: true,
        keep: true,
        rm: true,
        env: program_env(),
        labels: BTreeMap::from([
            ("herdr.space".into(), space.to_owned()),
            ("herdr.tab".into(), tab.to_owned()),
            ("herdr.seen".into(), "0".into()),
        ]),
        ..Default::default()
    }
}

/// The projection's ids of a space and a tab named by their raw labels.
fn own_ids(raw_space: &str, raw_tab: &str) -> (String, String) {
    let space = format!("space:{}:{raw_space}", raw_space.len());
    let tab = format!("{space}/tab:{}:{raw_tab}", raw_tab.len());
    (space, tab)
}

impl LayoutRead<'_> {
    /// A new terminal in the space and tab of `target` (workspace and tab ids
    /// of the projection), or of the focused ones without a target. The
    /// machine stays the focused terminal's, which the keep path has checked
    /// is the target's: a folder space has the same id on every machine with
    /// that path, so the machine is never read back from a workspace id. A
    /// target is for a new tab only: its edit is built from the target, never
    /// from the focused tab's layout.
    pub(crate) fn creation(
        &self,
        target: Option<(&str, &str)>,
        place: Place,
    ) -> Result<Creation, String> {
        let terminal = self
            .focused
            .and_then(|id| self.view.inventory.get(id))
            .ok_or("No focused terminal")?;
        let machine = crate::project::machine_of(&terminal.address);
        let mut terms = self
            .view
            .inventory
            .terminals()
            .values()
            .filter(|t| crate::project::machine_of(&t.address) == machine)
            .collect::<Vec<_>>();
        let own_document = crate::project::layout_document(self.view).unwrap_or_default();
        // A worker's place depends on which parents exist, so the re-read
        // must list exactly the terminals the projection listed.
        terms.retain(|term| crate::project::projected(term, &own_document.closed));
        let app = self
            .view
            .documents
            .get(&hc_proto::watch::DocKey {
                machine: machine.map(str::to_owned),
                name: "herdr-app".into(),
            })
            .map(|d| d.value.clone())
            .unwrap_or_default();
        let spaces = crate::structure::read(&terms, &app, machine);
        let snapshot = &self.projection.snapshot;
        let wanted = match target {
            Some((workspace, _)) => Some(workspace),
            None => snapshot.focused_workspace_id.as_deref(),
        };
        let space = spaces
            .iter()
            .find(|s| Some(s.id.as_str()) == wanted)
            .ok_or("Workspace changed")?;
        let current_tab = match target {
            Some((_, tab)) => tab,
            None => snapshot.focused_tab_id.as_deref().ok_or("No focused tab")?,
        };
        if target.is_some() && !space.tabs.iter().any(|tab| tab.id == current_tab) {
            return Err("Tab changed".into());
        }
        let raw_space = raw_id(&space.id, "space")
            .map(Ok)
            .unwrap_or_else(opaque_id)?;
        let mut labels_by_tab = BTreeMap::new();
        for tab in &space.tabs {
            let suffix = tab
                .id
                .strip_prefix(&format!("{}/", space.id))
                .unwrap_or_default();
            let raw = raw_id(suffix, "tab").map(Ok).unwrap_or_else(opaque_id)?;
            labels_by_tab.insert(layout_key(machine, &tab.id), raw);
        }
        let members = space
            .tabs
            .iter()
            .flat_map(|tab| {
                tab.root
                    .terminals()
                    .into_iter()
                    .map(|id| (id, layout_key(machine, &tab.id)))
            })
            .filter_map(|(id, tab)| {
                let term = self.view.inventory.get(&id)?;
                Some(Member {
                    terminal: id,
                    tab,
                    labels: term.labels.clone(),
                })
            })
            .collect::<Vec<_>>();
        let promote = members.iter().any(|m| {
            m.labels.get("herdr.space") != Some(&raw_space)
                || m.labels.get("herdr.tab") != labels_by_tab.get(&m.tab)
        });
        let raw_tab = if place == Place::Tab {
            opaque_id()?
        } else {
            labels_by_tab
                .get(&layout_key(machine, current_tab))
                .cloned()
                .ok_or("Tab changed")?
        };
        let (own_space, own_tab) = own_ids(&raw_space, &raw_tab);
        let change = match place {
            Place::Tab => Change::NewTab {
                terminal: String::new(),
                name: String::new(),
            },
            Place::Split {
                vertical,
                ratio,
                zoomed,
            } => Change::Split {
                target: terminal.address.clone(),
                terminal: String::new(),
                vertical,
                ratio,
                zoomed,
            },
        };
        let mut edit = match target {
            Some(_) => self.new_tab_edit(change),
            None => self.layout_edit(change).ok_or("No active layout")?,
        };
        if !promote || place == Place::Tab {
            edit.space = layout_key(machine, &own_space);
            edit.tab = layout_key(machine, &own_tab);
        }
        // A split and a new tab both open where the focused terminal works
        // now, as the reference's `focused_pane_cwd_in_workspace` — not the
        // folder the space was created in.
        let cwd = terminal
            .foreground
            .as_ref()
            .map(|f| &f.cwd)
            .filter(|s| !s.is_empty())
            .unwrap_or(&terminal.cwd)
            .clone();
        Ok(Creation {
            params: run_params(machine, Some(cwd), &raw_space, &raw_tab),
            edit,
            order: space.tabs.iter().map(|t| t.id.clone()).collect(),
            space_adoption: None,
            report_created: false,
            focus: true,
            register_herdr_app: false,
            only_if_empty: None,
            started: None,
            promotion: promote.then(|| {
                let key = layout_key(machine, &space.id);
                let proposal = Adoption {
                    machine: machine.map(str::to_owned),
                    space: raw_space,
                    tabs: labels_by_tab,
                    name: if !space.custom_name && crate::structure::is_opaque_id(&space.name) {
                        String::new()
                    } else {
                        space.name.clone()
                    },
                    custom_label: space.custom_name,
                    ..Default::default()
                };
                let stale_tabs = Promotion::stale_tabs(
                    &own_document,
                    &self.view.inventory,
                    machine,
                    &key,
                    &proposal,
                    &members,
                );
                Promotion {
                    key,
                    proposal,
                    members,
                    stale_tabs,
                }
            }),
        })
    }
}

/// A brand-new workspace: one terminal, one tab, fresh stable identities and
/// an adoption recording the label choice. An empty `name` follows the folder
/// the terminal started in.
pub(crate) fn fresh_workspace(
    view: &View,
    machine: Option<&str>,
    cwd: Option<String>,
    name: String,
) -> Result<Creation, String> {
    let raw_space = opaque_id()?;
    let raw_tab = opaque_id()?;
    let (own_space, own_tab) = own_ids(&raw_space, &raw_tab);
    let tab_key = layout_key(machine, &own_tab);
    Ok(Creation {
        params: run_params(machine, cwd, &raw_space, &raw_tab),
        edit: Edit {
            tab: tab_key.clone(),
            space: layout_key(machine, &own_space),
            fallback: Tree::pane("pending-created-terminal"),
            incarnations: super::incarnations(view),
            occupied: super::occupied_tabs(view),
            change: Change::NewTab {
                terminal: String::new(),
                name: String::new(),
            },
        },
        promotion: None,
        report_created: false,
        focus: true,
        register_herdr_app: false,
        only_if_empty: None,
        started: None,
        space_adoption: Some(Adoption {
            machine: machine.map(str::to_owned),
            space: raw_space,
            tabs: BTreeMap::from([(tab_key, raw_tab)]),
            name,
            custom_label: false,
            ..Default::default()
        }),
        order: Vec::new(),
    })
}

/// The reference's fallback workspace label for a non-checkout cwd: the
/// path's basename, `~` for the home directory, `workspace` otherwise.
pub(crate) fn suggested_name(cwd: &str) -> String {
    let home = std::env::var_os("HOME").map(|h| h.to_string_lossy().into_owned());
    if home.as_deref().is_some_and(|h| !h.is_empty() && h == cwd) {
        return "~".into();
    }
    cwd.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|b| !b.is_empty())
        .unwrap_or("workspace")
        .to_owned()
}
