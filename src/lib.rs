// Copyright (c) 2026 onyks
// SPDX-License-Identifier: MIT
//! A canvas for node graphs that pans and zooms, built on [`egui::Scene`].
//!
//! It depends only on egui. It was written for the desktop app of
//! [OpSecMap](https://github.com/onyks-os/OpSecMap), and is usable by any
//! egui program that draws nodes and edges.
//!
//! What it adds to `Scene`:
//!
//! * a toolbar to zoom out, zoom in, go back to 100 % and fit the content,
//!   reachable with Tab like any other button, and the keys `-`, `+` and `0`
//!   for its first three buttons, unless a text field has the keyboard;
//! * [`Canvas::show_rect`], which glides to a node, for example a search
//!   result;
//! * view changes that glide instead of jumping, unless the user turned
//!   animations off (`Style::animation_time` set to zero);
//! * a dotted background that moves with the content, so panning is visible
//!   even over empty space;
//! * fitting the content when asked, never zooming in past 100 % to do so, and
//!   keeping it fitted when the canvas gets another size, unless the user moved
//!   or zoomed the view;
//! * [`Motion`], which makes nodes glide to their new place when the layout
//!   changes, and fade in when they are new;
//! * [`edge`], which draws a curved edge with an arrowhead from one node to
//!   another, dashed when it goes back up;
//! * [`text`] and [`wrapped_text`], which draw text that stays sharp at every
//!   zoom.
//!
//! Inside, the content is drawn in *scene units*: one unit is one point at
//! 100 % zoom. Dragging the background pans; Ctrl with the scroll wheel, or a
//! pinch on a touchpad, zooms around the pointer; the scroll wheel alone pans.
//!
//! # Example
//!
//! Two nodes that glide when they move. Keep the [`Canvas`] and the
//! [`Motion`] between frames, in the app's state:
//!
//! ```
//! use std::collections::HashMap;
//!
//! use egui::{pos2, vec2, Rect};
//! use egui_rflow::{bounds, Canvas, Motion};
//!
//! struct Graph {
//!     canvas: Canvas,
//!     motion: Motion<&'static str>,
//! }
//!
//! impl Graph {
//!     fn ui(&mut self, ui: &mut egui::Ui) {
//!         // Where each node belongs, in scene units, from any layout.
//!         let places = HashMap::from([
//!             ("a", Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 40.0))),
//!             ("b", Rect::from_min_size(pos2(0.0, 120.0), vec2(120.0, 40.0))),
//!         ]);
//!         let motion = &mut self.motion;
//!         self.canvas.show(ui, bounds(vec2(120.0, 160.0)), |ui| {
//!             let now = ui.input(|input| input.time);
//!             let animate = ui.style().animation_time > 0.0;
//!             let (drawn, moving) = motion.update(&places, now, animate);
//!             if moving {
//!                 ui.ctx().request_repaint();
//!             }
//!             for (name, node) in drawn {
//!                 let mut painter = ui.painter().clone();
//!                 painter.multiply_opacity(node.opacity);
//!                 painter.rect_filled(node.rect, 6.0, ui.visuals().widgets.inactive.bg_fill);
//!                 egui_rflow::text(
//!                     &painter,
//!                     node.rect.center(),
//!                     egui::Align2::CENTER_CENTER,
//!                     name,
//!                     egui::FontId::proportional(13.0),
//!                     ui.visuals().text_color(),
//!                 );
//!                 // Sense clicks on node.rect…
//!             }
//!         });
//!     }
//! }
//!
//! # let mut graph = Graph { canvas: Canvas::default(), motion: Motion::default() };
//! # let mut output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| graph.ui(ui));
//! # output.textures_delta.clear();
//! ```

use std::collections::HashMap;
use std::hash::Hash;

use egui::{
    emath::TSTransform,
    epaint::{CubicBezierShape, TextShape},
    text::LayoutJob,
    vec2, Align, Align2, Color32, FontId, Key, Layout, Painter, Pos2, Rangef, Rect, Response,
    Shape, Stroke, Ui, Vec2,
};

/// How far the view zooms out and in.
pub const ZOOM: Rangef = Rangef { min: 0.2, max: 2.5 };
/// Seconds a view change takes.
const GLIDE: f32 = 0.3;
/// Each zoom button press multiplies or divides the zoom by this.
const STEP: f32 = 1.25;
/// Room kept around the content when it is fitted, in scene units.
const MARGIN: f32 = 32.0;
/// Distance between the dots of the background, in scene units.
const DOT_SPACING: f32 = 24.0;
/// Past this many dots the spacing doubles, so zooming far out stays fast.
const MAX_DOTS: f32 = 6_000.0;

