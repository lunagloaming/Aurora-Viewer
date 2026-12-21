//! Edge docking (cv-feature-window-docking): a window dropped with the
//! pointer at the left or right edge of the viewer takes a fixed place
//! there, in the Aurora style: the bars' margin from the screen edge, from
//! the bars and from the next docked window, the windows' own glass.
//!
//! - **A column per edge.** The windows docked at one edge stand one above
//!   the other in its column, which shares one width: as tall as the room
//!   the bars leave (`layout::set_work_area`), it never covers the top bar,
//!   the bottom bar or a side toolbar. Its inner edge resizes the column;
//!   the margin between two windows moves the boundary between them.
//! - **Collapsed windows** stay docked as their title bar; the others share
//!   the rest. A closed window keeps its place for the next time it opens.
//! - **Undocking.** A docked window's title pulled `PULL` points away
//!   leaves the column, at the size it had before it docked, under the
//!   pointer.
//! - **Never mixed with the snap groups.** A window glued to another (a
//!   parked one too) is not offered a dock, and a docked window is never a
//!   snap target (`layout::gesture`). A window outside the viewer never
//!   docks; one torn off leaves its column first.
//! - **The rest of the interface makes room.** The work area and the room
//!   the windows move in leave the columns out (`reserve`), so free windows
//!   stay clear of them, and the world view is shifted to the room left
//!   (`lens_shift`, an off-axis projection in `camera::Camera::proj`): the
//!   world still draws behind the glass of the docked windows, and the
//!   middle of what is left shows what a viewer that size would show.
//!
//! Only resizable windows dock (not one sized by its content or kept at a
//! fixed shape). None of this comes from the reference viewers, which have
//! no edge docking: it is the user's own design (Companion's docking redone
//! the Aurora way).

use super::Windows;
use egui::{Id, Pos2, Rect, Vec2};
use std::collections::BTreeMap;

/// The room between a column and the screen edge, the bars and the window
/// next to it: the islands' margin.
pub(crate) const GAP: f32 = crate::ui::bars::islands::MARGIN;
/// How close to the viewer's left or right edge the pointer must be for a
/// drop to dock the window.
pub(crate) const ZONE: f32 = 16.0;
/// How far a docked window's title is pulled before it undocks.
pub(crate) const PULL: f32 = 12.0;
/// The widest a column gets, as a share of the room the bars leave.
const MOST_WIDTH: f32 = 0.4;
/// The height a collapsed window is given before it was seen collapsed:
/// a floater's title bar.
const COLLAPSED: f32 = super::TITLE_BAR_H;

/// One of the two edges a window docks to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Side {
    Left,
    Right,
}

/// A window of a column.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Entry {
    pub id: u64,
    /// Its share of the height the column's expanded windows divide.
    pub weight: f32,
    /// Where it stood before it docked: its size when it undocks.
    pub free: Rect,
}

/// The windows docked at one edge, top to bottom, and their width.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Column {
    pub width: f32,
    pub entries: Vec<Entry>,
}

/// What a frame knows of a window of a column that is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Member {
    pub id: u64,
    /// Collapsed to its title bar, of that height.
    pub collapsed: Option<f32>,
    pub min: Vec2,
}

/// What a floater tells of itself, each frame it is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Info {
    /// It may dock: resizable, in both directions.
    pub dockable: bool,
    pub min_size: Vec2,
}

/// A window pulled from its column this frame: where egui's drag must
/// start from (`egui::Area`: where the drag began plus the pointer's
/// travel) for the window to stand under the pointer at its free size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Undocked {
    pub id: u64,
    pub drag_start: Pos2,
    pub size: Vec2,
}

/// Where the window dragged would dock if dropped now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Target {
    pub side: Side,
    pub index: usize,
    /// Where it would land.
    pub rect: Rect,
}

