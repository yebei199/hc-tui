//! `[experimental]` keys that reveal a hidden cursor for CJK input methods:
//! herdr's names, defaults and accepted values.

use super::tests::load_text;
use crate::config::ImeCursorShape;
use crate::config::agent::Agent;

fn reveal(text: &str) -> crate::config::CjkImeReveal {
    let loaded = load_text(text);
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    crate::config::CjkImeReveal::from_config(&loaded.config.experimental)
}

#[test]
fn the_reveal_is_off_by_default_with_a_steady_block() {
    let defaults = reveal("");
    assert!(!defaults.applies_to(|| Some(Agent::Claude)));
    assert_eq!(defaults.cursor_shape, ImeCursorShape::SteadyBlock);
}

#[test]
fn an_empty_list_covers_every_program_and_a_list_only_its_agents() {
    let any = reveal("[experimental]\nreveal_hidden_cursor_for_cjk_ime = true\n");
    assert!(any.applies_to(|| None));

    let listed = reveal(
        "[experimental]\nreveal_hidden_cursor_for_cjk_ime = true\n\
         cjk_ime_agents = ['Claude', 'no-such-agent', 'codex']\n",
    );
    assert!(listed.applies_to(|| Some(Agent::Claude)));
    assert!(listed.applies_to(|| Some(Agent::Codex)));
    assert!(!listed.applies_to(|| Some(Agent::Pi)));
    assert!(!listed.applies_to(|| None));

    // Only typos: herdr reveals nothing rather than everything.
    let typos = reveal(
        "[experimental]\nreveal_hidden_cursor_for_cjk_ime = true\ncjk_ime_agents = ['cluade']\n",
    );
    assert!(!typos.applies_to(|| Some(Agent::Claude)));
    assert!(!typos.applies_to(|| None));
}

#[test]
fn every_cursor_shape_herdr_accepts_parses() {
    for (value, shape) in [
        ("block", ImeCursorShape::Block),
        ("steady_block", ImeCursorShape::SteadyBlock),
        ("underline", ImeCursorShape::Underline),
        ("steady_underline", ImeCursorShape::SteadyUnderline),
        ("bar", ImeCursorShape::Bar),
        ("steady_bar", ImeCursorShape::SteadyBar),
    ] {
        let text = format!("[experimental]\ncjk_ime_cursor_shape = '{value}'\n");
        assert_eq!(reveal(&text).cursor_shape, shape, "{value}");
    }
}
