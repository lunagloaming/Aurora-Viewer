//! The Tip Tracker window (this build's own), opened from the money
//! tracker's footer: what it is for, and the account's tip patterns in a
//! text box, one regular expression per line (`world::tip_lines`).

use crate::theme::Palette;
use crate::ui::widgets::{self, ActionKind, Floater};
use crate::world::tip_lines::{DEFAULT_PATTERNS, TipLines, compile};
use egui::{Pos2, Rect, RichText, Sense, Vec2};

pub const WINDOW: &str = "tip_tracker";

#[derive(Default)]
pub struct TipEditor {
    pub open: bool,
    /// The box's text while the window is open.
    text: Option<String>,
    /// What the last Save did.
    status: Option<Result<(), String>>,
}

/// The box's patterns: one per line, blank lines left out.
pub fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

/// The lines that do not compile: their number in the box and the
/// regex crate's reason (the last line of its message).
pub fn errors(text: &str) -> Vec<(usize, String)> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .filter_map(|(n, l)| {
            let e = compile(l.trim_end_matches('\r')).err()?.to_string();
            Some((n + 1, e.lines().last().unwrap_or_default().trim().to_owned()))
        })
        .collect()
}

impl TipEditor {
    /// Show the window while open; returns the patterns to save when Save
    /// is pressed (the caller saves them and reports with [`Self::saved`]).
    pub fn show(&mut self, ctx: &egui::Context, p: &Palette, tips: &TipLines) -> Option<Vec<String>> {
        if !self.open {
            self.text = None;
            self.status = None;
            return None;
        }
        let Self { open, text, status } = self;
        let text = text.get_or_insert_with(|| tips.pattern_lines().join("\n"));
        let mut save = None;
        let screen = ctx.content_rect();
        let mut floater = Floater::new(
            WINDOW,
            aurora_i18n::tr!("tip-tracker-title"),
            egui::pos2(screen.center().x - 280.0, screen.top() + 110.0),
            Vec2::new(560.0, 480.0),
        );
        floater.min_size = Vec2::new(380.0, 320.0);
        floater.steady_size().show(ctx, p, open, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new(aurora_i18n::tr!("tip-tracker-intro")).size(12.5).color(p.ink));
            ui.label(RichText::new(aurora_i18n::tr!("tip-tracker-help")).size(11.5).color(p.muted));
            let errors = errors(text);
            // the footer first, from the bottom up, then the box in what is
            // left (as the money tracker: the window never grows)
            let rest = ui.available_rect_before_wrap();
            let mut footer = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rest)
                    .layout(egui::Layout::bottom_up(egui::Align::Min)),
            );
            footer.horizontal(|ui| {
                let can_save = errors.is_empty() && tips.can_save();
                if ui
                    .add_enabled_ui(can_save, |ui| {
                        widgets::primary_button_sized(ui, p, aurora_i18n::tr!("tip-tracker-save"), Vec2::new(96.0, 28.0))
                    })
                    .inner
                    .clicked()
                {
                    save = Some(lines(text));
                }
                if widgets::action_button(
                    ui,
                    p,
                    "",
                    aurora_i18n::tr!("tip-tracker-defaults"),
                    ActionKind::Flat,
                    Vec2::new(0.0, 28.0),
                )
                .clicked()
                {
                    *text = DEFAULT_PATTERNS.join("\n");
                    *status = None;
                }
            });
            // why Save is off, or what it did
            let note = match (errors.first(), &*status) {
                (Some((line, e)), _) => Some((aurora_i18n::tr!("tip-tracker-invalid", line = *line, error = e), p.danger)),
                (None, _) if !tips.can_save() => Some((aurora_i18n::tr!("tip-tracker-no-account").to_owned(), p.muted)),
                (None, Some(Ok(()))) => Some((aurora_i18n::tr!("tip-tracker-saved").to_owned(), p.success)),
                (None, Some(Err(e))) => Some((e.clone(), p.danger)),
                (None, None) => None,
            };
            if let Some((note, color)) = note {
                footer.label(RichText::new(note).size(11.5).color(color));
            }
            let top = footer.min_rect().top() - 8.0;
            let area = Rect::from_min_max(rest.min, Pos2::new(rest.right(), top.max(rest.top())));
            let mut inner = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(area)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            // one pattern per row, never wrapped: a long one scrolls sideways
            let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                let font = egui::TextStyle::Monospace.resolve(ui.style());
                let job = egui::text::LayoutJob::simple(text.as_str().to_owned(), font, p.ink, f32::INFINITY);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            crate::ui::scroll_area::ScrollArea::both()
                .id_salt("tip-tracker-patterns")
                .auto_shrink([false, false])
                .max_height(area.height())
                .show(&mut inner, |ui| {
                    let edit = egui::TextEdit::multiline(text)
                        .code_editor()
                        .layouter(&mut layouter)
                        .desired_width(f32::INFINITY)
                        .desired_rows(14);
                    if crate::ui::widgets::text_edit_output(ui, edit).response.changed() {
                        *status = None;
                    }
                });
            ui.allocate_rect(rest, Sense::hover());
        });
        save
    }

    /// What saving the patterns did, shown under the box.
    pub fn saved(&mut self, result: Result<(), String>) {
        if result.is_ok() {
            // the box shows the list now in use, blank lines gone
            self.text = None;
        }
        self.status = Some(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_pattern_per_line_and_the_bad_ones_named() {
        let text = "^(.+?) tipped\r\n\n  \n(unclosed\n^You got L\\$\\d+ from (.+)$";
        assert_eq!(lines(text), ["^(.+?) tipped", "(unclosed", r"^You got L\$\d+ from (.+)$"]);
        let bad = errors(text);
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].0, 4);
        assert!(!bad[0].1.is_empty());
        assert!(errors(&DEFAULT_PATTERNS.join("\n")).is_empty());
    }
}
