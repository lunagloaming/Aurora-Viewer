//! Tests of the edge docking (`dock`): the columns' geometry, and the
//! gestures on real floaters, driven by pointer events.

use super::super::{Edges, default_work_area, restore, set_move_area, set_window_edges, set_work_area, windows};
use super::*;
use crate::ui::snap;

fn room() -> Rect {
    Rect::from_min_max(Pos2::new(8.0, 52.0), Pos2::new(1592.0, 840.0))
}

fn entry(id: u64, weight: f32) -> Entry {
    Entry {
        id,
        weight,
        free: Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 200.0)),
    }
}

fn member(id: u64) -> Member {
    Member {
        id,
        collapsed: None,
        min: Vec2::new(220.0, 120.0),
    }
}

fn column(width: f32, entries: Vec<Entry>) -> Column {
    Column { width, entries }
}

#[test]
fn one_docked_window_is_as_tall_as_the_room_at_its_edge() {
    let c = column(300.0, vec![entry(1, 1.0)]);
    let (outline, rects) = arrange(&c, Side::Left, room(), &[member(1)], Around::default()).expect("open");
    assert_eq!(rects, vec![(1, Rect::from_min_max(Pos2::new(8.0, 52.0), Pos2::new(308.0, 840.0)))]);
    assert_eq!(outline, rects[0].1);
    let (_, rects) = arrange(&c, Side::Right, room(), &[member(1)], Around::default()).expect("open");
    assert_eq!(rects[0].1, Rect::from_min_max(Pos2::new(1292.0, 52.0), Pos2::new(1592.0, 840.0)));
}

#[test]
fn a_column_reaches_the_screen_bottom_where_no_bar_stands_under_it() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
    let chat = Rect::from_min_max(Pos2::new(8.0, 848.0), Pos2::new(450.0, 892.0));
    let dock = Rect::from_min_max(Pos2::new(460.0, 848.0), Pos2::new(1200.0, 892.0));
    let top = Rect::from_min_max(Pos2::new(8.0, 8.0), Pos2::new(1592.0, 44.0));
    let islands = [chat, dock, top];
    let around = Around {
        screen: Some(screen),
        islands: &islands,
    };
    let c = column(300.0, vec![entry(1, 1.0)]);
    // left: the chat bar is under it, it stops 8 above
    let (left, _) = arrange(&c, Side::Left, room(), &[member(1)], around).expect("open");
    assert_eq!(left.bottom(), 840.0);
    // right: nothing under it, down to 8 above the screen's bottom
    let (right, _) = arrange(&c, Side::Right, room(), &[member(1)], around).expect("open");
    assert_eq!(right.bottom(), 892.0);
    assert_eq!(right.top(), room().top());
    // wide enough to reach over the dock: above it again
    let wide = column(500.0, vec![entry(1, 1.0)]);
    let (right, _) = arrange(&wide, Side::Right, room(), &[member(1)], around).expect("open");
    assert_eq!(right.bottom(), 840.0);
    // closer to the dock than the gap: above it too
    assert_eq!(floor(room(), screen, 1204.0, 1592.0, &islands), 840.0);
    assert_eq!(floor(room(), screen, 1208.0, 1592.0, &islands), 892.0);
    // the Legacy Viewer's bars draw no island: the room decides
    assert_eq!(floor(room(), screen, 1200.0, 1592.0, &[]), room().bottom());
}

#[test]
fn a_column_with_no_open_window_takes_no_room() {
    let c = column(300.0, vec![entry(1, 1.0)]);
    assert!(arrange(&c, Side::Left, room(), &[member(2)], Around::default()).is_none());
    assert_eq!(reserve(room(), [None, None]), room());
}

