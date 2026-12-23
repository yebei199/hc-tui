// Derived from herdr src/ui/tab_surface.rs (`tab_surface_cursor`) (Apache-2.0).
//! Reveals the focused pane's hidden cursor for CJK input methods: the host
//! terminal opens the candidate window at its own cursor, so an agent that
//! hides the cursor and paints a caret itself would leave it elsewhere.

use ratatui::layout::Rect;

use super::App;
use super::draw::CursorWish;
use crate::chrome::scroll::ScrollMetrics;
use crate::config::agent::{Agent, parse_agent_label};

impl App {
    /// `wish` for the focused pane `pane_id` drawn at `content`, made visible
    /// at the program's cursor position when `[experimental]
    /// reveal_hidden_cursor_for_cjk_ime` covers the pane. A program without a
    /// cursor position gets the pane's top-left cell, so the anchor is always
    /// inside the pane. A pane scrolled into history keeps `wish`, and so does
    /// one whose cursor is `suppressed` by an overlay or that has no `live` VT
    /// to take a cursor from.
    pub(super) fn reveal_cursor_for_cjk_ime(
        &self,
        pane_id: &str,
        content: Rect,
        scroll: Option<ScrollMetrics>,
        live: bool,
        suppressed: bool,
        wish: CursorWish,
    ) -> CursorWish {
        let scrolled_back = scroll.is_some_and(|metrics| metrics.offset_from_bottom > 0);
        let reveal = &self.shell.cjk_ime;
        if !live
            || suppressed
            || scrolled_back
            || !reveal.applies_to(|| self.agent_in_pane(pane_id))
        {
            return wish;
        }
        let position = wish
            .anchor
            .filter(|&(x, y)| x < content.width && y < content.height)
            .unwrap_or((0, 0));
        let (shape, blinking) = reveal.cursor_shape.shape();
        CursorWish {
            pos: Some(position),
            anchor: Some(position),
            shape,
            blinking,
        }
    }

    /// The agent the core reports for `pane_id` (`claude-code`, `codex`, …)
    /// under herdr's name for it.
    fn agent_in_pane(&self, pane_id: &str) -> Option<Agent> {
        self.agent_record_of(pane_id)?
            .agent
            .as_deref()
            .and_then(parse_agent_label)
    }
}