/// A view change in progress: from one view to another, started at a time.
#[derive(Debug, Clone, Copy)]
struct Glide {
    from: Rect,
    to: Rect,
    start: f64,
}

/// The canvas's state, kept between frames.
#[derive(Debug)]
pub struct Canvas {
    /// The part of the scene in view, as `egui::Scene` keeps it.
    view: Rect,
    /// The screen rectangle the canvas had in the last frame.
    screen: Rect,
    /// The content's bounds in the last frame, in scene units.
    content: Rect,
    glide: Option<Glide>,
    /// Fit the content in the next frame, at once.
    fit_next: bool,
    /// Whether `-`, `+` and `0` zoom.
    keys: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas {
            view: Rect::NOTHING,
            screen: Rect::NOTHING,
            content: Rect::NOTHING,
            glide: None,
            fit_next: true,
            keys: true,
        }
    }
}

/// The zoom at which `view` fills `screen`: 1.0 is 100 %.
fn zoom_of(view: Rect, screen: Rect) -> f32 {
    (screen.size() / view.size()).min_elem()
}

/// The view that shows `content` whole and centered on `screen`, at 100 %
/// or less.
#[must_use]
pub fn fitted(content: Rect, screen: Rect) -> Rect {
    let content = content.expand(MARGIN);
    let zoom = ZOOM.clamp(zoom_of(content, screen).min(1.0));
    Rect::from_center_size(content.center(), screen.size() / zoom)
}

/// The view around the same center as `view`, at `zoom`, within [`ZOOM`].
#[must_use]
pub fn zoomed(view: Rect, screen: Rect, zoom: f32) -> Rect {
    Rect::from_center_size(view.center(), screen.size() / ZOOM.clamp(zoom))
}

/// The view that shows `rect` at the center of `screen`: `view` moved, or
/// zoomed out too if `rect` does not fit in it with a margin.
#[must_use]
pub fn shown(view: Rect, rect: Rect, screen: Rect) -> Rect {
    let moved = view.translate(rect.center() - view.center());
    if moved.contains_rect(rect.expand(MARGIN)) {
        moved
    } else {
        fitted(rect, screen)
    }
}

/// Eases a glide out: fast at first, slow at the end. `t` goes from 0 to 1.
fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn lerp(from: Rect, to: Rect, t: f32) -> Rect {
    Rect::from_min_max(from.min.lerp(to.min, t), from.max.lerp(to.max, t))
}

impl Canvas {
    /// Turns the zoom keys `-`, `+` and `0` on or off; they are on by
    /// default. Turn them off if the app uses those keys for something else.
    #[must_use]
    pub fn with_keys(mut self, on: bool) -> Self {
        self.keys = on;
        self
    }

    /// Glides to show `rect`, in scene units, at the center of the screen:
    /// at the same zoom if it fits there with a margin, or zoomed out until
    /// it does.
    pub fn show_rect(&mut self, ui: &Ui, rect: Rect) {
        let to = shown(self.target(), rect, self.screen);
        self.go_to(ui, to);
    }

    /// Fits the content in the next frame, without gliding: for a map that
    /// was just opened.
    pub fn fit_at_once(&mut self) {
        self.fit_next = true;
        self.glide = None;
    }

    /// Where `point`, in scene units, was on the screen in the last frame,
    /// computed as `egui::Scene` does: the view scaled to fit the screen and
    /// centered on it.
    #[must_use]
    pub fn to_screen(&self, point: Pos2) -> Pos2 {
        let zoom = ZOOM.clamp(zoom_of(self.view, self.screen));
        self.screen.center() + (point - self.view.center()) * zoom
    }

    /// Glides to show the whole content.
    pub fn fit(&mut self, ui: &Ui) {
        self.go_to(ui, fitted(self.content, self.screen));
    }

    /// Whether the view is the one that [`fit`](Self::fit) leads to.
    fn is_fitted(&self) -> bool {
        let fit = fitted(self.content, self.screen);
        let moved = (self.view.center() - fit.center()).length();
        let zoom = zoom_of(self.view, self.screen) / zoom_of(fit, self.screen);
        self.glide.is_none() && moved < 0.5 && (zoom - 1.0).abs() < 1e-3
    }

    /// The current zoom; 1.0 is 100 %.
    #[must_use]
    pub fn zoom(&self) -> f32 {
        let zoom = zoom_of(self.view, self.screen);
        if zoom.is_finite() {
            zoom
        } else {
            1.0
        }
    }

    /// Where the view is going: the end of a glide, or the view itself.
    fn target(&self) -> Rect {
        self.glide.map_or(self.view, |glide| glide.to)
    }

