//! A core that keeps terminals and documents like the real one, for commands
//! whose calls matter less than what they leave behind.
use super::session::{Session, Settings};
use super::{Failure, args, perform};
use crate::testcore::{self, FakeCore};
use hc_proto::frame::Frame;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::mpsc;

const METHODS: &[&str] = &[
    "hello",
    "events.subscribe",
    "terminal.list",
    "terminal.get",
    "terminal.run",
    "terminal.kill",
    "terminal.rm",
    "terminal.label",
    "terminal.keep",
    "doc.get",
    "doc.set",
];

/// What another client does to the stored layout document.
pub(super) type Intrusion = Box<dyn FnOnce(&mut Value) + Send>;

#[derive(Default)]
pub(super) struct State {
    pub terminals: Vec<Value>,
    pub docs: BTreeMap<String, (Value, u64)>,
    /// Every request in order: method and params.
    pub calls: Vec<(String, Value)>,
    /// Runs right after the next `terminal.run`, before the command can
    /// write the new pane's place.
    pub after_run: Option<Intrusion>,
    /// Runs between the next read of the layout document and its write.
    pub before_write: Option<Intrusion>,
    /// Another client wins every write.
    pub always_conflicts: bool,
    /// Terminal numbers are never given out twice.
    pub last_number: usize,
}

#[derive(Clone, Default)]
pub(super) struct Core(Arc<Mutex<State>>);

/// A live terminal record in space `work`.
pub(super) fn terminal(address: &str, tab: &str) -> Value {
    let mut record = testcore::minimal_terminal();
    let number = crate::project::term_num(address);
    record["address"] = json!(address);
    record["created_ms"] = json!(number);
    record["labels"] = json!({"herdr.space": "work", "herdr.tab": tab});
    record
}

impl Core {
    pub(super) fn new(terminals: Vec<Value>) -> Self {
        let core = Self::default();
        core.state().terminals = terminals;
        core
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// The stored layout document.
    pub(super) fn layout(&self) -> crate::structure::Document {
        let value = self.state().docs.get("hc-tui").cloned();
        crate::structure::Document::decode(value.map_or(Value::Null, |(value, _)| value)).unwrap()
    }

    pub(super) fn set_layout(&self, value: Value) {
        self.state().docs.insert("hc-tui".into(), (value, 1));
    }

    pub(super) fn called(&self, method: &str) -> Vec<Value> {
        self.state()
            .calls
            .iter()
            .filter(|(name, _)| name == method)
            .map(|(_, params)| params.clone())
            .collect()
    }

    /// Runs one command line against this core.
    pub(super) async fn run(&self, line: &[&str]) -> Result<Value, Failure> {
        let words = line.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
        let command = args::parse(&words)?;
        let session = self.open(command.target()).await?;
        perform(&session, &command).await
    }

    pub(super) async fn open(&self, target: Option<&str>) -> Result<Session, Failure> {
        let (accepted, connections) = mpsc::channel(4);
        let core = self.clone();
        testcore::spawn_fake(connections, move |wire, framed| {
            let core = core.clone();
            Box::pin(async move { core.serve(wire, framed).await })
        });
        let (_, sub) = testcore::openers(accepted.clone());
        Session::open(
            testcore::shared_rpc_opener(accepted),
            sub,
            target,
            Settings {
                register_herdr_app: false,
                local: None,
            },
        )
        .await
    }

    async fn serve(&self, mut wire: FakeCore, framed: bool) {
        if !framed {
            let snapshot = json!({"seq": 1, "terminals": self.state().terminals.clone()});
            wire.answer_hello(false, METHODS, &[]).await;
            let request = wire.read_message().await;
            wire.reply_line(&request["id"], snapshot).await;
            return;
        }
        wire.answer_hello(true, METHODS, &[]).await;
        while let Some(frame) = wire.try_read_frame().await {
            let request: Value = serde_json::from_slice(&frame.payload).unwrap();
            let method = request["method"].as_str().unwrap().to_owned();
            let answer = self.state().answer(&method, &request["params"]);
            match answer {
                Ok(result) => wire.reply(&request["id"], result).await,
                Err(kind) => {
                    let error = json!({"jsonrpc": "2.0", "id": request["id"], "error":
                        {"code": -32000, "message": kind, "data": {"kind": kind}}});
                    let payload = serde_json::to_vec(&error).unwrap();
                    wire.send(&Frame::data(0, payload).encode()).await;
                }
            }
        }
    }
}

impl State {
    fn answer(&mut self, method: &str, params: &Value) -> Result<Value, &'static str> {
        self.calls.push((method.to_owned(), params.clone()));
        let at = self
            .terminals
            .iter()
            .position(|t| t["address"] == params["terminal"]);
        match method {
            "doc.get" => {
                let name = params["name"].as_str().unwrap();
                let (value, version) = self.docs.get(name).cloned().unwrap_or_default();
                Ok(json!({"value": value, "version": version}))
            }
            "doc.set" => {
                let name = params["name"].as_str().unwrap();
                if name == "hc-tui"
                    && let Some(intrusion) = self.before_write.take()
                {
                    self.intrude(intrusion);
                }
                let current = self.docs.get(name).map_or(0, |(_, version)| *version);
                if params["version"] != current || self.always_conflicts {
                    return Err("conflict");
                }
                self.docs
                    .insert(name.to_owned(), (params["value"].clone(), current + 1));
                Ok(json!({"version": current + 1}))
            }
            "terminal.run" => {
                let number = self.last_number.max(self.terminals.len()) + 1;
                self.last_number = number;
                let mut record = testcore::minimal_terminal();
                record["address"] = json!(format!("t{number}"));
                record["created_ms"] = json!(number);
                record["labels"] = params["labels"].clone();
                if let Some(cwd) = params["cwd"].as_str() {
                    record["cwd"] = json!(cwd);
                }
                self.terminals.push(record.clone());
                if let Some(intrusion) = self.after_run.take() {
                    self.intrude(intrusion);
                }
                Ok(record)
            }
            "terminal.get" | "terminal.keep" => {
                at.map(|at| self.terminals[at].clone()).ok_or("not_found")
            }
            "terminal.kill" => at.map(|at| self.terminals.remove(at)).ok_or("not_found"),
            "terminal.rm" => Err("not_found"),
            "terminal.label" => {
                let record = &mut self.terminals[at.ok_or("not_found")?];
                let labels = record["labels"].as_object_mut().unwrap();
                for (key, value) in params["labels"].as_object().unwrap() {
                    if value == "" {
                        labels.remove(key);
                    } else {
                        labels.insert(key.clone(), value.clone());
                    }
                }
                Ok(record.clone())
            }
            other => panic!("unexpected call {other}"),
        }
    }

    /// Another client's write lands.
    fn intrude(&mut self, intrusion: Intrusion) {
        let (value, version) = self.docs.entry("hc-tui".into()).or_default();
        if value.is_null() {
            *value = json!({"schema": 1});
        }
        intrusion(value);
        *version += 1;
    }
}