#[test]
fn stacked_windows_share_the_height_by_weight_with_the_gap_between() {
    let c = column(300.0, vec![entry(1, 1.0), entry(2, 3.0)]);
    let (_, rects) = arrange(&c, Side::Left, room(), &[member(1), member(2)], Around::default()).expect("open");
    let (a, b) = (rects[0].1, rects[1].1);
    let shared = room().height() - GAP;
    assert!((a.height() - shared * 0.25).abs() < 0.01, "{a:?}");
    assert!((b.height() - shared * 0.75).abs() < 0.01, "{b:?}");
    assert_eq!(b.top() - a.bottom(), GAP);
    assert_eq!(a.top(), room().top());
    assert!((b.bottom() - room().bottom()).abs() < 0.01);
}

#[test]
fn a_closed_window_keeps_its_place_but_not_its_room() {
    let c = column(300.0, vec![entry(1, 1.0), entry(2, 1.0), entry(3, 1.0)]);
    let (_, rects) = arrange(&c, Side::Left, room(), &[member(1), member(3)], Around::default()).expect("open");
    assert_eq!(rects.iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![1, 3]);
    assert!((rects[0].1.height() - (room().height() - GAP) / 2.0).abs() < 0.01);
}

#[test]
fn a_collapsed_window_keeps_its_title_bar_and_the_others_take_the_rest() {
    let c = column(300.0, vec![entry(1, 1.0), entry(2, 1.0)]);
    let collapsed = Member {
        collapsed: Some(38.0),
        ..member(1)
    };
    let (_, rects) = arrange(&c, Side::Left, room(), &[collapsed, member(2)], Around::default()).expect("open");
    assert_eq!(rects[0].1.height(), 38.0);
    assert!((rects[1].1.height() - (room().height() - GAP - 38.0)).abs() < 0.01);
}

#[test]
fn a_window_keeps_its_least_height_when_the_room_allows() {
    let c = column(300.0, vec![entry(1, 0.05), entry(2, 1.0)]);
    let tall = Member {
        min: Vec2::new(220.0, 300.0),
        ..member(1)
    };
    let (_, rects) = arrange(&c, Side::Left, room(), &[tall, member(2)], Around::default()).expect("open");
    assert_eq!(rects[0].1.height(), 300.0);
    assert!((rects[1].1.height() - (room().height() - GAP - 300.0)).abs() < 0.01);
}

#[test]
fn the_width_stays_between_the_least_width_and_two_fifths_of_the_room() {
    let wide = column(5000.0, vec![entry(1, 1.0)]);
    let (outline, _) = arrange(&wide, Side::Left, room(), &[member(1)], Around::default()).expect("open");
    assert_eq!(outline.width(), (room().width() * 0.4).floor());
    let narrow = column(10.0, vec![entry(1, 1.0)]);
    let (outline, _) = arrange(&narrow, Side::Left, room(), &[member(1)], Around::default()).expect("open");
    assert_eq!(outline.width(), 220.0);
}

#[test]
fn the_room_left_leaves_out_the_columns_and_their_gap() {
    let left = Rect::from_min_max(Pos2::new(8.0, 52.0), Pos2::new(308.0, 840.0));
    let right = Rect::from_min_max(Pos2::new(1292.0, 52.0), Pos2::new(1592.0, 840.0));
    let left_over = reserve(room(), [Some(left), Some(right)]);
    assert_eq!(left_over, Rect::from_min_max(Pos2::new(316.0, 52.0), Pos2::new(1284.0, 840.0)));
}

#[test]
fn the_dock_zone_is_the_strip_inside_the_left_and_right_edges() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
    assert_eq!(zone(screen, Pos2::new(3.0, 400.0)), Some(Side::Left));
    assert_eq!(zone(screen, Pos2::new(16.0, 10.0)), Some(Side::Left));
    assert_eq!(zone(screen, Pos2::new(17.0, 400.0)), None);
    assert_eq!(zone(screen, Pos2::new(1590.0, 400.0)), Some(Side::Right));
    // past the edge is a tear-off, never a dock
    assert_eq!(zone(screen, Pos2::new(-2.0, 400.0)), None);
    assert_eq!(zone(screen, Pos2::new(800.0, 400.0)), None);
}

