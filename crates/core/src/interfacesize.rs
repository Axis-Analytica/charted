//! How large charted draws itself, in percent: per user and computer, kept in
//! `<state dir>/settings.json`. The web view's own zoom does it (`src-tauri`), so the
//! window, its menus and its dialogs grow alike. The zoom of a report page or of the model
//! diagram is another thing, and is kept nowhere.

use crate::settings::Settings;
use std::path::Path;

/// The size charted is designed at.
pub const USUAL: u16 = 100;
/// The sizes there are. At the largest, the smallest window still has room for a dialog.
pub const SIZES: &[u16] = &[80, 90, 100, 110, 125, 150, 175, 200];

/// The size nearest to `percent` (a file edited by hand can say anything).
pub fn nearest(percent: u16) -> u16 {
    *SIZES
        .iter()
        .min_by_key(|s| s.abs_diff(percent))
        .unwrap_or(&USUAL)
}

pub fn read(state_dir: &Path) -> u16 {
    Settings::read(state_dir)
        .interface_size
        .map_or(USUAL, nearest)
}

pub fn write(state_dir: &Path, percent: u16) -> std::io::Result<()> {
    Settings::change(state_dir, |s| {
        s.interface_size = (percent != USUAL).then_some(percent)
    })
}