    /// Starts gliding to `to`, or jumps there if animations are off.
    fn go_to(&mut self, ui: &Ui, to: Rect) {
        if ui.style().animation_time <= 0.0 {
            self.view = to;
            self.glide = None;
        } else {
            self.glide = Some(Glide {
                from: self.view,
                to,
                start: ui.input(|input| input.time),
            });
        }
    }

    /// Moves a glide in progress one frame on.
    fn advance(&mut self, ui: &Ui) {
        let Some(glide) = self.glide else {
            return;
        };
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a fraction of a 0.3 s glide"
        )]
        let t = ((ui.input(|input| input.time) - glide.start) as f32 / GLIDE).clamp(0.0, 1.0);
        self.view = lerp(glide.from, glide.to, ease_out(t));
        if t < 1.0 {
            ui.ctx().request_repaint();
        } else {
            self.glide = None;
        }
    }

    /// The zoom key pressed this frame, if the keys are on and no text
    /// field has the keyboard: -1 out, 0 back to 100 %, 1 in.
    fn zoom_key(&self, ui: &Ui) -> Option<i8> {
        if !self.keys || ui.ctx().text_edit_focused() {
            return None;
        }
        let none = egui::Modifiers::NONE;
        ui.input_mut(|input| {
            if input.consume_key(none, Key::Minus) {
                Some(-1)
            } else if input.consume_key(none, Key::Num0) {
                Some(0)
            } else if input.consume_key(none, Key::Plus) || input.consume_key(none, Key::Equals) {
                Some(1)
            } else {
                None
            }
        })
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let key = self.zoom_key(ui);
        let hint = |text: &str, key: &str| {
            if self.keys {
                format!("{text} ({key})")
            } else {
                text.to_string()
            }
        };
        let (out_hint, reset_hint, in_hint) = (
            hint("Zoom out", "-"),
            hint("Back to 100 %", "0"),
            hint("Zoom in", "+"),
        );
        ui.horizontal(|ui| {
            let zoom = self.zoom();
            let (can_out, can_in) = (zoom > ZOOM.min + 1e-3, zoom < ZOOM.max - 1e-3);
            if ui
                .add_enabled(can_out, egui::Button::new("−"))
                .on_hover_text(out_hint)
                .clicked()
                || (key == Some(-1) && can_out)
            {
                self.go_to(ui, zoomed(self.target(), self.screen, zoom / STEP));
            }
            if ui
                .button(format!("{:.0} %", zoom * 100.0))
                .on_hover_text(reset_hint)
                .clicked()
                || key == Some(0)
            {
                self.go_to(ui, zoomed(self.target(), self.screen, 1.0));
            }
            if ui
                .add_enabled(can_in, egui::Button::new("+"))
                .on_hover_text(in_hint)
                .clicked()
                || (key == Some(1) && can_in)
            {
                self.go_to(ui, zoomed(self.target(), self.screen, zoom * STEP));
            }
            if ui
                .button("⛶ Fit")
                .on_hover_text("Show the whole map")
                .clicked()
            {
                self.go_to(ui, fitted(self.content, self.screen));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.weak("Drag to move · Ctrl+scroll or pinch to zoom");
            });
        });
    }

    /// Shows the toolbar, then the canvas in the rest of `ui`, and calls
    /// `add_contents` to draw inside it in scene units. `content` is the
    /// rectangle the content covers, used to fit it in view.
    ///
    /// The returned response is the background's: it is clicked or dragged
    /// when no node is.
    pub fn show<R>(
        &mut self,
        ui: &mut Ui,
        content: Rect,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> (Response, R) {
        let grew = content != self.content && self.content.is_positive();
        let whole = self.is_fitted();
        self.content = content;
        self.toolbar(ui);
        let before = self.screen.size();
        self.screen = Rect::from_min_size(ui.cursor().min, ui.available_size_before_wrap());
        if self.fit_next && self.screen.is_positive() {
            self.view = fitted(content, self.screen);
            self.fit_next = false;
        } else if whole && !grew && self.screen.size() != before {
            // Content shown whole stays so in a space of another size.
            self.view = fitted(content, self.screen);
        } else if grew && !self.target().contains_rect(content) {
            // New content landed out of view: glide out until it shows.
            self.go_to(ui, fitted(content, self.screen));
        }
        self.advance(ui);

        let shown = egui::Scene::new()
            .zoom_range(ZOOM)
            .show(ui, &mut self.view, |ui| {
                dots(ui);
                add_contents(ui)
            });
        if shown.response.changed() {
            // The user took over: their pan or zoom wins over a glide.
            self.glide = None;
        }
        (shown.response, shown.inner)
    }
}