/// The session's side of the docks.
#[derive(Clone, Debug, Default)]
pub(super) struct Live {
    /// The room the bars leave, as given this frame (before the columns are
    /// taken out of it).
    pub room: Option<Rect>,
    /// The viewer's screen.
    pub screen: Option<Rect>,
    /// The bars' islands drawn this frame (`layout::islands`).
    pub islands: Vec<Rect>,
    pub enabled: bool,
    /// Each open docked window's place this frame.
    pub rects: BTreeMap<u64, Rect>,
    /// The columns' outlines this frame (the room their windows take).
    pub columns: [Option<Rect>; 2],
    pub info: BTreeMap<u64, Info>,
    pub target: Option<Target>,
    pub undocked: Option<Undocked>,
    /// The lens shift drawn last frame, eased towards the room left.
    pub lens: f32,
    /// What the HUDs' area lost on the left and the right last frame, in
    /// points, eased like the lens (`hud_area`).
    pub hud: [f32; 2],
}

/// Both columns, kept with the layout (`ui_layout.ron`).
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Docks {
    #[serde(default)]
    pub left: Column,
    #[serde(default)]
    pub right: Column,
    #[serde(skip)]
    pub live: Live,
}

impl Docks {
    pub fn column(&self, side: Side) -> &Column {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn column_mut(&mut self, side: Side) -> &mut Column {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    /// The edge window `id` is docked at.
    pub fn side_of(&self, id: u64) -> Option<Side> {
        [Side::Left, Side::Right]
            .into_iter()
            .find(|side| self.column(*side).entries.iter().any(|e| e.id == id))
    }

    /// Window `id` leaves its column: its entry, with the size to give it
    /// back.
    pub fn remove(&mut self, id: u64) -> Option<Entry> {
        let side = self.side_of(id)?;
        let column = self.column_mut(side);
        let at = column.entries.iter().position(|e| e.id == id)?;
        let entry = column.entries.remove(at);
        self.live.rects.remove(&id);
        Some(entry)
    }

    /// Window `id`, standing at `free`, docks at `side`, `index`-th from
    /// the top of the windows there. The first one of a column sets its
    /// width from its own; the others take the average share.
    pub fn insert(&mut self, side: Side, index: usize, id: u64, free: Rect) {
        self.remove(id);
        let column = self.column_mut(side);
        if column.entries.is_empty() {
            column.width = free.width();
        }
        let weight = if column.entries.is_empty() {
            1.0
        } else {
            column.entries.iter().map(|e| e.weight).sum::<f32>() / column.entries.len() as f32
        };
        let index = index.min(column.entries.len());
        column.entries.insert(index, Entry { id, weight, free });
    }

    pub fn clear(&mut self) {
        self.left = Column::default();
        self.right = Column::default();
        self.live.rects.clear();
        self.live.columns = [None, None];
        self.live.target = None;
        self.live.undocked = None;
    }
}

/// The widest a column may be in `room`, given the least width of its
/// windows.
fn width_range(room: Rect, least: f32) -> (f32, f32) {
    let most = (room.width() * MOST_WIDTH).floor().max(least).min(room.width());
    (least.min(most), most)
}

/// Where a column across `left..right` may reach down to: the room the bars
/// leave stops at the top of the bottom bar, wherever it stands, but a
/// column clear of every island of the lower half of `screen` (`islands`,
/// as drawn this frame), by the gap at least, goes down to the screen's
/// bottom, less the gap. The
/// Legacy Viewer's full-width bars draw no island: the room then decides.
pub(super) fn floor(room: Rect, screen: Rect, left: f32, right: f32, islands: &[Rect]) -> f32 {
    if islands.is_empty() {
        return room.bottom();
    }
    islands
        .iter()
        // (one closer than the gap beside it counts as under it)
        .filter(|i| i.center().y >= screen.center().y && i.left() < right + GAP && i.right() > left - GAP)
        .map(|i| i.top() - GAP)
        .fold(screen.bottom() - GAP, f32::min)
        .max(room.bottom())
}

/// What a frame knows of the screen around the columns: the viewer's
/// screen and the bars' islands drawn on it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Around<'a> {
    pub screen: Option<Rect>,
    pub islands: &'a [Rect],
}

/// The places of the open windows of `column` at `side` of `room`, top to
/// bottom, and the column's outline; `None` when none of its windows is
/// open. `members` are the open ones. With `around`, the column reaches
/// down past the bottom of the room where no bar stands under it (`floor`).
pub(super) fn arrange(column: &Column, side: Side, room: Rect, members: &[Member], around: Around) -> Option<(Rect, Vec<(u64, Rect)>)> {
    let open: Vec<(Entry, Member)> = column
        .entries
        .iter()
        .filter_map(|e| members.iter().find(|m| m.id == e.id).map(|m| (*e, *m)))
        .collect();
    if open.is_empty() || !room.is_positive() {
        return None;
    }
    let least = open.iter().map(|(_, m)| m.min.x).fold(0.0, f32::max);
    let (low, high) = width_range(room, least);
    // whole points: egui draws a window on whole pixels, and a fraction left
    // here made the gaps 8 or 9 pixels wide
    let width = column.width.clamp(low, high).round();
    let (left, right) = match side {
        Side::Left => (room.left(), room.left() + width),
        Side::Right => (room.right() - width, room.right()),
    };
    let mut room = room;
    if let Some(screen) = around.screen {
        room.max.y = floor(room, screen, left, right, around.islands);
    }
    let heights = heights(&open, room.height());
    let last = open.len() - 1;
    let mut y = room.top();
    let mut rects = Vec::with_capacity(open.len());
    for (i, ((entry, _), height)) in open.iter().zip(heights).enumerate() {
        let bottom = if i == last { room.bottom() } else { (y + height).round() };
        rects.push((entry.id, Rect::from_min_max(Pos2::new(left, y), Pos2::new(right, bottom))));
        y = bottom + GAP;
    }
    let outline = Rect::from_min_max(Pos2::new(left, room.top()), Pos2::new(right, room.bottom()));
    Some((outline, rects))
}

/// The heights of the open windows of a column `total` high: the collapsed
/// ones their title bar, the expanded ones the rest less the gaps, by their
/// weights, each at least its least height while the room allows it.
fn heights(open: &[(Entry, Member)], total: f32) -> Vec<f32> {
    let gaps = GAP * (open.len().saturating_sub(1)) as f32;
    let titles: f32 = open.iter().filter_map(|(_, m)| m.collapsed).sum();
    let mut out: Vec<f32> = open.iter().map(|(_, m)| m.collapsed.unwrap_or(0.0)).collect();
    let expanded: Vec<usize> = (0..open.len()).filter(|i| open[*i].1.collapsed.is_none()).collect();
    let mut left = (total - gaps - titles).max(0.0);
    // the windows that would be under their least height take it, the
    // others divide what is left, until none is under
    let mut free = expanded.clone();
    loop {
        let weights: f32 = free.iter().map(|i| open[*i].0.weight.max(0.01)).sum();
        let short: Vec<usize> = free
            .iter()
            .copied()
            .filter(|i| left * open[*i].0.weight.max(0.01) / weights < open[*i].1.min.y)
            .collect();
        if short.is_empty() || short.len() == free.len() {
            for i in &free {
                out[*i] = if short.is_empty() {
                    left * open[*i].0.weight.max(0.01) / weights
                } else {
                    // not even room for their least heights: shared alike
                    left / free.len() as f32
                };
            }
            break;
        }
        for i in short {
            out[i] = open[i].1.min.y;
            left = (left - open[i].1.min.y).max(0.0);
            free.retain(|f| *f != i);
        }
    }
    out
}

/// `room` without what the open columns take, and the gap beside them.
pub(super) fn reserve(room: Rect, columns: [Option<Rect>; 2]) -> Rect {
    let mut room = room;
    if let Some(left) = columns[0] {
        room.min.x = room.min.x.max(left.right() + GAP);
    }
    if let Some(right) = columns[1] {
        room.max.x = room.max.x.min(right.left() - GAP);
    }
    if room.min.x > room.max.x {
        let middle = (room.min.x + room.max.x) / 2.0;
        room.min.x = middle;
        room.max.x = middle;
    }
    room
}

/// The edge `pointer` is at, within `ZONE` inside the viewer's `screen`.
pub(super) fn zone(screen: Rect, pointer: Pos2) -> Option<Side> {
    if !screen.contains(pointer) {
        return None;
    }
    if pointer.x <= screen.left() + ZONE {
        Some(Side::Left)
    } else if pointer.x >= screen.right() - ZONE {
        Some(Side::Right)
    } else {
        None
    }
}

/// Where a window dropped at height `y` goes among the windows of a column
/// placed at `rects` (top to bottom): before the first whose middle is
/// below the pointer.
pub(super) fn slot(rects: &[(u64, Rect)], y: f32) -> usize {
    rects.iter().take_while(|(_, r)| r.center().y <= y).count()
}

/// The column's width for its inner edge dragged to `inner`.
pub(super) fn width_for(side: Side, room: Rect, inner: f32) -> f32 {
    match side {
        Side::Left => inner - room.left(),
        Side::Right => room.right() - inner,
    }
}

/// The weights of the expanded windows `upper` and `lower`, one above the
/// other at `rects`, for the boundary between them moved so that the
/// upper one ends at `bottom`: the two keep the height they share, each at
/// least its least height.
pub(super) fn split(weights: (f32, f32), rects: (Rect, Rect), mins: (f32, f32), bottom: f32) -> (f32, f32) {
    let (upper, lower) = rects;
    let shared = upper.height() + lower.height();
    if shared <= 0.0 {
        return weights;
    }
    let high = (shared - mins.1).max(mins.0);
    let height = (bottom - upper.top()).clamp(mins.0.min(high), high);
    let total = weights.0 + weights.1;
    (total * height / shared, total * (shared - height) / shared)
}

/// Where a window docked at `docked` stands once its title, grabbed at
/// `pointer` after `travel`, pulls it out at its free `size`: its top where
/// the drag has it, the pointer as far into its title as it was, or as far
/// in proportion when the free window is too narrow for that.
pub(super) fn pulled(docked: Rect, size: Vec2, pointer: Pos2, travel: Vec2) -> Rect {
    let grab = (pointer.x - docked.left()).clamp(0.0, docked.width());
    let grab = if grab <= size.x - ZONE {
        grab
    } else {
        grab * size.x / docked.width().max(1.0)
    };
    Rect::from_min_size(Pos2::new(pointer.x - grab, docked.top() + travel.y), size)
}

/// The horizontal shift of the world view, in normalised device units of
/// the window `screen`, that centres the projection on `free`, the room
/// the columns leave: what a viewer as wide as that room would show.
pub(crate) fn shift_for(screen: Rect, free: Rect) -> f32 {
    if screen.width() <= 0.0 || !free.is_finite() {
        return 0.0;
    }
    (free.center().x - screen.center().x) * 2.0 / screen.width()
}

/// The clip-space matrix that shifts a projection by `shift` normalised
/// device units to the right (`shift_for`): an off-axis frustum, the same
/// field of view and scale, its centre moved. Identity at 0.
pub(crate) fn lens(shift: f32) -> glam::Mat4 {
    if shift == 0.0 || !shift.is_finite() {
        return glam::Mat4::IDENTITY;
    }
    // x' = x + shift * w: the point at the view's axis lands `shift` right
    glam::Mat4::from_cols(glam::Vec4::X, glam::Vec4::Y, glam::Vec4::Z, glam::Vec4::new(shift, 0.0, 0.0, 1.0))
}

/// What the columns take from each side of `screen` for the HUDs, in
/// points: up to the gap beside each open column (left, right), 0 where
/// none is open.
pub(super) fn hud_insets(screen: Rect, columns: [Option<Rect>; 2]) -> [f32; 2] {
    [
        columns[0].map_or(0.0, |c| (c.right() + GAP - screen.left()).max(0.0)),
        columns[1].map_or(0.0, |c| (screen.right() - (c.left() - GAP)).max(0.0)),
    ]
}

/// The HUDs' `area` (left, top, right, bottom window pixels) of a window
/// `width` pixels wide, without `insets` points (`hud_insets`) on its
/// sides, in whole pixels; as it is when too little would be left.
pub(super) fn narrow_hud_area(area: [f32; 4], width: f32, insets: [f32; 2], pixels_per_point: f32) -> [f32; 4] {
    let ppp = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let left = area[0].max((insets[0] * ppp).round());
    let right = area[2].min(width - (insets[1] * ppp).round());
    if !(left.is_finite() && right.is_finite()) || right - left < 1.0 {
        return area;
    }
    [left, area[1], right, area[3]]
}

/// How fast the view moves to its new centre: about a tenth of a second.
const LENS_RATE: f32 = 18.0;

/// `current` eased toward `target` over `dt` seconds.
fn ease(current: f32, target: f32, dt: f32) -> f32 {
    if (target - current).abs() < 1e-4 {
        return target;
    }
    current + (target - current) * (1.0 - (-LENS_RATE * dt.max(0.0)).exp())
}

impl Windows {
    /// The open windows of a column, as last shown.
    fn members(&self, column: &Column, since: u64) -> Vec<Member> {
        column
            .entries
            .iter()
            .filter_map(|e| {
                let shown = self.live.shown.get(&e.id).filter(|s| s.frame >= since)?;
                let min = self.docks.live.info.get(&e.id).map_or(Vec2::ZERO, |i| i.min_size);
                let collapsed = shown.minimized.then(|| {
                    if shown.rect.height() < COLLAPSED * 2.0 {
                        shown.rect.height()
                    } else {
                        COLLAPSED
                    }
                });
                Some(Member { id: e.id, collapsed, min })
            })
            .collect()
    }

