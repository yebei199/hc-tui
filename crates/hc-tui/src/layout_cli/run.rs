//! `layout run`: a new pane beside another one, in a new tab or in a new
//! workspace, created exactly as the UI creates one.
use super::args::{Place, Run};
use super::failure::Failure;
use super::focus;
use super::session::Session;
use crate::operations::{Action, Change, Creation, Outcome, local_key};
use crate::placement;
use crate::structure::{BESIDE_LABEL, Beside, Document};
use serde_json::{Value, json};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Taking the placement label off again must not hold up the answer.
const TIDY: Duration = Duration::from_secs(1);

pub(super) async fn run(session: &Session, request: &Run) -> Result<Value, Failure> {
    let mut creation = creation(session, request)?;
    let started = Arc::new(OnceLock::new());
    creation.started = Some(Arc::clone(&started));
    match place(session, request, creation).await {
        Err(failure) => Err(failure.about(started.get())),
        printed => printed,
    }
}

async fn place(session: &Session, request: &Run, creation: Creation) -> Result<Value, Failure> {
    let labelled = creation.params.labels.contains_key(BESIDE_LABEL);
    // Never repeated: after an unclear answer the program may be running.
    let Outcome::Written(written) = session.act(Action::Create(Box::new(creation))).await? else {
        return Err(Failure::failed("the core started nothing"));
    };
    let placed = written.created.as_deref().and_then(|terminal| {
        let (space, tab) = place_of(&written.document, terminal)?;
        Some((terminal, space, tab))
    });
    let (terminal, space, tab) =
        placed.ok_or_else(|| Failure::failed("the new terminal has no place in the layout"))?;
    // The program runs and has its place: from here on nothing is a failure
    // of the command, or a caller would start it twice.
    if labelled {
        // The document holds the place now. A label left behind is ignored.
        let clear = json!({"terminal": terminal, "labels": {BESIDE_LABEL: ""}});
        let _ = session
            .client
            .call_timeout("terminal.label", Some(clear), TIDY)
            .await;
    }
    if let Some(warning) = &written.herdr_app_warning {
        eprintln!("warning: herdr-app registration skipped: {warning}");
    }
    if request.focus
        && let Err(failure) = focus::request(&session.client, terminal).await
    {
        eprintln!(
            "warning: {terminal} runs but was not focused: {}",
            failure.message
        );
    }
    Ok(json!({"terminal": terminal, "space": space, "tab": tab}))
}

fn creation(session: &Session, request: &Run) -> Result<Creation, Failure> {
    let mut creation = match &request.place {
        Place::Split {
            target,
            vertical,
            ratio,
        } => {
            if !session.is_pane(target) {
                return Err(Failure::not_a_pane(target));
            }
            let place = placement::Place::Split {
                vertical: *vertical,
                ratio: *ratio,
                zoomed: false,
            };
            let mut creation = beside(session, target, place)?;
            let split = Beside {
                target: target.clone(),
                vertical: *vertical,
                ratio: *ratio,
            };
            creation
                .params
                .labels
                .insert(BESIDE_LABEL.into(), split.label());
            creation
        }
        Place::Tab { target, name } => {
            let mut creation = beside(session, &session.pane_of(target)?, placement::Place::Tab)?;
            if let Change::NewTab { name: label, .. } = &mut creation.edit.change {
                label.clone_from(name);
            }
            creation.register_herdr_app = session.settings.register_herdr_app;
            creation
        }
        Place::Space { name } => {
            let folder = here(session).map(|folder| folder.to_string_lossy().into_owned());
            let mut creation =
                placement::fresh_workspace(&session.view, None, folder, name.clone())
                    .map_err(Failure::failed)?;
            if let Some(adoption) = &mut creation.space_adoption {
                adoption.custom_label = !name.is_empty();
            }
            creation.register_herdr_app = session.settings.register_herdr_app;
            creation
        }
    };
    let params = &mut creation.params;
    if let Some(cwd) = &request.cwd {
        // Relative to where the command runs, which the core cannot know.
        params.cwd = Some(match here(session).filter(|_| params.on.is_none()) {
            Some(folder) => folder.join(cwd).to_string_lossy().into_owned(),
            None => cwd.clone(),
        });
    }
    params.argv.clone_from(&request.argv);
    params.env.extend(request.env.iter().cloned());
    if let Some(title) = request.title.as_ref().filter(|title| !title.is_empty()) {
        params.labels.insert("herdr.title".into(), title.clone());
    }
    creation.report_created = true;
    creation.focus = request.focus;
    Ok(creation)
}

fn beside(session: &Session, pane: &str, place: placement::Place) -> Result<Creation, Failure> {
    let projection = session.project(Some(pane));
    session
        .read(&projection, pane)
        .creation(None, place)
        .map_err(Failure::failed)
}

/// The folder the command was started in, when the core shares it.
fn here(session: &Session) -> Option<&std::path::PathBuf> {
    session.settings.local.as_ref()?.folder.as_ref()
}

/// The workspace and tab ids `terminal` was stored under, as `layout show`
/// prints them.
fn place_of(document: &Document, terminal: &str) -> Option<(String, String)> {
    let (key, _) = document.tabs.iter().find(|(_, tab)| {
        tab.root
            .as_ref()
            .is_some_and(|root| root.terminals().iter().any(|id| id == terminal))
    })?;
    let tab = local_key(key)?;
    // `space:<length>:<name>/tab:…`: the name may hold any character.
    let (length, rest) = tab.strip_prefix("space:")?.split_once(':')?;
    let end = tab.len() - rest.len() + length.parse::<usize>().ok()?;
    Some((tab.get(..end)?.to_owned(), tab.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structure::{TabLayout, Tree};

    #[test]
    fn a_place_keeps_a_space_name_with_separators_whole() {
        let tab = "space:9:a/tab:1:b/tab:3:one";
        let mut document = Document::default();
        document.tabs.insert(
            crate::project::layout_key(Some("host-a"), tab),
            TabLayout {
                root: Some(Tree::pane("host-a/t2")),
                ..Default::default()
            },
        );
        assert_eq!(
            place_of(&document, "host-a/t2"),
            Some(("space:9:a/tab:1:b".to_owned(), tab.to_owned()))
        );
        assert_eq!(place_of(&document, "t2"), None);
    }
}
