//! [cv-patch-bar-margin] The room the Aurora bars keep: between their islands,
//! to the screen's edges and to the windows' work area. Aurora has a fixed
//! 8 px; here it is the user's `bar_margin` setting (0 to 8 px), set once a
//! frame by the viewer before the bars are laid out.
//!
//! The bars are laid out on the UI thread (windows outside the viewer
//! included: their passes run inside the viewer's), so the value is kept per
//! thread: tests that change it do not affect each other.

use std::cell::Cell;

/// Aurora's own margin.
pub const DEFAULT: f32 = 8.0;
/// The largest margin offered: Aurora's.
pub const MAX: f32 = 8.0;

thread_local! {
    static MARGIN: Cell<f32> = const { Cell::new(DEFAULT) };
}

/// The margin in use this frame.
pub fn margin() -> f32 {
    MARGIN.with(Cell::get)
}

/// Use `value` from now on (the settings' `bar_margin`, clamped).
pub fn set(value: f32) {
    MARGIN.with(|m| m.set(clamp(value)));
}

/// Use the setting's `value`, or `AURORA_BAR_MARGIN` for this launch
/// (tests and captures, nothing saved): once a frame, before the bars.
pub fn apply(value: f32) {
    static LAUNCH: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    let launch = *LAUNCH.get_or_init(|| std::env::var("AURORA_BAR_MARGIN").ok().and_then(|v| v.trim().parse::<f32>().ok()));
    set(launch.unwrap_or(value));
}

/// A margin the bars can use: within 0 and `MAX`, whole pixels.
pub fn clamp(value: f32) -> f32 {
    if value.is_finite() {
        value.round().clamp(0.0, MAX)
    } else {
        DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_margin_is_clamped_to_whole_pixels() {
        assert_eq!(clamp(f32::NAN), DEFAULT);
        assert_eq!(clamp(-3.0), 0.0);
        assert_eq!(clamp(20.0), MAX);
        assert_eq!(clamp(3.4), 3.0);
        set(2.0);
        assert_eq!(margin(), 2.0);
        set(DEFAULT);
        assert_eq!(margin(), DEFAULT);
    }

    #[test]
    fn the_windows_work_area_follows_the_margin() {
        use super::super::islands::{HEIGHT, work_area};
        use egui::{Pos2, Rect};
        let screen = Rect::from_min_max(Pos2::ZERO, Pos2::new(1600.0, 900.0));
        let aurora = work_area(screen, 850.0);
        assert_eq!((aurora.left(), aurora.top(), aurora.right()), (8.0, 8.0 + HEIGHT + 8.0, 1592.0));
        set(0.0);
        let flush = work_area(screen, 850.0);
        set(DEFAULT);
        assert_eq!((flush.left(), flush.top(), flush.right()), (0.0, HEIGHT, 1600.0));
    }
}