    /// Lay the columns out in `room` (the bars' room), for the windows
    /// shown since frame `since`.
    pub(super) fn arrange_docks(&mut self, room: Rect, since: u64) {
        self.docks.live.room = Some(room);
        self.docks.live.rects.clear();
        let islands = self.docks.live.islands.clone();
        let around = Around {
            screen: self.docks.live.screen,
            islands: &islands,
        };
        for (i, side) in [Side::Left, Side::Right].into_iter().enumerate() {
            let column = self.docks.column(side).clone();
            let members = self.members(&column, since);
            let laid = arrange(&column, side, room, &members, around);
            self.docks.live.columns[i] = laid.as_ref().map(|(outline, _)| *outline);
            for (id, rect) in laid.map(|(_, rects)| rects).unwrap_or_default() {
                self.docks.live.rects.insert(id, rect);
            }
        }
    }

    /// The frames' windows shown since: those of the last frame, or of
    /// this one.
    pub(super) fn dock_since(&self) -> u64 {
        self.live.frame.saturating_sub(1)
    }

    /// Lay the columns out again in the room of this frame, after a
    /// gesture changed them.
    pub(super) fn rearrange_docks(&mut self) {
        if let Some(room) = self.docks.live.room {
            let since = self.dock_since();
            self.arrange_docks(room, since);
        }
    }