#[test]
fn a_drop_goes_before_the_first_window_whose_middle_is_below_the_pointer() {
    let rects = [
        (1, Rect::from_min_max(Pos2::new(8.0, 52.0), Pos2::new(308.0, 400.0))),
        (2, Rect::from_min_max(Pos2::new(8.0, 408.0), Pos2::new(308.0, 840.0))),
    ];
    assert_eq!(slot(&rects, 60.0), 0);
    assert_eq!(slot(&rects, 300.0), 1);
    assert_eq!(slot(&rects, 500.0), 1);
    assert_eq!(slot(&rects, 700.0), 2);
    assert_eq!(slot(&[], 700.0), 0);
}

#[test]
fn moving_the_boundary_keeps_the_shared_height_and_each_least_height() {
    let upper = Rect::from_min_max(Pos2::new(8.0, 52.0), Pos2::new(308.0, 442.0));
    let lower = Rect::from_min_max(Pos2::new(8.0, 450.0), Pos2::new(308.0, 840.0));
    let (a, b) = split((1.0, 1.0), (upper, lower), (120.0, 120.0), 242.0);
    assert!((a - 2.0 * 190.0 / 780.0).abs() < 1e-4, "{a}");
    assert!((a + b - 2.0).abs() < 1e-4);
    // dragged past what the lower one needs: it keeps its least height
    let (a, b) = split((1.0, 1.0), (upper, lower), (120.0, 120.0), 830.0);
    assert!((b * 780.0 / 2.0 - 120.0).abs() < 0.01, "{b}");
    assert!((a + b - 2.0).abs() < 1e-4);
}

#[test]
fn the_inner_edge_sets_the_width_from_the_screen_side() {
    assert_eq!(width_for(Side::Left, room(), 400.0), 392.0);
    assert_eq!(width_for(Side::Right, room(), 1200.0), 392.0);
}

#[test]
fn the_view_shifts_to_the_middle_of_the_room_left() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
    let free = Rect::from_min_max(Pos2::new(400.0, 0.0), Pos2::new(1600.0, 900.0));
    assert!((shift_for(screen, free) - 0.25).abs() < 1e-6);
    assert_eq!(shift_for(screen, screen), 0.0);
    let right = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1200.0, 900.0));
    assert!((shift_for(screen, right) + 0.25).abs() < 1e-6);
}

#[test]
fn the_lens_moves_the_view_without_changing_its_scale() {
    let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 16.0 / 9.0, 0.1);
    let shifted = lens(0.25) * proj;
    let ndc = |m: glam::Mat4, p: glam::Vec3| {
        let c = m * p.extend(1.0);
        c.truncate() / c.w
    };
    // on the axis: a quarter of the screen's half width to the right
    let axis = ndc(shifted, glam::Vec3::new(0.0, 0.0, -10.0));
    assert!((axis.x - 0.25).abs() < 1e-6 && axis.y.abs() < 1e-6);
    // the same point off the axis is as far from it as before, depth kept
    let p = glam::Vec3::new(1.5, -0.7, -6.0);
    let (a, b) = (ndc(proj, p), ndc(shifted, p));
    assert!((b.x - a.x - 0.25).abs() < 1e-6);
    assert!((b.y - a.y).abs() < 1e-6 && (b.z - a.z).abs() < 1e-6);
    assert_eq!(lens(0.0), glam::Mat4::IDENTITY);
}

#[test]
fn a_pulled_window_stands_under_the_pointer_at_its_free_size() {
    let docked = Rect::from_min_max(Pos2::new(8.0, 52.0), Pos2::new(408.0, 840.0));
    let rect = pulled(docked, Vec2::new(300.0, 200.0), Pos2::new(108.0, 80.0), Vec2::new(14.0, 3.0));
    assert_eq!(rect, Rect::from_min_size(Pos2::new(8.0, 55.0), Vec2::new(300.0, 200.0)));
    // grabbed past where the free window ends: as far in proportion
    let rect = pulled(docked, Vec2::new(200.0, 200.0), Pos2::new(408.0, 80.0), Vec2::new(14.0, 0.0));
    assert_eq!(rect.left(), 208.0);
    assert!(rect.x_range().contains(408.0));
}

