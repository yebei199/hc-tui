//! Why a layout command failed, as callers read it: a stable `kind`, a
//! sentence and an exit code.
use hc_proto::client::{CallError, Error};
use hc_proto::transport;
use serde_json::json;

const CORE_STOPPED: &str = "core_stopped";
const NOT_FOUND: &str = "not_found";
const FAILED: &str = "failed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// `usage`, `core_stopped`, `not_found`, `unavailable`, `timeout` or
    /// `failed`.
    pub kind: &'static str,
    pub message: String,
    /// The program that `run` started and could not place: it runs, so
    /// starting it again would make a second one.
    pub terminal: Option<String>,
}

impl Failure {
    fn new(kind: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            terminal: None,
        }
    }

    /// The same failure, after `terminal` started.
    pub(super) fn about(self, terminal: Option<&String>) -> Self {
        Self {
            terminal: terminal.cloned(),
            ..self
        }
    }

    pub(super) fn usage(message: impl Into<String>) -> Self {
        Self::new("usage", message)
    }

    pub(super) fn timeout(message: impl Into<String>) -> Self {
        Self::new("timeout", message)
    }

    /// The core was reached and the action did not succeed.
    pub(super) fn failed(message: impl Into<String>) -> Self {
        Self::new(FAILED, message)
    }

    pub(super) fn unavailable(message: impl Into<String>) -> Self {
        Self::new("unavailable", message)
    }

    pub(super) fn not_a_pane(terminal: &str) -> Self {
        Self::new(NOT_FOUND, format!("{terminal} is not a pane in the layout"))
    }

    pub(super) fn gone(terminal: &str) -> Self {
        Self::new(NOT_FOUND, format!("{terminal} is gone"))
    }

    /// Opening the connection failed. A missing socket and a refused one both
    /// mean that no core runs; everything else is a core that cannot be
    /// reached, which starting one would not fix.
    pub(super) fn connect(error: &Error) -> Self {
        match error {
            Error::Transport(transport::Error::Io(e)) if crate::core_start::nobody_listens(e) => {
                Self::new(CORE_STOPPED, format!("no core is running: {e}"))
            }
            Error::Timeout(_) => Self::timeout(error.to_string()),
            _ => Self::unavailable(error.to_string()),
        }
    }

    /// One call on an open connection failed.
    pub(super) fn call(error: &CallError) -> Self {
        if error.is_not_found() {
            return Self::new(NOT_FOUND, error.to_string());
        }
        match error {
            CallError::Timeout => Self::timeout(error.to_string()),
            CallError::Closed | CallError::Unsupported { .. } => {
                Self::unavailable(error.to_string())
            }
            _ => Self::failed(error.to_string()),
        }
    }

    pub(super) fn is_plain(&self) -> bool {
        self.kind == FAILED
    }

    /// 3 for a stopped core, 1 for everything else.
    pub fn exit_code(&self) -> u8 {
        if self.kind == CORE_STOPPED { 3 } else { 1 }
    }

    pub fn to_json(&self) -> String {
        let mut error = json!({"kind": self.kind, "message": self.message});
        if let Some(terminal) = &self.terminal {
            error["terminal"] = json!(terminal);
        }
        json!({ "error": error }).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hc_proto::jsonrpc::{RpcError, error_kind};

    #[test]
    fn a_failed_call_says_whether_the_target_the_core_or_the_time_was_missing() {
        let answered = |kind| CallError::Rpc(RpcError::new(-32000, kind, kind, ""));
        let unsupported = CallError::Unsupported {
            method: "terminal.run".into(),
            reason: "too old".into(),
        };
        for (error, kind) in [
            (answered(error_kind::NOT_FOUND), "not_found"),
            (answered(error_kind::CONFLICT), "failed"),
            (CallError::Timeout, "timeout"),
            (CallError::Closed, "unavailable"),
            (unsupported, "unavailable"),
        ] {
            assert_eq!(Failure::call(&error).kind, kind, "{error}");
        }
    }
}