    /// Whether window `id` may dock: a floater that said so, glued to none.
    pub(super) fn may_dock(&self, id: u64) -> bool {
        self.docks.live.enabled
            && self.docks.live.info.get(&id).is_some_and(|i| i.dockable)
            && !self.links.iter().any(|(a, b)| *a == id || *b == id)
    }

    /// Where window `id` (of `size`) would dock with the pointer at
    /// `pointer`: the edge's column with it inserted, laid out.
    pub(super) fn dock_target(&self, id: u64, size: Vec2, pointer: Pos2) -> Option<Target> {
        let (screen, room) = (self.docks.live.screen?, self.docks.live.room?);
        let side = zone(screen, pointer)?;
        let mut column = self.docks.column(side).clone();
        column.entries.retain(|e| e.id != id);
        let since = self.dock_since();
        let mut members = self.members(&column, since);
        let around = Around {
            screen: Some(screen),
            islands: &self.docks.live.islands,
        };
        let placed: Vec<(u64, Rect)> = arrange(&column, side, room, &members, around).map(|(_, r)| r).unwrap_or_default();
        let index = slot(&placed, pointer.y);
        // the entries' index of the open window it goes before
        let at = placed
            .get(index)
            .and_then(|(before, _)| column.entries.iter().position(|e| e.id == *before))
            .unwrap_or(column.entries.len());
        let mut probe = Docks {
            left: Column::default(),
            right: column,
            live: Live::default(),
        };
        probe.insert(Side::Right, at, id, Rect::from_min_size(Pos2::ZERO, size));
        let min = self.docks.live.info.get(&id).map_or(Vec2::ZERO, |i| i.min_size);
        members.push(Member { id, collapsed: None, min });
        let (_, rects) = arrange(&probe.right, side, room, &members, around)?;
        let rect = rects.iter().find(|(r, _)| *r == id)?.1;
        Some(Target { side, index: at, rect })
    }

