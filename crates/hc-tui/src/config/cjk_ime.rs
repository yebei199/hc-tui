// Derived from herdr src/config/model.rs (`ImeCursorShape`) and
// src/app/mod.rs (`parse_cjk_ime_agents`) (Apache-2.0).
//! `[experimental] reveal_hidden_cursor_for_cjk_ime` and its two companion
//! keys: when the host cursor follows a program that hides its own, so the
//! input method's candidate window stays at the program's caret.

use hc_vt::CursorShape;
use serde::Deserialize;

use super::ExperimentalConfig;
use super::agent::{Agent, parse_agent_label};

/// `cjk_ime_cursor_shape`: the DECSCUSR shape of the revealed cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImeCursorShape {
    Block,
    #[default]
    SteadyBlock,
    Underline,
    SteadyUnderline,
    Bar,
    SteadyBar,
}

impl ImeCursorShape {
    /// The cursor shape and whether it blinks.
    pub fn shape(self) -> (CursorShape, bool) {
        match self {
            Self::Block => (CursorShape::Block, true),
            Self::SteadyBlock => (CursorShape::Block, false),
            Self::Underline => (CursorShape::Underline, true),
            Self::SteadyUnderline => (CursorShape::Underline, false),
            Self::Bar => (CursorShape::Bar, true),
            Self::SteadyBar => (CursorShape::Bar, false),
        }
    }
}

/// The three keys resolved: which panes reveal a hidden cursor, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CjkImeReveal {
    enabled: bool,
    /// `None` without a configured list: any program qualifies. A list whose
    /// names are all unknown stays an empty list and matches nothing.
    agents: Option<Vec<Agent>>,
    pub cursor_shape: ImeCursorShape,
}

impl CjkImeReveal {
    /// Unknown agent names are dropped, so a typo cannot disable the others.
    pub fn from_config(config: &ExperimentalConfig) -> Self {
        Self {
            enabled: config.reveal_hidden_cursor_for_cjk_ime,
            agents: (!config.cjk_ime_agents.is_empty()).then(|| {
                config
                    .cjk_ime_agents
                    .iter()
                    .filter_map(|name| parse_agent_label(name))
                    .collect()
            }),
            cursor_shape: config.cjk_ime_cursor_shape,
        }
    }

    /// The value after a config reload: the one `section` gives, or the running
    /// one without a valid section.
    pub fn reloaded(&self, section: Option<&ExperimentalConfig>) -> Self {
        section.map_or_else(|| self.clone(), Self::from_config)
    }

    /// Whether a pane reveals its cursor; `agent` names the agent in it and
    /// is only asked when a list is configured.
    pub fn applies_to(&self, agent: impl FnOnce() -> Option<Agent>) -> bool {
        self.enabled
            && self
                .agents
                .as_ref()
                .is_none_or(|listed| agent().is_some_and(|agent| listed.contains(&agent)))
    }
}