/// The four points of the curve from `from` to `to`: from the bottom of
/// `from` to the top of `to`, or, with `back` for an edge that goes back up
/// such as one that closes a cycle, from the top of `from` to the bottom of
/// `to`.
#[must_use]
pub fn curve(from: Rect, to: Rect, back: bool) -> [Pos2; 4] {
    let (start, end) = if back {
        (from.center_top(), to.center_bottom())
    } else {
        (from.center_bottom(), to.center_top())
    };
    let bend = vec2(0.0, (end.y - start.y) / 2.0);
    [start, start + bend, end - bend, end]
}

/// The curves of an edge that goes around other nodes: from `from`, through
/// each rectangle of `through` in order, to `to`. It crosses those rectangles
/// straight up or down, along their middle, and bends only between them; with
/// `through` empty it is the one [`curve`].
#[must_use]
pub fn path(from: Rect, through: &[Rect], to: Rect, back: bool) -> Vec<[Pos2; 4]> {
    let mut curves = Vec::with_capacity(2 * through.len() + 1);
    let mut last = from;
    for &rect in through {
        let bent = curve(last, rect, back);
        let (start, end) = if back {
            (rect.center_bottom(), rect.center_top())
        } else {
            (rect.center_top(), rect.center_bottom())
        };
        curves.push(bent);
        curves.push([start, start.lerp(end, 0.25), start.lerp(end, 0.75), end]);
        last = rect;
    }
    curves.push(curve(last, to, back));
    curves
}

/// Draws the edge from `from` to `to` with [`curve`], and an arrowhead at
/// `to`. An edge that goes `back` up is dashed, so it reads differently
/// without color.
pub fn edge(painter: &Painter, from: Rect, to: Rect, back: bool, stroke: Stroke) {
    edge_through(painter, from, &[], to, back, stroke);
}

/// Like [`edge`], along the [`path`] through the rectangles of `through`:
/// places the layout keeps free, so the edge does not run behind a node it
/// has nothing to do with.
pub fn edge_through(
    painter: &Painter,
    from: Rect,
    through: &[Rect],
    to: Rect,
    back: bool,
    stroke: Stroke,
) {
    let curves = path(from, through, to, back);
    let tip = curves.last().map_or(to.center_top(), |curve| curve[3]);
    // One line, so that dashes run on and the joints of a see-through color
    // do not show.
    let mut points: Vec<Pos2> = Vec::new();
    for curve in curves {
        let bezier =
            CubicBezierShape::from_points_stroke(curve, false, Color32::TRANSPARENT, stroke);
        points.extend(bezier.flatten(Some(0.05)));
    }
    points.dedup();
    if back {
        painter.extend(Shape::dashed_line(&points, stroke, 6.0, 4.0));
    } else {
        painter.add(Shape::line(points, stroke));
    }
    // The arrowhead points along the end of the curve: down, or up.
    let behind = if back { 9.0 } else { -9.0 };
    painter.add(Shape::convex_polygon(
        vec![tip, tip + vec2(-5.0, behind), tip + vec2(5.0, behind)],
        stroke.color,
        Stroke::NONE,
    ));
}

/// Draws `text` at `pos`, in scene units, sharp at every zoom, and returns
/// the rectangle it covers. The arguments are those of [`Painter::text`].
///
/// egui draws a scene's letters for 100 % zoom and then stretches or shrinks
/// their picture, which blurs them. This draws them at the size they have on
/// the screen. Outside a scene it looks like [`Painter::text`].
pub fn text(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) -> Rect {
    wrapped_text(painter, pos, anchor, text, font, color, f32::INFINITY, 1)
}

/// Like [`text`], on at most `rows` rows of `width` scene units each. Text
/// that does not fit ends with "…".
///
/// The rows break at the same words at every zoom.
#[allow(
    clippy::too_many_arguments,
    reason = "the arguments of `Painter::text`, and the space to fill"
)]
pub fn wrapped_text(
    painter: &Painter,
    pos: Pos2,
    anchor: Align2,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
    width: f32,
    rows: usize,
) -> Rect {
    let zoom = painter
        .ctx()
        .layer_transform_to_global(painter.layer_id())
        .map_or(1.0, |to_global| to_global.scaling);
    let mut text = text.into();
    if width.is_finite() {
        // Break the rows at 100 %: letters are rounded to whole pixels, so
        // breaking them at each zoom would make words jump between rows.
        let mut job = LayoutJob::simple(text, font.clone(), color, width);
        job.wrap.max_rows = rows;
        job.wrap.break_anywhere = rows == 1;
        let broken: Vec<String> = painter
            .layout_job(job)
            .rows
            .iter()
            .map(|row| row.text().trim_end().to_string())
            .collect();
        text = broken.join("\n");
    }
    let font = FontId::new(font.size * zoom, font.family);
    let mut job = LayoutJob::simple(text, font, color, f32::INFINITY);
    job.halign = anchor.x();
    let mut shape = TextShape::new(Pos2::ZERO, painter.layout_job(job), color);
    // The scene will scale it by `zoom`, back to the size it was drawn at.
    shape.transform(TSTransform::from_scaling(1.0 / zoom));
    let rect = anchor.anchor_size(pos, shape.galley.size());
    shape.pos = rect.min - shape.galley.rect.min.to_vec2();
    painter.add(shape);
    rect
}