    /// The edges window `id` resizes while docked: its inner side, and the
    /// boundary with an expanded window above or below it in the column.
    pub(super) fn dock_sides(&self, id: u64) -> Option<[bool; 4]> {
        let side = self.docks.side_of(id)?;
        let rects: Vec<(u64, Rect)> = self.column_rects(side);
        let at = rects.iter().position(|(r, _)| *r == id)?;
        let expanded = |i: usize| rects.get(i).is_some_and(|(r, _)| !self.collapsed(*r));
        let me = expanded(at);
        let top = me && at > 0 && expanded(at - 1);
        let bottom = me && expanded(at + 1);
        Some(match side {
            Side::Left => [false, true, top, bottom],
            Side::Right => [true, false, top, bottom],
        })
    }

    fn collapsed(&self, id: u64) -> bool {
        self.live.shown.get(&id).is_some_and(|s| s.minimized)
    }

    /// The places of the open windows of a column this frame, top to
    /// bottom.
    fn column_rects(&self, side: Side) -> Vec<(u64, Rect)> {
        let column = self.docks.column(side);
        let mut rects: Vec<(u64, Rect)> = column
            .entries
            .iter()
            .filter_map(|e| self.docks.live.rects.get(&e.id).map(|r| (e.id, *r)))
            .collect();
        rects.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        rects
    }