#[test]
fn the_first_window_sets_the_width_and_the_next_take_the_average_share() {
    let mut docks = Docks::default();
    docks.insert(Side::Left, 0, 1, Rect::from_min_size(Pos2::ZERO, Vec2::new(350.0, 200.0)));
    assert_eq!(docks.left.width, 350.0);
    docks.left.entries[0].weight = 3.0;
    docks.insert(Side::Left, 0, 2, Rect::from_min_size(Pos2::ZERO, Vec2::new(500.0, 200.0)));
    assert_eq!(docks.left.width, 350.0);
    assert_eq!(
        docks.left.entries.iter().map(|e| (e.id, e.weight)).collect::<Vec<_>>(),
        vec![(2, 3.0), (1, 3.0)]
    );
    assert_eq!(docks.side_of(1), Some(Side::Left));
    // docked again elsewhere: it leaves its first column
    docks.insert(Side::Right, 5, 1, Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 200.0)));
    assert_eq!(docks.side_of(1), Some(Side::Right));
    assert_eq!(docks.left.entries.len(), 1);
    assert_eq!(docks.remove(1).map(|e| e.free.width()), Some(300.0));
    assert_eq!(docks.side_of(1), None);
}

#[test]
fn the_columns_are_kept_with_the_layout_without_the_session_state() {
    let mut docks = Docks::default();
    docks.insert(Side::Right, 0, 7, Rect::from_min_size(Pos2::new(5.0, 6.0), Vec2::new(320.0, 240.0)));
    docks.live.enabled = true;
    let text = ron::to_string(&docks).expect("serialize");
    let back: Docks = ron::from_str(&text).expect("deserialize");
    assert_eq!(back.right, docks.right);
    assert!(!back.live.enabled);
    // an older layout, without docks
    let old: Docks = ron::from_str("()").expect("empty");
    assert!(old.left.entries.is_empty() && old.right.entries.is_empty());
}

// ------------------------------------------------------------ gestures

const A: &str = "dock_a";
const B: &str = "dock_b";
const C: &str = "dock_c";

/// Three floaters, the bars' room of the default skin, the gestures of the
/// frame with docking on, driven by pointer events.
struct Session {
    ctx: egui::Context,
    frame: usize,
    screen: Vec2,
    alt: bool,
    enabled: bool,
    minimized_a: bool,
}

impl Session {
    fn new() -> Self {
        let mut s = Self {
            ctx: egui::Context::default(),
            frame: 0,
            screen: Vec2::new(1600.0, 900.0),
            alt: false,
            enabled: true,
            minimized_a: false,
        };
        s.idle(3);
        s
    }

    fn restart(&self) -> Session {
        let saved = ron::to_string(&self.ctx.memory(|m| m.clone())).expect("serialize");
        let mut next = Session {
            ctx: egui::Context::default(),
            frame: 0,
            screen: self.screen,
            alt: false,
            enabled: true,
            minimized_a: false,
        };
        restore(&next.ctx, &saved).expect("restore");
        next.idle(3);
        next
    }

