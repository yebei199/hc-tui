use super::super::tests::{edit, hello, request, store};
use super::*;
use crate::operations::{Action, Change};
use crate::structure::{Adoption, TabLayout, Tree};
use crate::testcore::{self, FakeCore};
use hc_proto::frame::Frame;
use serde_json::{Value, json};

const TAB: &str = "0:/space:4:work/tab:3:tab";
const DEAD: &str = "0123456789abcdef0123456789abcdef";
const ALIVE: &str = "fedcba9876543210fedcba9876543210";

/// Runs `change` against a core that stores `document`, and returns what was
/// written and which terminals were asked about. `answer` is the state of a
/// terminal the core still has, or the kind of the error.
async fn write(
    edit: Edit,
    document: &Document,
    answer: fn(&str) -> Result<&'static str, &'static str>,
) -> (Document, Vec<String>) {
    let (mut store, mut core) = store();
    let stored = serde_json::to_value(document).unwrap();
    let server = tokio::spawn(async move {
        hello(&mut core, &["doc.get", "doc.set", "terminal.get"]).await;
        let mut asked = Vec::new();
        loop {
            let call = core.read_request().await;
            if call["method"] == "doc.set" {
                core.reply(&call["id"], json!({"version": 5})).await;
                let value = call["params"]["value"].clone();
                return (Document::decode(value).unwrap(), asked);
            }
            asked.extend(answer_read(&mut core, &call, &stored, answer).await);
        }
    });
    store.submit(request(Action::Edit(edit))).unwrap();
    let outcome = tokio::time::timeout(testcore::DEADLINE, store.results.recv()).await;
    assert!(outcome.unwrap().unwrap().is_ok());
    server.await.unwrap()
}

/// Answers a read; the terminal it asked about, if it was a lookup.
async fn answer_read(
    core: &mut FakeCore,
    call: &Value,
    stored: &Value,
    answer: fn(&str) -> Result<&'static str, &'static str>,
) -> Option<String> {
    match call["method"].as_str().unwrap() {
        "doc.get" => {
            core.reply(&call["id"], json!({"version": 4, "value": stored}))
                .await;
            None
        }
        "terminal.get" => {
            let id = call["params"]["terminal"].as_str().unwrap();
            reply(core, call, id, answer(id)).await;
            Some(id.to_owned())
        }
        other => panic!("unexpected call {other}"),
    }
}

async fn reply(core: &mut FakeCore, call: &Value, id: &str, answer: Result<&str, &str>) {
    match answer {
        Ok(state) => {
            let mut record = testcore::minimal_terminal();
            record["address"] = json!(id);
            record["state"] = json!(state);
            core.reply(&call["id"], record).await;
        }
        Err(kind) => {
            let error = json!({"jsonrpc": "2.0", "id": call["id"], "error":
                {"code": -32000, "message": kind, "data": {"kind": kind}}});
            core.send(&Frame::data(0, serde_json::to_vec(&error).unwrap()).encode())
                .await;
        }
    }
}

fn panes(ids: &[&str]) -> Option<Tree> {
    let ids = ids.iter().map(|id| (*id).to_owned()).collect::<Vec<_>>();
    Tree::balanced(&ids, true)
}

fn tab(ids: &[&str]) -> TabLayout {
    TabLayout {
        root: panes(ids),
        ..Default::default()
    }
}

fn names_the_tab(known: &[&str]) -> Edit {
    let mut edit = edit(Change::Name("renamed".into()));
    edit.incarnations = known.iter().map(|id| ((*id).to_owned(), 1)).collect();
    edit
}

#[tokio::test]
async fn only_panes_the_core_removed_leave_the_tree() {
    let mut document = Document {
        focus: Some("t2".into()),
        ..Default::default()
    };
    let stored = ["t1", "t2", "t3", "host-a/t4", "host-a/t5", "host-b/t6"];
    let layout = TabLayout {
        focused: Some("t2".into()),
        zoomed: Some("t2".into()),
        ..tab(&stored)
    };
    document.tabs.insert(TAB.into(), layout);
    // t2 and host-a/t4 are gone; t3 is finished and may be started again;
    // host-a does not answer for t5; host-b is not connected at all.
    let edit = names_the_tab(&["t1", "host-a/t1"]);
    let (written, asked) = write(edit, &document, |id| match id {
        "t3" => Ok("finished"),
        "host-a/t5" => Err("unavailable"),
        _ => Err("not_found"),
    })
    .await;
    let layout = &written.tabs[TAB];
    assert_eq!(
        layout.root.as_ref().unwrap().terminals(),
        ["t1", "t3", "host-a/t5", "host-b/t6"]
    );
    assert_eq!(layout.focused.as_deref(), Some("t1"));
    assert_eq!(layout.zoomed, None);
    assert_eq!(written.focus.as_deref(), Some("t1"));
    assert_eq!(asked, ["t2", "t3", "host-a/t4", "host-a/t5"]);
}

#[tokio::test]
async fn a_dead_tab_goes_when_nothing_can_come_back_under_its_identity() {
    let space = |raw: &str| format!("0:/space:{}:{raw}", raw.len());
    let tab_of = |space: &str, raw: &str| format!("{space}/tab:{}:{raw}", raw.len());
    let id = |key: &str| edit::local_key(key).unwrap().to_owned();
    let (work, dead, alive) = (space("work"), space(DEAD), space(ALIVE));
    let mut document = Document::default();
    // One tab each: gone with its pane, alive, labelled by hand, and saved
    // without the pane that is labelled into it.
    let entries = [
        (tab_of(&work, DEAD), "t2"),
        (tab_of(&work, ALIVE), "t3"),
        (tab_of(&work, "tests"), "t4"),
        (tab_of(&dead, DEAD), "t5"),
        (tab_of(&alive, ALIVE), "t6"),
        (tab_of(&alive, DEAD), "t7"),
    ];
    for (key, terminal) in &entries {
        document.tabs.insert(key.clone(), tab(&[terminal]));
        let home = key.rsplit_once("/tab:").unwrap().0.to_owned();
        document.active.insert(home.clone(), key.clone());
        document.order.entry(home).or_default().push(id(key));
    }
    for (home, raw) in [(&dead, DEAD), (&alive, ALIVE)] {
        let adoption = Adoption {
            space: raw.into(),
            ..Default::default()
        };
        document.adoptions.insert(home.clone(), adoption);
    }
    let mut edit = names_the_tab(&["t1", "t3"]);
    edit.occupied.insert(tab_of(&alive, ALIVE));
    let (written, _) = write(edit, &document, |_| Err("not_found")).await;
    let left = written.tabs.keys().map(String::as_str).collect::<Vec<_>>();
    let mut kept = vec![
        TAB.to_owned(),
        tab_of(&work, ALIVE),
        tab_of(&work, "tests"),
        tab_of(&alive, ALIVE),
    ];
    kept.sort();
    assert_eq!(left, kept);
    let tabs = [tab_of(&work, ALIVE), tab_of(&work, "tests")];
    assert_eq!(written.order[&work], tabs.map(|key| id(&key)));
    assert_eq!(written.order[&alive], [id(&tab_of(&alive, ALIVE))]);
    assert!(!written.active.contains_key(&alive), "its tab is gone");
    for section in [
        written.order.contains_key(&dead),
        written.active.contains_key(&dead),
        written.adoptions.contains_key(&dead),
    ] {
        assert!(!section, "nothing of the dead workspace stays");
    }
    assert!(written.adoptions.contains_key(&alive));
}