    /// Docked window `id` resized by the pointer to `rect`: the column's
    /// width from its inner edge, the boundary with its neighbour from its
    /// top or bottom edge. Its place afterwards.
    pub(super) fn dock_resize(&mut self, id: u64, rect: Rect, edges: crate::ui::snap::Edges) -> Option<Rect> {
        let side = self.docks.side_of(id)?;
        let room = self.docks.live.room?;
        let current = *self.docks.live.rects.get(&id)?;
        let inner_moved = match side {
            Side::Left => edges.right,
            Side::Right => edges.left,
        };
        if inner_moved {
            let inner = match side {
                Side::Left => rect.right(),
                Side::Right => rect.left(),
            };
            self.docks.column_mut(side).width = width_for(side, room, inner);
        }
        let rects = self.column_rects(side);
        let at = rects.iter().position(|(r, _)| *r == id)?;
        let pair = if edges.top && at > 0 {
            Some((at - 1, at, rect.top() - GAP))
        } else if edges.bottom {
            Some((at, at + 1, rect.bottom()))
        } else {
            None
        };
        if let Some((upper, lower, bottom)) = pair
            && let (Some(&(up, up_rect)), Some(&(low, low_rect))) = (rects.get(upper), rects.get(lower))
        {
            let min = |id: u64| self.docks.live.info.get(&id).map_or(0.0, |i| i.min_size.y);
            let mins = (min(up), min(low));
            let column = self.docks.column_mut(side);
            let weight = |id: u64| column.entries.iter().find(|e| e.id == id).map_or(1.0, |e| e.weight);
            let (a, b) = split((weight(up), weight(low)), (up_rect, low_rect), mins, bottom);
            for entry in &mut column.entries {
                if entry.id == up {
                    entry.weight = a;
                } else if entry.id == low {
                    entry.weight = b;
                }
            }
        }
        self.rearrange_docks();
        // the column's width kept in its bounds for the next gesture too
        if let Some(outline) = self.docks.live.columns[side as usize] {
            self.docks.column_mut(side).width = outline.width();
        }
        Some(self.docks.live.rects.get(&id).copied().unwrap_or(current))
    }
}

// ---------------------------------------------------------------- hooks

fn windows<R>(ctx: &egui::Context, read: impl FnOnce(&mut Windows) -> R) -> R {
    super::windows(ctx, read)
}

/// The room the bars leave this frame, `area`, given to the windows: the
/// columns are laid out in it, and what they leave is returned.
pub(super) fn work_area(ctx: &egui::Context, area: Rect) -> Rect {
    let (screen, islands) = (ctx.content_rect(), super::islands(ctx));
    windows(ctx, |w| {
        w.docks.live.screen = Some(screen);
        w.docks.live.islands = islands;
        let since = w.live.frame;
        w.arrange_docks(area, since);
        reserve(area, w.docks.live.columns)
    })
}

/// The room the windows move in this frame, without the columns.
pub(super) fn move_area(ctx: &egui::Context, area: Rect) -> Rect {
    windows(ctx, |w| reserve(area, w.docks.live.columns))
}

/// The edges that stop the windows: those a column stands at do, so a free
/// window never slides over it.
pub(super) fn edges(ctx: &egui::Context, edges: super::Edges) -> super::Edges {
    windows(ctx, |w| super::Edges {
        left: edges.left || w.docks.live.columns[0].is_some(),
        right: edges.right || w.docks.live.columns[1].is_some(),
        ..edges
    })
}

fn enabled_id() -> Id {
    Id::unique("layout_dock_enabled")
}

/// Whether a drop at a screen edge docks a window, this frame (the user's
/// setting). A context without it docks nothing: the windows of the tests
/// and of the other tools drop as they always did.
pub(crate) fn set_enabled(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(enabled_id(), on));
}

