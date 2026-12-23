//! Take dead panes out of the stored layout, in a write that is made anyway.
//!
//! A program that ends by itself leaves its pane in the stored trees: no
//! client closed it, and clients only leave it out of what they draw. Left
//! there, a tab nests one level deeper with every split until it is full, and
//! the document grows with every tab a script opened.
//!
//! Only the core knows that a terminal is gone for good. It counts terminal
//! numbers up and never gives one out twice, so `not_found` stays true. A
//! finished or kept terminal can come back and a machine that does not answer
//! says nothing: both keep their place.
use super::{Document, Edit, edit, rebase};
use crate::project::machine_of;
use crate::structure::is_opaque_id;
use hc_proto::client::{CallError, Client};
use hc_proto::terminal::TerminalParams;
use std::collections::BTreeSet;
use std::time::Duration;
use tokio::sync::Mutex;

/// What the lookups of one attempt may take. Panes not asked about in time
/// stay for a later write.
const LOOKUPS: Duration = Duration::from_millis(500);

/// What the core answered during one action, over all of its attempts.
pub(super) struct Prune<'a> {
    client: &'a Client,
    answers: Mutex<Answers>,
}

#[derive(Default)]
struct Answers {
    asked: BTreeSet<String>,
    gone: BTreeSet<String>,
    /// A lookup ran out of time: the next ones would too.
    stopped: bool,
}

/// The core removed the terminal and will not bring it back.
pub(super) fn removed(error: &CallError) -> bool {
    error.is_not_found() || error.is_kind("removed")
}

impl<'a> Prune<'a> {
    pub(super) fn new(client: &'a Client) -> Self {
        Self {
            client,
            answers: Mutex::default(),
        }
    }

    /// Prunes `document` before `edit` changes it. The tab `edit` is about
    /// comes first and always stays, as do its name and place in the order.
    pub(super) async fn apply(&self, document: &mut Document, edit: &Edit) {
        if self.client.explain_unavailable("terminal.get").is_some() {
            return;
        }
        let (tab, space) = rebase::canonical(document, &edit.tab, &edit.space);
        let mut answers = self.answers.lock().await;
        let until = tokio::time::Instant::now() + LOOKUPS;
        for terminal in unknown(document, edit, &tab) {
            if answers.stopped || !answers.asked.insert(terminal.clone()) {
                continue;
            }
            let lookup = self.client.terminal_get(TerminalParams {
                terminal: terminal.clone(),
                caller: None,
            });
            match tokio::time::timeout_at(until, lookup).await {
                Ok(Err(error)) if removed(&error) => {
                    answers.gone.insert(terminal);
                }
                Ok(_) => {}
                Err(_) => answers.stopped = true,
            }
        }
        if !answers.gone.is_empty() {
            edit::take_out(document, &answers.gone);
        }
        drop_empty_tabs(document, edit, (&tab, &space));
    }
}

/// Whether the client that made `edit` sees `machine`'s terminals. One that is
/// not connected would only cost time, and its panes may all be alive.
fn sees(edit: &Edit, machine: Option<&str>) -> bool {
    machine.is_none()
        || edit
            .incarnations
            .keys()
            .any(|terminal| machine_of(terminal) == machine)
}

/// Stored panes the client does not know, those of `tab` first.
fn unknown(document: &Document, edit: &Edit, tab: &str) -> Vec<String> {
    let first = document.tabs.get(tab);
    let rest = document.tabs.iter().filter(|(key, _)| *key != tab);
    first
        .into_iter()
        .chain(rest.map(|(_, layout)| layout))
        .filter_map(|layout| layout.root.as_ref())
        .flat_map(crate::structure::Tree::terminals)
        .filter(|id| !edit.incarnations.contains_key(id) && sees(edit, machine_of(id)))
        .collect()
}

/// Drops tabs without a pane, and workspaces without a tab, whose identity is
/// one hc-tui made up: no other terminal can ever carry it. A tab or workspace
/// labelled by hand keeps its name and order for the next one of that label.
fn drop_empty_tabs(document: &mut Document, edit: &Edit, (tab, space): (&str, &str)) {
    let dead = document
        .tabs
        .iter()
        .filter(|(key, layout)| {
            layout.root.is_none()
                && key.as_str() != tab
                && !edit.occupied.contains(*key)
                && sees(edit, machine_of_key(key))
        })
        .filter_map(|(key, _)| Some((key.clone(), generated_tab(key)?.to_owned())))
        .collect::<Vec<_>>();
    for (key, home) in dead {
        document.tabs.remove(&key);
        if document.active.get(&home) == Some(&key) {
            document.active.remove(&home);
        }
        if let Some(order) = document.order.get_mut(&home) {
            order.retain(|id| edit::local_key(&key) != Some(id));
        }
        let tabs = format!("{home}/tab:");
        let used = home == space
            || document.tabs.keys().any(|key| key.starts_with(&tabs))
            || edit.occupied.iter().any(|key| key.starts_with(&tabs));
        if !used && generated(&home, "space") {
            document.order.remove(&home);
            document.active.remove(&home);
            document.adoptions.remove(&home);
        }
    }
}

/// The key of the workspace of a tab whose identity hc-tui generated.
fn generated_tab(key: &str) -> Option<&str> {
    generated(key, "tab").then(|| key.rsplit_once("/tab:").map(|(space, _)| space))?
}

/// Whether the last part of a layout key is a generated `kind` identity.
fn generated(key: &str, kind: &str) -> bool {
    key.rsplit_once(&format!("/{kind}:32:"))
        .is_some_and(|(_, raw)| is_opaque_id(raw))
}

fn machine_of_key(key: &str) -> Option<&str> {
    let (length, tail) = key.split_once(':')?;
    tail.get(..length.parse().ok()?)
        .filter(|machine| !machine.is_empty())
}

#[cfg(test)]
#[path = "prune_tests.rs"]
mod tests;
