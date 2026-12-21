//! `AURORA_DEMO_DOCK=<mode>` (cv-feature-window-docking): real pointer
//! gestures on the People window and Conversations (both opened at frame
//! 380), from frame 480, one every 40 frames, for the edge docking
//! (`ui::layout::dock`):
//!
//! - `left`, `right`: People dropped at that edge;
//! - `guide`: People held at the left edge, not dropped (the guide shows);
//! - `two`: People at the left edge, then Conversations below it;
//! - `guide-two`: as `two`, Conversations held (where it would land);
//! - `undock`: People docked left, then pulled out to the middle;
//! - `width`: People docked left, then its inner edge dragged 120 points;
//! - `split`: `two`, then the boundary between them dragged 150 points up;
//! - `right-two`: People and Conversations at the right edge;
//! - `right-narrow`: People docked right, then its inner edge dragged 150
//!   points outward: clear of the bottom bar, it reaches the screen's
//!   bottom.
//!
//! The last gesture ends at frame 480 + 40 × steps; capture after it
//! (`AURORA_CAPTURE_FRAMES`). Nothing is saved: the demo's layout is its own.

use super::*;
use egui::{Pos2, Vec2};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq)]
enum Grip {
    Title,
    /// The column's inner edge, half way down the window.
    Inner,
    /// The window's bottom edge.
    Bottom,
}

#[derive(Clone, Copy)]
enum To {
    /// The pointer at the left or right edge, at that share of the height.
    Left(f32),
    Right(f32),
    By(Vec2),
}

#[derive(Clone, Copy)]
struct Step {
    window: &'static str,
    grip: Grip,
    to: To,
    release: bool,
}

const PEOPLE: &str = crate::ui::people::WINDOW;
const CHAT: &str = "conversations";
const START: u64 = 480;
const EACH: u64 = 40;

fn step(window: &'static str, grip: Grip, to: To) -> Step {
    Step {
        window,
        grip,
        to,
        release: true,
    }
}

fn held(s: Step) -> Step {
    Step { release: false, ..s }
}

fn steps() -> &'static [Step] {
    static STEPS: std::sync::OnceLock<Vec<Step>> = std::sync::OnceLock::new();
    STEPS.get_or_init(|| {
        if std::env::var("AURORA_DEMO").as_deref() != Ok("1") {
            return Vec::new();
        }
        let people_left = step(PEOPLE, Grip::Title, To::Left(0.5));
        let chat_below = step(CHAT, Grip::Title, To::Left(0.92));
        match std::env::var("AURORA_DEMO_DOCK").as_deref() {
            Ok("left") => vec![people_left],
            Ok("right") => vec![step(PEOPLE, Grip::Title, To::Right(0.5))],
            Ok("guide") => vec![held(people_left)],
            Ok("two") => vec![people_left, chat_below],
            Ok("guide-two") => vec![people_left, held(chat_below)],
            Ok("undock") => vec![people_left, step(PEOPLE, Grip::Title, To::By(Vec2::new(500.0, 120.0)))],
            Ok("width") => vec![people_left, step(PEOPLE, Grip::Inner, To::By(Vec2::new(120.0, 0.0)))],
            Ok("split") => vec![people_left, chat_below, step(PEOPLE, Grip::Bottom, To::By(Vec2::new(0.0, -150.0)))],
            Ok("right-narrow") => vec![
                step(PEOPLE, Grip::Title, To::Right(0.5)),
                step(PEOPLE, Grip::Inner, To::By(Vec2::new(150.0, 0.0))),
            ],
            Ok("right-two") => vec![step(PEOPLE, Grip::Title, To::Right(0.5)), step(CHAT, Grip::Title, To::Right(0.92))],
            _ => Vec::new(),
        }
    })
}

/// Where the gesture under way was pressed, and where it goes.
static PRESS: Mutex<Option<(Pos2, Pos2)>> = Mutex::new(None);

impl App {
    pub(super) fn dock_demo_input(&mut self, raw: &mut egui::RawInput) {
        let steps = steps();
        if steps.is_empty() {
            return;
        }
        // the two windows the gestures move, open before the first
        if self.frame_count == START - 100 {
            self.panels.people = true;
            self.panels.chat = true;
        }
        if self.frame_count < START {
            return;
        }
        let index = ((self.frame_count - START) / EACH) as usize;
        let Some(step) = steps.get(index) else { return };
        let at = (self.frame_count - START) % EACH;
        let ctx = self.egui_ctx.clone();
        let mut press = PRESS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if at == 0 {
            let Some(rect) = ctx.memory(|m| m.area_rect(egui::Id::unique(step.window))) else {
                log::warn!("dock demo: {} is not shown", step.window);
                *press = None;
                return;
            };
            let screen = ctx.content_rect();
            let from = match step.grip {
                // past the title's text, before the buttons
                Grip::Title => Pos2::new(rect.left() + (rect.width() * 0.45).min(170.0), rect.top() + 14.0),
                Grip::Inner if rect.center().x < screen.center().x => Pos2::new(rect.right() - 1.0, rect.center().y),
                Grip::Inner => Pos2::new(rect.left() + 1.0, rect.center().y),
                Grip::Bottom => Pos2::new(rect.center().x, rect.bottom() - 1.0),
            };
            let to = match step.to {
                To::Left(share) => Pos2::new(screen.left() + 4.0, screen.top() + screen.height() * share),
                To::Right(share) => Pos2::new(screen.right() - 4.0, screen.top() + screen.height() * share),
                To::By(by) => from + by,
            };
            log::info!("dock demo: step {index}, {} from {from:?} to {to:?}", step.window);
            *press = Some((from, to));
        }
        let Some((from, to)) = *press else { return };
        let button = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        raw.focused = true;
        match at {
            0 => raw.events.push(egui::Event::PointerMoved(from)),
            1 => raw.events.push(button(from, true)),
            2..=13 => raw.events.push(egui::Event::PointerMoved(from.lerp(to, (at - 1) as f32 / 12.0))),
            20 if step.release => {
                raw.events.push(button(to, false));
                let room = ctx.memory(|m| m.area_rect(egui::Id::unique(step.window)));
                log::info!("dock demo: step {index} dropped, {} at {room:?}", step.window);
            }
            _ => raw.events.push(egui::Event::PointerMoved(to)),
        }
    }
}