/// The frame's gestures begin: the viewer's `screen`, and the setting.
pub(super) fn frame(ctx: &egui::Context, screen: Rect) {
    let enabled = ctx.data(|d| d.get_temp::<bool>(enabled_id())).unwrap_or(false);
    windows(ctx, |w| {
        w.docks.live.screen = Some(screen);
        w.docks.live.enabled = enabled;
        if !enabled {
            w.docks.live.target = None;
        }
    });
}

/// "Reset window positions and sizes": no window stays docked.
pub(super) fn reset_all(w: &mut Windows) {
    w.docks.clear();
}

/// What a docked window needs to be shown this frame (`Floater`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Placement {
    /// In its column at `rect`; `pinned`: its title is pulled, short of
    /// `PULL`, and it stays put.
    Docked { rect: Rect, pinned: bool, sides: [bool; 4] },
    /// Pulled out of its column this frame: back at its free size, egui's
    /// drag carrying it on from under the pointer.
    Pulled { size: Vec2 },
}

/// Window `id` is about to be shown: what it says of itself (`info`), and,
/// docked or just pulled out, how it is placed (`Placement::apply`).
pub(crate) fn place(ctx: &egui::Context, id: Id, info: Info) -> Option<Placement> {
    let key = id.value();
    let dragged = ctx.dragged_id() == Some(id.with("move"));
    let (placement, drag_start) = windows(ctx, |w| {
        w.docks.live.info.insert(key, info);
        if let Some(undocked) = w.docks.live.undocked.filter(|u| u.id == key) {
            w.docks.live.undocked = None;
            return (Some(Placement::Pulled { size: undocked.size }), Some(undocked.drag_start));
        }
        if !info.dockable {
            // (a window that changed kind keeps no place it cannot take)
            w.docks.remove(key);
            return (None, None);
        }
        let Some(rect) = w.docks.live.rects.get(&key).copied() else {
            return (None, None);
        };
        let sides = w.dock_sides(key).unwrap_or([false; 4]);
        let placement = Placement::Docked {
            rect,
            pinned: dragged,
            sides,
        };
        (Some(placement), None)
    });
    // (egui's memory is not borrowed twice: `windows` holds it)
    if let Some(start) = drag_start {
        ctx.data_mut(|d| d.insert_temp(drag_start_id(id), start));
    }
    placement
}