    fn screen(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.screen)
    }

    fn room(&self) -> Rect {
        default_work_area(self.screen())
    }

    fn run(&mut self, mut events: Vec<egui::Event>) {
        self.frame += 1;
        let modifiers = egui::Modifiers {
            alt: self.alt,
            ..Default::default()
        };
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let palette = crate::theme::Theme::default().palette();
        let screen = self.screen();
        let input = egui::RawInput {
            screen_rect: Some(screen),
            time: Some(self.frame as f64 / 60.0),
            events,
            ..Default::default()
        };
        let (enabled, minimized_a) = (self.enabled, self.minimized_a);
        let output = self.ctx.run_ui(input, |ui| {
            let ctx = ui.ctx();
            set_work_area(ctx, default_work_area(screen));
            set_move_area(ctx, screen);
            set_window_edges(ctx, Edges::default());
            set_enabled(ctx, enabled);
            super::super::frame(ctx, &palette, true);
            ctx.data_mut(|d| d.insert_persisted(Id::unique((A, "minimized")), minimized_a));
            let floater = |id, pos| {
                crate::ui::widgets::Floater::new(id, "Window", pos, Vec2::new(300.0, 200.0))
                    .silent()
                    .show(ctx, &palette, &mut true, |ui| {
                        ui.label("content");
                    });
            };
            floater(A, Pos2::new(400.0, 200.0));
            floater(B, Pos2::new(800.0, 300.0));
            floater(C, Pos2::new(600.0, 500.0));
        });
        crate::ui::login::test_output(output);
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            self.run(Vec::new());
        }
    }

    fn rect(&self, id: &str) -> Rect {
        self.ctx.memory(|m| m.area_rect(Id::unique(id))).expect("the window was shown")
    }

    fn button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// The title bar of a floater, where it is dragged by.
    fn title(&self, id: &str) -> Pos2 {
        self.rect(id).min + Vec2::new(170.0, 16.0)
    }

    /// Press on `id`'s title and carry the pointer to `to`, held there.
    fn drag_title_to(&mut self, id: &str, to: Pos2) {
        let from = self.title(id);
        self.run(vec![egui::Event::PointerMoved(from), Self::button(from, true)]);
        for step in 1..=4 {
            self.run(vec![egui::Event::PointerMoved(from.lerp(to, step as f32 / 4.0))]);
        }
        self.idle(2);
    }

    fn release(&mut self, at: Pos2) {
        self.run(vec![Self::button(at, false)]);
        self.idle(3);
    }

    fn dock_at(&mut self, id: &str, pointer: Pos2) {
        self.drag_title_to(id, pointer);
        self.release(pointer);
    }

    fn side(&self, id: &str) -> Option<Side> {
        windows(&self.ctx, |w| w.docks.side_of(Id::unique(id).value()))
    }

    fn target(&self) -> Option<Target> {
        windows(&self.ctx, |w| w.docks.live.target)
    }
}

#[test]
fn a_window_dropped_with_the_pointer_at_the_left_edge_docks_there() {
    let mut s = Session::new();
    let free = s.rect(A);
    s.drag_title_to(A, Pos2::new(6.0, 400.0));
    let target = s.target().expect("a dock is offered");
    assert_eq!(target.side, Side::Left);
    s.release(Pos2::new(6.0, 400.0));
    assert_eq!(s.side(A), Some(Side::Left));
    let room = s.room();
    let docked = s.rect(A);
    assert_eq!(
        docked,
        Rect::from_min_max(room.min, Pos2::new(room.left() + free.width(), room.bottom()))
    );
    assert_eq!(docked, target.rect, "it lands where the guide showed");
    assert!(s.target().is_none());
}

#[test]
fn the_free_windows_keep_out_of_the_column() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(6.0, 400.0));
    let column = s.rect(A);
    let area = super::super::work_area(&s.ctx);
    assert_eq!(area.left(), column.right() + GAP);
    assert_eq!(super::super::move_area(&s.ctx).left(), column.right() + GAP);
    // B dragged far to the left stops beside it
    s.drag_title_to(B, Pos2::new(40.0, 400.0));
    s.release(Pos2::new(40.0, 400.0));
    assert_eq!(s.side(B), None);
    assert!(s.rect(B).left() >= column.right() + GAP - 0.5, "{:?}", s.rect(B));
}

#[test]
fn a_second_window_at_the_same_edge_goes_above_or_below_the_first() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(6.0, 400.0));
    s.dock_at(B, Pos2::new(6.0, 800.0));
    let (a, b) = (s.rect(A), s.rect(B));
    assert_eq!(s.side(B), Some(Side::Left));
    assert_eq!(b.top() - a.bottom(), GAP, "{a:?} {b:?}");
    assert_eq!(a.width(), b.width(), "one width for the column");
    assert_eq!(a.top(), s.room().top());
    assert!((b.bottom() - s.room().bottom()).abs() < 0.5);
    // a third dropped high goes on top
    s.dock_at(C, Pos2::new(6.0, 60.0));
    let c = s.rect(C);
    assert_eq!(c.top(), s.room().top());
    assert_eq!(s.rect(A).top() - c.bottom(), GAP);
}

