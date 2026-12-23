//! One limit over the images of all hidden panes. Each pane's VT bounds its
//! own images, but the client caches many panes, and together they could hold
//! far more than the desktop has to spare.

use super::App;

/// Decoded image bytes all hidden panes may hold together: 1 GiB, about forty
/// 3200x2000 screenshots. Panes on screen have only their own limit.
pub(super) const HIDDEN_IMAGE_BYTES: u64 = 1024 * 1024 * 1024;

impl App {
    /// Drops the images of the panes hidden longest until the hidden panes
    /// fit `hidden_image_limit`. Reading the sizes walks every hidden pane's
    /// scrollback pages, so this runs when a pane is hidden or a hidden pane's
    /// images changed, never per frame or per output byte.
    ///
    /// Only cached observers count: a hidden float gives up its images when
    /// it is parked, and a size lease never stores any.
    pub(super) fn trim_hidden_images(&mut self) {
        let mut hidden: Vec<_> = self
            .observers
            .iter()
            .filter_map(|(id, pane)| Some((pane.hidden_since()?, pane.image_bytes(), id.clone())))
            .filter(|(_, bytes, _)| *bytes > 0)
            .collect();
        let mut total: u64 = hidden.iter().map(|(_, bytes, _)| bytes).sum();
        if total <= self.hidden_image_limit {
            return;
        }
        hidden.sort();
        for (_, bytes, id) in hidden {
            if total <= self.hidden_image_limit {
                break;
            }
            if let Some(pane) = self.observers.get_mut(&id) {
                pane.drop_images();
                total -= bytes;
            }
        }
    }
}
