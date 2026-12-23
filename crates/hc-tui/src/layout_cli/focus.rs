//! `layout focus`: the documented request in the `hc-tui-focus` document,
//! which every connected client follows, plus the shared focus a client
//! started later restores.
use super::failure::Failure;
use super::session::Session;
use crate::app::FOCUS_DOC_NAME;
use crate::operations::{Action, Backoff, Change};
use hc_proto::client::Client;
use hc_proto::doc::{DocGetParams, DocSetParams};
use hc_proto::jsonrpc::error_kind;
use serde_json::{Value, json};
use std::time::Duration;

const REQUEST: Duration = Duration::from_secs(2);

pub(super) async fn focus(session: &Session, terminal: &str) -> Result<Value, Failure> {
    let projection = session.project(Some(terminal));
    if let Some(edit) = session
        .read(&projection, terminal)
        .layout_edit(Change::Focus(terminal.to_owned()))
    {
        session.act_on(terminal, Action::Edit(edit)).await?;
    } else if !projection
        .snapshot
        .agents
        .iter()
        .any(|agent| agent.worker_popup && agent.pane_id == terminal)
    {
        // A worker without a tab has no place in the document; clients open
        // it in a popup. Anything else is nowhere to be shown.
        return Err(Failure::not_a_pane(terminal));
    }
    request(&session.client, terminal).await?;
    Ok(super::done(terminal))
}

/// Asks every connected client to show `terminal`.
pub(super) async fn request(client: &Client, terminal: &str) -> Result<(), Failure> {
    tokio::time::timeout(REQUEST, write(client, terminal))
        .await
        .map_err(|_| Failure::timeout("the focus request was not confirmed in time"))?
}

async fn write(client: &Client, terminal: &str) -> Result<(), Failure> {
    let id = crate::placement::opaque_id().map_err(Failure::failed)?;
    let mut backoff = Backoff::new();
    loop {
        let current = client
            .doc_get(DocGetParams {
                name: FOCUS_DOC_NAME.into(),
                on: None,
            })
            .await
            .map_err(|e| Failure::call(&e))?;
        let written = client
            .doc_set(DocSetParams {
                name: FOCUS_DOC_NAME.into(),
                on: None,
                value: json!({"schema": 1, "id": id, "target": {"terminal": terminal}}),
                version: current.version,
            })
            .await;
        match written {
            Ok(_) => return Ok(()),
            Err(error) if error.is_kind(error_kind::CONFLICT) => {
                if !backoff.pause().await {
                    return Err(Failure::failed("other focus requests kept winning"));
                }
            }
            Err(error) => return Err(Failure::call(&error)),
        }
    }
}