#[test]
fn a_docked_window_stays_put_until_pulled() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(6.0, 400.0));
    let docked = s.rect(A);
    let from = s.title(A);
    s.drag_title_to(A, from + Vec2::new(8.0, 4.0));
    assert_eq!(s.rect(A), docked, "short of the pull it stays");
    s.release(from + Vec2::new(8.0, 4.0));
    assert_eq!(s.side(A), Some(Side::Left));
    assert_eq!(s.rect(A), docked);
}

#[test]
fn a_window_pulled_out_takes_back_its_free_size_under_the_pointer() {
    let mut s = Session::new();
    let free = s.rect(A);
    s.dock_at(A, Pos2::new(6.0, 400.0));
    let from = s.title(A);
    let to = from + Vec2::new(300.0, 100.0);
    s.drag_title_to(A, to);
    assert_eq!(s.side(A), None);
    let rect = s.rect(A);
    assert_eq!(rect.size(), free.size());
    assert!(rect.contains(to), "{rect:?} under {to:?}");
    s.release(to);
    assert_eq!(s.rect(A).size(), free.size());
    assert!(super::super::work_area(&s.ctx).left() < 20.0, "the column is gone");
}

#[test]
fn a_glued_window_is_not_offered_a_dock() {
    let mut s = Session::new();
    let a = s.rect(A);
    s.alt = true;
    s.drag_title_to(B, s.title(B) + (Pos2::new(a.right() + 6.0, a.top() + 5.0) - s.rect(B).min));
    s.release(s.title(B));
    s.alt = false;
    let link = snap::link(Id::unique(A).value(), Id::unique(B).value());
    assert!(windows(&s.ctx, |w| w.links.contains(&link)), "glued");
    s.drag_title_to(A, Pos2::new(6.0, 400.0));
    assert!(s.target().is_none());
    s.release(Pos2::new(6.0, 400.0));
    assert_eq!(s.side(A), None);
}

#[test]
fn a_docked_window_is_no_snap_target() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(6.0, 400.0));
    let a = s.rect(A);
    s.alt = true;
    let to = s.title(B) + (Pos2::new(a.right() + 12.0, a.top() + 40.0) - s.rect(B).min);
    s.drag_title_to(B, to);
    s.release(to);
    s.alt = false;
    let link = snap::link(Id::unique(A).value(), Id::unique(B).value());
    assert!(!windows(&s.ctx, |w| w.links.contains(&link)));
}

#[test]
fn the_inner_edge_resizes_the_column_and_the_gap_moves_the_boundary() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(6.0, 400.0));
    s.dock_at(B, Pos2::new(6.0, 800.0));
    let (a, b) = (s.rect(A), s.rect(B));
    // the inner edge, half way down A
    let edge = Pos2::new(a.right() - 1.0, a.center().y);
    s.run(vec![egui::Event::PointerMoved(edge), Session::button(edge, true)]);
    for step in 1..=4 {
        s.run(vec![egui::Event::PointerMoved(edge + Vec2::new(25.0 * step as f32, 0.0))]);
    }
    s.release(edge + Vec2::new(100.0, 0.0));
    assert!((s.rect(A).width() - (a.width() + 100.0)).abs() < 1.5, "{:?}", s.rect(A));
    assert_eq!(s.rect(A).width(), s.rect(B).width());
    // A's bottom edge, the boundary with B
    let a = s.rect(A);
    let edge = Pos2::new(a.center().x, a.bottom() - 1.0);
    s.run(vec![egui::Event::PointerMoved(edge), Session::button(edge, true)]);
    for step in 1..=4 {
        s.run(vec![egui::Event::PointerMoved(edge - Vec2::new(0.0, 25.0 * step as f32))]);
    }
    s.release(edge - Vec2::new(0.0, 100.0));
    let (a2, b2) = (s.rect(A), s.rect(B));
    assert!((a2.height() - (a.height() - 100.0)).abs() < 1.5, "{a2:?}");
    assert_eq!(b2.top() - a2.bottom(), GAP);
    assert!((b2.bottom() - b.bottom()).abs() < 0.5);
}

