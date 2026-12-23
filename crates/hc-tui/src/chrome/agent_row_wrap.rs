// Derived from src/ui/sidebar/wrap.rs of a herdr fork (Apache-2.0).
//! Lays one resolved token row over at most two sidebar lines.

use ratatui::{style::Style, text::Span};
use unicode_segmentation::UnicodeSegmentation;

use crate::chrome::spans::fixed_token_width;
use crate::chrome::text::display_width;
use crate::chrome::tokens::{ResolvedToken, separator};

/// A second line narrower than this drops the hanging indent instead.
const MIN_SECOND_LINE_WIDTH: usize = 6;

/// One grapheme cluster: the unit the terminal draws, so a wide character or
/// a combined emoji is never split.
#[derive(Clone, Copy)]
struct Cluster<'a> {
    text: &'a str,
    width: usize,
    style: Style,
}

impl Cluster<'_> {
    fn is_space(&self) -> bool {
        self.text.chars().all(char::is_whitespace)
    }
}

/// Lays the untruncated `spans` of `resolved` over one line of `first_width`
/// cells and, when they do not fit, a second of `second_width`. The second
/// line hangs under the first text token, its indent a leading span, and ends
/// in `…` when text is left over.
pub(super) fn wrap_token_spans(
    resolved: &[ResolvedToken],
    spans: &[Span<'static>],
    state_icon: &str,
    (first_width, second_width): (usize, usize),
) -> Vec<Vec<Span<'static>>> {
    let clusters = spans
        .iter()
        .flat_map(|span| {
            span.content.graphemes(true).map(move |text| Cluster {
                text,
                width: display_width(text),
                style: span.style,
            })
        })
        .collect::<Vec<_>>();
    if width_of(&clusters) <= first_width {
        return vec![merge(&clusters)];
    }
    let fitting = fit_count(&clusters, first_width);
    if fitting == 0 {
        return vec![ellipsize(&clusters, first_width)];
    }
    let lead = leading_width(resolved, state_icon);
    let hang = if second_width.saturating_sub(lead) < MIN_SECOND_LINE_WIDTH {
        0
    } else {
        lead
    };
    let rest_width = second_width - hang;
    let split = break_point(&clusters, fitting, fit_count(&clusters, lead), rest_width);
    let mut lines = vec![merge(trim_end(&clusters[..split]))];
    let rest = trim_start(&clusters[split..]);
    if !rest.is_empty() {
        let mut second = Vec::new();
        if hang > 0 {
            second.push(Span::raw(" ".repeat(hang)));
        }
        second.extend(if width_of(rest) <= rest_width {
            merge(rest)
        } else {
            ellipsize(rest, rest_width)
        });
        lines.push(second);
    }
    lines
}

/// The cells the icon and status tokens take before the first text token.
fn leading_width(resolved: &[ResolvedToken], state_icon: &str) -> usize {
    let first_text = resolved
        .iter()
        .position(|token| token.kind.text_value().is_some())
        .unwrap_or(0);
    resolved[..first_text]
        .iter()
        .zip(&resolved[1..])
        .map(|(token, next)| {
            fixed_token_width(&token.kind, state_icon) + display_width(separator(token, next))
        })
        .sum()
}

/// Where the first line ends, given that `fitting` clusters (fewer than all)
/// fit on it: at a word boundary after the `lead` clusters when the word
/// pushed down fits the second line, otherwise after the last that fits.
fn break_point(clusters: &[Cluster], fitting: usize, lead: usize, rest_width: usize) -> usize {
    if clusters[fitting].is_space() {
        return fitting;
    }
    (lead + 1..=fitting)
        .rev()
        .find(|&at| can_break(&clusters[at - 1], &clusters[at]))
        .filter(|&at| width_of(first_word(&clusters[at..])) <= rest_width)
        .unwrap_or(fitting)
}

/// A line may break anywhere but inside a run of narrow non-space clusters (a
/// Latin word), where only a hyphen or slash ends a word. Wide scripts such as
/// Chinese break between any two characters.
fn can_break(before: &Cluster, after: &Cluster) -> bool {
    let in_word = |cluster: &Cluster| cluster.width < 2 && !cluster.is_space();
    !(in_word(before) && in_word(after)) || matches!(before.text, "-" | "/")
}

fn first_word<'a, 'b>(clusters: &'a [Cluster<'b>]) -> &'a [Cluster<'b>] {
    let end = (1..clusters.len())
        .find(|&at| can_break(&clusters[at - 1], &clusters[at]))
        .unwrap_or(clusters.len());
    &clusters[..end]
}

/// As many of `clusters` (at least one) as fit `width` cells with a `…` after.
fn ellipsize(clusters: &[Cluster], width: usize) -> Vec<Span<'static>> {
    let keep = fit_count(clusters, width.saturating_sub(1));
    let mut kept = trim_end(&clusters[..keep]).to_vec();
    kept.push(Cluster {
        text: "…",
        width: 1,
        style: clusters[keep.saturating_sub(1)].style,
    });
    merge(&kept)
}

/// How many leading clusters fit `width` cells.
fn fit_count(clusters: &[Cluster], width: usize) -> usize {
    let mut used = 0;
    clusters
        .iter()
        .take_while(|cluster| {
            used += cluster.width;
            used <= width
        })
        .count()
}

fn width_of(clusters: &[Cluster]) -> usize {
    clusters.iter().map(|cluster| cluster.width).sum()
}

fn trim_end<'a, 'b>(clusters: &'a [Cluster<'b>]) -> &'a [Cluster<'b>] {
    let end = clusters
        .iter()
        .rposition(|cluster| !cluster.is_space())
        .map_or(0, |last| last + 1);
    &clusters[..end]
}

fn trim_start<'a, 'b>(clusters: &'a [Cluster<'b>]) -> &'a [Cluster<'b>] {
    let start = clusters
        .iter()
        .position(|cluster| !cluster.is_space())
        .unwrap_or(clusters.len());
    &clusters[start..]
}

fn merge(clusters: &[Cluster]) -> Vec<Span<'static>> {
    clusters
        .chunk_by(|left, right| left.style == right.style)
        .map(|run| {
            let text = run.iter().map(|cluster| cluster.text).collect::<String>();
            Span::styled(text, run[0].style)
        })
        .collect()
}