/// Paints the dotted background over the part of the scene in view.
fn dots(ui: &Ui) {
    let visible = ui.clip_rect();
    if !visible.is_positive() {
        return;
    }
    let mut spacing = DOT_SPACING;
    while (visible.width() / spacing) * (visible.height() / spacing) > MAX_DOTS {
        spacing *= 2.0;
    }
    let color = ui.visuals().weak_text_color().gamma_multiply(0.35);
    let first = Pos2::new(
        (visible.min.x / spacing).floor() * spacing,
        (visible.min.y / spacing).floor() * spacing,
    );
    let mut shapes = Vec::new();
    let mut y = first.y;
    while y <= visible.max.y {
        let mut x = first.x;
        while x <= visible.max.x {
            shapes.push(Shape::circle_filled(Pos2::new(x, y), 1.0, color));
            x += spacing;
        }
        y += spacing;
    }
    ui.painter().extend(shapes);
}

/// One node's movement: from where it was drawn to where it belongs now.
#[derive(Debug, Clone, Copy)]
struct Moving {
    from: Rect,
    to: Rect,
    start: f64,
    /// A node that just appeared fades in instead of moving.
    new: bool,
}

/// Where each node is drawn, gliding to its new place when the layout
/// changes, and fading in when it is new.
///
/// The caller gives the place each node belongs in this frame, by any key;
/// [`Motion::update`] returns where to draw it and how opaque. A node that
/// is gone is forgotten at once.
#[derive(Debug)]
pub struct Motion<K> {
    nodes: HashMap<K, Moving>,
}

impl<K> Default for Motion<K> {
    fn default() -> Self {
        Motion {
            nodes: HashMap::new(),
        }
    }
}

/// Where to draw a node in this frame, and its opacity from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawn {
    /// Where the node is this frame, in scene units.
    pub rect: Rect,
    /// From 0, invisible, to 1, opaque; below 1 only while it fades in.
    pub opacity: f32,
}

impl<K: Hash + Eq + Clone> Motion<K> {
    /// Forgets every node: the next update places them all at once, as for
    /// a map that was just opened.
    pub fn reset(&mut self) {
        self.nodes.clear();
    }

    /// Where to draw each node of `targets` at time `now`, in seconds.
    /// With `animate` off, every node is at its place at once. `moving` is
    /// true while any node is still on its way, to ask for another frame.
    pub fn update(
        &mut self,
        targets: &HashMap<K, Rect>,
        now: f64,
        animate: bool,
    ) -> (HashMap<K, Drawn>, bool) {
        let first = self.nodes.is_empty();
        self.nodes.retain(|key, _| targets.contains_key(key));
        let mut frames = HashMap::with_capacity(targets.len());
        let mut moving = false;
        for (key, &target) in targets {
            let entry = self.nodes.entry(key.clone()).or_insert(Moving {
                from: target,
                to: target,
                start: now,
                new: !first,
            });
            if entry.to != target {
                let (current, _) = entry.at(now);
                *entry = Moving {
                    from: current,
                    to: target,
                    start: now,
                    new: false,
                };
            }
            if !animate {
                entry.from = target;
                entry.new = false;
            }
            let (rect, t) = entry.at(now);
            moving |= t < 1.0 && (entry.new || entry.from != entry.to);
            let opacity = if entry.new { t } else { 1.0 };
            frames.insert(key.clone(), Drawn { rect, opacity });
        }
        (frames, moving)
    }
}

impl Moving {
    /// The rectangle at `now`, and how far along the movement is, 0 to 1.
    fn at(&self, now: f64) -> (Rect, f32) {
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a fraction of a 0.3 s glide"
        )]
        let t = ((now - self.start) as f32 / GLIDE).clamp(0.0, 1.0);
        let eased = ease_out(t);
        if self.new {
            // Grow from 85 % around the center while fading in.
            let scale = 0.85 + 0.15 * eased;
            (
                Rect::from_center_size(self.to.center(), self.to.size() * scale),
                t,
            )
        } else {
            (lerp(self.from, self.to, eased), t)
        }
    }
}