#[test]
fn a_collapsed_docked_window_gives_its_room_to_the_other() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(6.0, 400.0));
    s.dock_at(B, Pos2::new(6.0, 800.0));
    s.minimized_a = true;
    s.idle(4);
    let (a, b) = (s.rect(A), s.rect(B));
    assert_eq!(s.side(A), Some(Side::Left));
    assert!(a.height() < 50.0, "{a:?}");
    assert_eq!(b.top() - a.bottom(), GAP);
    assert!((b.bottom() - s.room().bottom()).abs() < 0.5);
}

#[test]
fn docked_windows_come_back_docked_after_a_restart() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(1594.0, 400.0));
    let docked = s.rect(A);
    assert_eq!(s.side(A), Some(Side::Right));
    let next = s.restart();
    assert_eq!(next.side(A), Some(Side::Right));
    assert_eq!(next.rect(A), docked);
}

#[test]
fn nothing_docks_with_the_setting_off() {
    let mut s = Session::new();
    s.enabled = false;
    s.drag_title_to(A, Pos2::new(6.0, 400.0));
    assert!(s.target().is_none());
    s.release(Pos2::new(6.0, 400.0));
    assert_eq!(s.side(A), None);
}

#[test]
fn the_reset_of_the_windows_undocks_them() {
    let mut s = Session::new();
    s.dock_at(A, Pos2::new(6.0, 400.0));
    super::super::reset_windows(&s.ctx);
    s.idle(3);
    assert_eq!(s.side(A), None);
}

#[test]
fn a_window_leaving_the_viewer_leaves_its_column_at_its_free_size() {
    let mut s = Session::new();
    let free = s.rect(A);
    s.dock_at(A, Pos2::new(6.0, 400.0));
    assert_eq!(leaving(&s.ctx, Id::unique(A)), Some(free.size()));
    assert_eq!(s.side(A), None);
    assert_eq!(leaving(&s.ctx, Id::unique(A)), None);
}

#[test]
fn the_huds_lose_each_open_column_and_its_gap() {
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0));
    let left = Rect::from_min_max(Pos2::new(8.0, 52.0), Pos2::new(528.0, 840.0));
    let right = Rect::from_min_max(Pos2::new(1072.0, 52.0), Pos2::new(1592.0, 840.0));
    assert_eq!(hud_insets(screen, [None, None]), [0.0, 0.0]);
    assert_eq!(hud_insets(screen, [Some(left), None]), [536.0, 0.0]);
    assert_eq!(hud_insets(screen, [None, Some(right)]), [0.0, 536.0]);
    assert_eq!(hud_insets(screen, [Some(left), Some(right)]), [536.0, 536.0]);
}

#[test]
fn a_narrowed_hud_area_keeps_its_height_in_whole_pixels() {
    let area = [0.0, 19.0, 1600.0, 900.0];
    // no column: as it is
    assert_eq!(narrow_hud_area(area, 1600.0, [0.0, 0.0], 1.0), area);
    assert_eq!(narrow_hud_area(area, 1600.0, [536.0, 0.0], 1.0), [536.0, 19.0, 1600.0, 900.0]);
    assert_eq!(narrow_hud_area(area, 1600.0, [0.0, 536.0], 1.0), [0.0, 19.0, 1064.0, 900.0]);
    // points to pixels, rounded (an easing inset is fractional)
    let hidpi = [0.0, 38.0, 3200.0, 1800.0];
    assert_eq!(narrow_hud_area(hidpi, 3200.0, [100.3, 0.0], 2.0), [201.0, 38.0, 3200.0, 1800.0]);
    // nothing left: as it is
    assert_eq!(narrow_hud_area(area, 1600.0, [900.0, 900.0], 1.0), area);
    // a bad scale counts as 1
    assert_eq!(narrow_hud_area(area, 1600.0, [10.0, 0.0], f32::NAN), [10.0, 19.0, 1600.0, 900.0]);
}
