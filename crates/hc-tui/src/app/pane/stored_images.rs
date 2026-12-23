//! What one pane tells the client-wide image budget (`app/image_budget.rs`):
//! since when it is hidden, how much its images hold, and whether they
//! changed.
use super::{Instant, Pane, State, Vt};

impl Pane {
    /// When the pane left the screen; `None` while it is shown.
    pub(crate) fn hidden_since(&self) -> Option<Instant> {
        self.pacing.off_tab_since()
    }

    /// Bytes of decoded images the VT holds.
    pub(crate) fn image_bytes(&self) -> u64 {
        self.vt.as_ref().map_or(0, Vt::kitty_image_bytes)
    }

    /// Whether the stored images may have changed since the last call. Costs
    /// one lookup however much output arrived.
    pub(crate) fn take_images_changed(&mut self) -> bool {
        let generation = self.vt.as_ref().map_or(0, Vt::kitty_generation);
        std::mem::replace(&mut self.image_generation, generation) != generation
    }

    /// Frees every stored image. Text stays, and images the program draws
    /// from now on are kept again.
    pub(crate) fn drop_images(&mut self) {
        if let Some(vt) = self.vt.as_mut()
            && let Err(error) = vt.clear_kitty_images()
            && let State::Live(live) = &mut self.state
        {
            live.vt_broken = Some(format!("kitty graphics: {error}"));
        }
    }
}