/// egui's own key for where a window's drag started (`egui::Area`: the
/// window stands at that point plus the pointer's travel while dragged).
/// A test (`a_docked_window_stays_put_until_pulled`) fails if egui renames
/// it.
fn drag_start_id(id: Id) -> Id {
    id.with("pivot_at_drag_start")
}

impl Placement {
    /// The window `id` set to its place (`place`).
    pub(crate) fn apply<'a>(self, ctx: &egui::Context, id: Id, window: egui::Window<'a>) -> egui::Window<'a> {
        match self {
            Self::Pulled { size } => window.fixed_size(size),
            Self::Docked { rect, pinned, .. } => {
                if pinned {
                    // egui puts a dragged window where the drag began plus
                    // the pointer's travel: that start is moved so it stays
                    let travel = ctx.input(|i| i.pointer.total_drag_delta()).unwrap_or_default();
                    ctx.data_mut(|d| d.insert_temp(drag_start_id(id), rect.min - travel));
                }
                // egui clips a window to the rect it is kept in: the room
                // the windows move in, which leaves the column out
                window
                    .fixed_size(rect.size())
                    .current_pos(rect.min)
                    .constrain_to(ctx.content_rect())
                    .constrain(false)
            }
        }
    }

    /// The sides its edges resize (left, right, top, bottom), docked.
    pub(crate) fn sides(self) -> Option<[bool; 4]> {
        match self {
            Self::Docked { sides, .. } => Some(sides),
            Self::Pulled { .. } => None,
        }
    }
}

/// Window `id` leaves the viewer (torn off, or its title bar's button): it
/// leaves its column first, and goes outside at the size it had before it
/// docked.
pub(crate) fn leaving(ctx: &egui::Context, id: Id) -> Option<Vec2> {
    windows(ctx, |w| w.docks.remove(id.value()).map(|e| e.free.size()))
}

/// The horizontal shift of the world view this frame (see `shift_for`),
/// eased: 0 with no docked window shown.
pub(crate) fn lens_shift(ctx: &egui::Context) -> f32 {
    let screen = ctx.content_rect();
    let dt = ctx.input(|i| i.stable_dt).min(0.1);
    let (eased, moving) = windows(ctx, |w| {
        let mut free = screen;
        if let Some(left) = w.docks.live.columns[0] {
            free.min.x = free.min.x.max(left.right());
        }
        if let Some(right) = w.docks.live.columns[1] {
            free.max.x = free.max.x.min(right.left());
        }
        let target = if free == screen { 0.0 } else { shift_for(screen, free) };
        let eased = ease(w.docks.live.lens, target, dt);
        w.docks.live.lens = eased;
        (eased, eased != target)
    });
    if moving {
        ctx.request_repaint();
    }
    eased
}

/// The HUDs' `area` (window pixels, `width` wide) without the room the
/// docked columns take, eased as they open and close: the HUDs lay out as
/// they do in a narrower window, corner ones at the free room's corners,
/// at the same size (their scale follows the height). As it is with no
/// docked window shown.
pub(crate) fn hud_area(ctx: &egui::Context, area: [f32; 4], width: f32) -> [f32; 4] {
    let screen = ctx.content_rect();
    let dt = ctx.input(|i| i.stable_dt).min(0.1);
    let ppp = ctx.pixels_per_point();
    let (insets, moving) = windows(ctx, |w| {
        let target = hud_insets(screen, w.docks.live.columns);
        let eased = [0, 1].map(|i| ease(w.docks.live.hud[i], target[i], dt));
        w.docks.live.hud = eased;
        (eased, eased != target)
    });
    if moving {
        ctx.request_repaint();
    }
    narrow_hud_area(area, width, insets, ppp)
}

#[cfg(test)]
#[path = "dock_tests.rs"]
mod tests;