/// The rectangle from the origin to `size`: the bounds of content drawn from
/// the top-left corner of the scene.
#[must_use]
pub fn bounds(size: Vec2) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(size.x.max(1.0), size.y.max(1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(800.0, 600.0));

    #[test]
    fn a_small_map_is_fitted_at_100_percent() {
        let content = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0));
        let view = fitted(content, SCREEN);
        assert!((zoom_of(view, SCREEN) - 1.0).abs() < 1e-4);
        assert!(view.contains_rect(content));
        assert!((view.center() - content.center()).length() < 1e-3);
    }

    #[test]
    fn a_large_map_is_zoomed_out_to_fit() {
        let content = Rect::from_min_size(Pos2::ZERO, vec2(3_000.0, 400.0));
        let view = fitted(content, SCREEN);
        assert!(zoom_of(view, SCREEN) < 1.0);
        assert!(view.contains_rect(content.expand(MARGIN - 0.01)));
    }

    #[test]
    fn zoom_stays_in_range() {
        let view = zoomed(SCREEN, SCREEN, 100.0);
        assert!((zoom_of(view, SCREEN) - ZOOM.max).abs() < 1e-4);
        let view = zoomed(SCREEN, SCREEN, 0.001);
        assert!((zoom_of(view, SCREEN) - ZOOM.min).abs() < 1e-4);
        assert_eq!(view.center(), SCREEN.center());
    }

    #[test]
    fn a_glide_starts_fast_and_ends_where_it_was_going() {
        assert!(ease_out(0.0).abs() < f32::EPSILON);
        assert!((ease_out(1.0) - 1.0).abs() < f32::EPSILON);
        assert!(ease_out(0.5) > 0.5);
        let to = SCREEN.translate(vec2(100.0, 50.0));
        assert_eq!(lerp(SCREEN, to, 1.0), to);
    }

    fn targets(x: f32) -> HashMap<&'static str, Rect> {
        HashMap::from([(
            "a",
            Rect::from_min_size(Pos2::new(x, 0.0), vec2(10.0, 10.0)),
        )])
    }

    #[test]
    fn the_first_layout_is_placed_at_once() {
        let mut motion = Motion::default();
        let (frames, moving) = motion.update(&targets(0.0), 0.0, true);
        assert!(!moving);
        assert_eq!(frames["a"].rect, targets(0.0)["a"]);
        assert!((frames["a"].opacity - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_node_glides_to_its_new_place() {
        let mut motion = Motion::default();
        motion.update(&targets(0.0), 0.0, true);
        let (frames, moving) = motion.update(&targets(100.0), 1.0, true);
        assert!(moving);
        assert!(frames["a"].rect.min.x.abs() < 1e-3, "starts where it was");
        let (frames, _) = motion.update(&targets(100.0), 1.0 + f64::from(GLIDE) / 2.0, true);
        let x = frames["a"].rect.min.x;
        assert!(x > 50.0 && x < 100.0, "past halfway, eased: {x}");
        let (frames, moving) = motion.update(&targets(100.0), 2.0, true);
        assert!(!moving);
        assert!((frames["a"].rect.min.x - 100.0).abs() < 1e-3);
    }

    #[test]
    fn a_new_node_fades_in_and_a_gone_one_is_forgotten() {
        let mut motion = Motion::default();
        motion.update(&targets(0.0), 0.0, true);
        let mut more = targets(0.0);
        more.insert(
            "b",
            Rect::from_min_size(Pos2::new(50.0, 0.0), vec2(10.0, 10.0)),
        );
        let (frames, moving) = motion.update(&more, 1.0, true);
        assert!(moving);
        assert!(frames["b"].opacity < 0.01);
        assert!(frames["b"].rect.width() < 10.0);
        let (frames, _) = motion.update(&more, 2.0, true);
        assert!((frames["b"].opacity - 1.0).abs() < f32::EPSILON);
        let (frames, _) = motion.update(&targets(0.0), 3.0, true);
        assert!(!frames.contains_key("b"));
        assert_eq!(motion.nodes.len(), 1);
    }

    #[test]
    fn without_animations_everything_is_in_place_at_once() {
        let mut motion = Motion::default();
        motion.update(&targets(0.0), 0.0, false);
        let mut more = targets(100.0);
        more.insert(
            "b",
            Rect::from_min_size(Pos2::new(50.0, 0.0), vec2(10.0, 10.0)),
        );
        let (frames, moving) = motion.update(&more, 0.1, false);
        assert!(!moving);
        assert_eq!(frames["a"].rect, more["a"]);
        assert!((frames["b"].opacity - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn show_rect_moves_to_a_rect_that_fits_and_zooms_out_for_one_that_does_not() {
        let small = Rect::from_min_size(Pos2::new(2_000.0, 900.0), vec2(100.0, 40.0));
        let view = shown(SCREEN, small, SCREEN);
        assert_eq!(view.size(), SCREEN.size(), "same zoom");
        assert_eq!(view.center(), small.center());

        let large = Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(3_000.0, 100.0));
        let view = shown(SCREEN, large, SCREEN);
        assert!(zoom_of(view, SCREEN) < 1.0);
        assert!(view.contains_rect(large));
    }

    #[test]
    fn edges_go_down_and_back_edges_go_up() {
        let top = Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(100.0, 40.0));
        let bottom = Rect::from_min_size(Pos2::new(0.0, 100.0), vec2(100.0, 40.0));
        let [start, _, _, end] = curve(top, bottom, false);
        assert_eq!((start, end), (top.center_bottom(), bottom.center_top()));
        let [start, _, _, end] = curve(bottom, top, true);
        assert_eq!((start, end), (bottom.center_top(), top.center_bottom()));
    }

    fn press(context: &egui::Context, canvas: &mut Canvas, key: Option<Key>) {
        let events = key
            .map(|key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .into_iter()
            .collect();
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        };
        let mut output = context.run_ui(input, |ui| {
            let _ = canvas.show(ui, bounds(vec2(300.0, 200.0)), |_| ());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn plus_minus_and_zero_zoom_unless_turned_off() {
        let context = egui::Context::default();
        context.all_styles_mut(|style| style.animation_time = 0.0);
        let mut canvas = Canvas::default();
        press(&context, &mut canvas, None);
        press(&context, &mut canvas, Some(Key::Plus));
        assert!((canvas.zoom() - STEP).abs() < 1e-3, "{}", canvas.zoom());
        press(&context, &mut canvas, Some(Key::Num0));
        assert!((canvas.zoom() - 1.0).abs() < 1e-3);
        press(&context, &mut canvas, Some(Key::Minus));
        assert!((canvas.zoom() - 1.0 / STEP).abs() < 1e-3);

        let mut canvas = Canvas::default().with_keys(false);
        press(&context, &mut canvas, None);
        press(&context, &mut canvas, Some(Key::Plus));
        assert!((canvas.zoom() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_path_crosses_each_rectangle_along_its_middle() {
        let node = |x: f32, y: f32| Rect::from_center_size(Pos2::new(x, y), vec2(100.0, 40.0));
        let (from, to) = (node(0.0, 0.0), node(0.0, 300.0));
        let gap = Rect::from_center_size(Pos2::new(120.0, 150.0), vec2(0.0, 40.0));
        assert_eq!(path(from, &[], to, false), [curve(from, to, false)]);
        for (curves, first, last) in [
            (
                path(from, &[gap], to, false),
                from.center_bottom(),
                to.center_top(),
            ),
            (
                path(to, &[gap], from, true),
                to.center_top(),
                from.center_bottom(),
            ),
        ] {
            assert_eq!(curves.len(), 3);
            assert_eq!((curves[0][0], curves[2][3]), (first, last));
            for pair in curves.windows(2) {
                assert_eq!(pair[0][3], pair[1][0], "no gap between curves");
            }
            assert!(
                curves[1].iter().all(|p| (p.x - 120.0).abs() < 0.01),
                "straight inside"
            );
        }
    }

    /// Draws on a canvas at `zoom` and returns the text shapes on the screen.
    fn drawn_at(zoom: f32, draw: impl Fn(&Painter)) -> Vec<TextShape> {
        let context = egui::Context::default();
        let mut canvas = Canvas {
            view: Rect::from_min_size(Pos2::ZERO, SCREEN.size()),
            screen: SCREEN,
            fit_next: false,
            ..Canvas::default()
        };
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(SCREEN),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                canvas.view = zoomed(canvas.view, canvas.screen, zoom);
                let _ = canvas.show(ui, bounds(vec2(300.0, 200.0)), |ui| draw(ui.painter()));
            });
            output.textures_delta.clear();
            shapes = output.shapes;
        }
        shapes
            .into_iter()
            .filter_map(|clipped| match clipped.shape {
                Shape::Text(text) if text.galley.text().starts_with("Sign") => Some(text),
                _ => None,
            })
            .collect()
    }

    /// How many screen pixels each pixel of the letters' picture covers:
    /// 1 when the text is sharp.
    fn stretch(shape: &TextShape) -> f32 {
        let mesh = &shape.galley.rows[0].visuals.mesh;
        let (first, last) = (mesh.vertices[0], mesh.vertices[3]);
        (last.pos.y - first.pos.y) / (last.uv.y - first.uv.y)
    }

    const FONT: FontId = FontId::proportional(11.0);
    const LONG: &str = "Sign in with password and SMS code";

    #[test]
    fn text_is_sharp_at_every_zoom() {
        for zoom in [0.4, 0.88, 1.0, 1.25, 2.5] {
            let shapes = drawn_at(zoom, |painter| {
                text(
                    painter,
                    Pos2::new(50.0, 50.0),
                    Align2::CENTER_CENTER,
                    LONG,
                    FONT,
                    Color32::RED,
                );
            });
            assert_eq!(shapes.len(), 1);
            let stretch = stretch(&shapes[0]);
            assert!((stretch - 1.0).abs() < 0.01, "{zoom}: {stretch}");
        }
        // What egui does by itself, so the check above means something.
        let shapes = drawn_at(2.0, |painter| {
            painter.text(
                Pos2::new(50.0, 50.0),
                Align2::CENTER_CENTER,
                LONG,
                FONT,
                Color32::RED,
            );
        });
        assert!((stretch(&shapes[0]) - 2.0).abs() < 0.01);
    }

    #[test]
    fn text_covers_the_same_place_at_every_zoom() {
        let center = Pos2::new(50.0, 50.0);
        for zoom in [0.4, 1.0, 2.5] {
            drawn_at(zoom, |painter| {
                let rect = text(
                    painter,
                    center,
                    Align2::CENTER_CENTER,
                    LONG,
                    FONT,
                    Color32::RED,
                );
                assert!((rect.center() - center).length() < 0.01);
                let one = painter.layout_no_wrap(LONG.to_string(), FONT, Color32::RED);
                let ratio = rect.width() / one.size().x;
                assert!((ratio - 1.0).abs() < 0.1, "{zoom}: {ratio}");
            });
        }
    }

    #[test]
    fn wrapped_text_breaks_at_the_same_words_at_every_zoom() {
        let rows = |zoom: f32, width: f32, rows: usize| {
            let shapes = drawn_at(zoom, |painter| {
                wrapped_text(
                    painter,
                    Pos2::new(90.0, 50.0),
                    Align2::CENTER_CENTER,
                    LONG,
                    FONT,
                    Color32::RED,
                    width,
                    rows,
                );
            });
            let rows: Vec<String> = shapes[0].galley.rows.iter().map(|r| r.text()).collect();
            rows
        };
        for zoom in [0.3, 0.88, 1.0, 1.7, 2.5] {
            assert_eq!(
                rows(zoom, 130.0, 2),
                ["Sign in with password and", "SMS code"]
            );
            let cut = rows(zoom, 60.0, 1);
            assert_eq!(cut.len(), 1);
            assert!(
                cut[0].starts_with("Sign") && cut[0].ends_with('…'),
                "{cut:?}"
            );
        }
    }

    #[test]
    fn the_canvas_runs_without_a_window() {
        let context = egui::Context::default();
        let mut canvas = Canvas::default();
        for _ in 0..2 {
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                let (_, drawn) = canvas.show(ui, bounds(vec2(300.0, 200.0)), |_| 7);
                assert_eq!(drawn, 7);
            });
            output.textures_delta.clear();
        }
        assert!(!canvas.fit_next);
        assert!((canvas.zoom() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn whole_content_fits_a_space_of_another_size_and_a_moved_view_stays() {
        let context = egui::Context::default();
        let mut canvas = Canvas::default();
        let wide = bounds(vec2(2000.0, 400.0));
        let zoom_at = |canvas: &mut Canvas, width: f32| {
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 800.0))),
                    ..Default::default()
                };
                let mut output = context.run_ui(input, |ui| {
                    let _ = canvas.show(ui, wide, |_| ());
                });
                output.textures_delta.clear();
            }
            canvas.zoom()
        };
        let narrow = zoom_at(&mut canvas, 600.0);
        assert!(zoom_at(&mut canvas, 1200.0) > narrow * 1.8, "larger");
        assert!((zoom_at(&mut canvas, 600.0) - narrow).abs() < 1e-3, "back");

        canvas.view = zoomed(canvas.view, canvas.screen, 1.5);
        assert!((zoom_at(&mut canvas, 1200.0) - 1.5).abs() < 0.01, "kept");
    }
}
