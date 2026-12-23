//! Agent row layout and buffer renderer (kept separate from row assembly to
//! keep module sizes focused). The list measures a row with the same lines
//! it later draws, so heights, hits and cells cannot disagree.
use super::*;
use ratatui::text::Span;

impl AgentRow {
    /// The lines the row takes in a list `width` cells wide.
    pub(crate) fn height(&self, width: u16, config: &super::super::ClientShellConfig) -> usize {
        if self.compact {
            1
        } else if config.agents.wrap_rows {
            row_lines(self, width, config).len()
        } else {
            self.rows.len()
        }
    }
}

pub(crate) fn render_agent_row(
    buffer: &mut Buffer,
    rect: Rect,
    row: &AgentRow,
    config: &super::super::ClientShellConfig,
) {
    let palette = &config.palette;
    let row_style = if row.focused {
        Style::default().bg(palette.active_row_bg)
    } else {
        Style::default()
    };
    let lines = row_lines(row, rect.width, config);
    for (index, line) in lines.into_iter().take(rect.height as usize).enumerate() {
        Paragraph::new(line).style(row_style).render(
            Rect::new(rect.x, rect.y + index as u16, rect.width, 1),
            buffer,
        );
    }
    if let (Some(toggle), Some(expanded)) = (helper_toggle_rect(rect), row.parent_toggle) {
        let chevron = if expanded { " ▾" } else { " ▸" };
        put_text(
            buffer,
            toggle.x,
            toggle.y,
            toggle.width,
            chevron,
            row_style.fg(palette.overlay0),
        );
    }
}

/// The row's token rows laid out `width` cells wide. With `wrap_rows` a token
/// row that holds text may take two lines; otherwise each takes one.
fn row_lines(
    row: &AgentRow,
    width: u16,
    config: &super::super::ClientShellConfig,
) -> Vec<Line<'static>> {
    let palette = &config.palette;
    let name_style = Style::default()
        .fg(if row.focused {
            palette.text
        } else {
            palette.subtext0
        })
        .add_modifier(Modifier::BOLD);
    let status_style = Style::default().fg(status_color(row.status, palette));
    let secondary = Style::default().fg(palette.overlay0);
    // An ordinary row's indent stays unstyled, as before nesting.
    let tree_style = if row.levels.is_empty() {
        Style::default()
    } else {
        secondary
    };
    let icon = (
        status_icon(row.status, config.status_indicators),
        status_style,
    );
    let icon_only = [vec![ResolvedToken {
        kind: ResolvedTokenKind::StateIcon,
        style: Default::default(),
    }]];
    let rows = if row.rows.is_empty() {
        &icon_only[..]
    } else {
        &row.rows[..]
    };
    let later_tree = super::super::agent_nesting::tree_lines(&row.levels, false);
    let mut lines = Vec::with_capacity(rows.len());
    for (index, tokens) in rows.iter().enumerate() {
        // A nested row hangs under its parent's: the tree lines of its
        // levels come first, and the text starts where it would without them.
        let tree = super::super::agent_nesting::tree_lines(&row.levels, index == 0);
        let tree_width = tree.chars().count();
        let available = (width as usize).saturating_sub(1 + tree_width);
        // The helper chevron sits at the end of the row's first line only.
        let reserved = (index == 0 && row.parent_toggle.is_some())
            .then(|| helper_toggle_rect(Rect::new(0, 0, width, 1)))
            .flatten()
            .map_or(0, |toggle| toggle.width as usize);
        let first_width = available.saturating_sub(reserved);
        let spans = |max_width: usize| {
            resolved_token_spans(
                tokens,
                icon,
                status_style,
                name_style,
                secondary,
                secondary,
                palette,
                max_width,
            )
        };
        let wraps = config.agents.wrap_rows
            && !row.compact
            && first_width >= 2
            && tokens.iter().any(|token| token.kind.text_value().is_some());
        let parts = if wraps {
            super::row_wrap::wrap_token_spans(
                tokens,
                &spans(usize::MAX),
                icon.0,
                (first_width, available),
            )
        } else {
            vec![spans(first_width)]
        };
        for (part, content) in parts.into_iter().enumerate() {
            // A continuation keeps the branches that pass the row, cut to
            // the columns the token row's own tree takes.
            let tree = if part == 0 {
                tree.clone()
            } else {
                later_tree.chars().take(tree_width).collect()
            };
            let mut line = vec![Span::raw(" "), Span::styled(tree, tree_style)];
            line.extend(content);
            lines.push(Line::from(line));
        }
    }
    lines
}

pub(super) fn sidebar_status_text(status: AgentStatus) -> &'static str {
    match status {
        AgentStatus::Blocked => "blocked",
        AgentStatus::Error => "error",
        AgentStatus::Done => "done",
        AgentStatus::Working => "working",
        AgentStatus::Waiting => "waiting",
        AgentStatus::Idle | AgentStatus::Unknown => "idle",
    }
}
