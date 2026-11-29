//! Pointer gesture math shared by the WinUI outline canvas and the Rust
//! renderer. C# sends a drag delta; the result is applied to live controls.
//! Modeled on Rusty-Watch's `rw_frame_geometry`.

use serde::{Deserialize, Serialize};

fn default_handle() -> String { "move".to_owned() }
fn default_grid() -> i32 { 8 }
fn default_canvas_w() -> i32 { 320 }
fn default_canvas_h() -> i32 { 480 }
fn default_min_size() -> u32 { 8 }
fn default_snap() -> bool { true }
fn default_text_size() -> u32 { 20 }

#[derive(Debug, Clone, Deserialize)]
pub struct GeometryInput {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub dx: i32,
    pub dy: i32,
    #[serde(default = "default_handle")]
    pub handle: String,
    #[serde(default = "default_grid")]
    pub grid: i32,
    #[serde(default = "default_canvas_w")]
    pub canvas_w: i32,
    #[serde(default = "default_canvas_h")]
    pub canvas_h: i32,
    #[serde(default = "default_min_size")]
    pub min_w: u32,
    #[serde(default = "default_min_size")]
    pub min_h: u32,
    #[serde(default = "default_snap")]
    pub snap: bool,
    /// Font size before the drag; scaled with width when `auto_scale` is on.
    #[serde(default = "default_text_size")]
    pub text_size: u32,
    #[serde(default)]
    pub auto_scale: bool,
    /// Canvas edges/centres plus other widgets' edges/centres.
    #[serde(default)]
    pub align_x: Vec<i32>,
    #[serde(default)]
    pub align_y: Vec<i32>,
    /// Editor resize clamps the box to the canvas. Movement stays unrestricted.
    #[serde(default)]
    pub clamp_to_canvas: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeometryOutput {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub text_size: u32,
    pub guide_x: Option<i32>,
    pub guide_y: Option<i32>,
}

const SNAP_DISTANCE: i32 = 5;

fn grid_snap(value: i32, grid: i32) -> i32 {
    if grid <= 1 { return value; }
    ((value as f32 / grid as f32).round() * grid as f32) as i32
}

/// Alignment wins over the grid - a 16 px grid would otherwise kill the
/// small threshold needed to hit another widget's centre.
fn resolve_axis(
    position: i32,
    edges: &[i32],
    candidates: &[i32],
    snap: bool,
    grid: i32,
) -> (i32, Option<i32>) {
    for &candidate in candidates {
        for &edge in edges {
            let delta = candidate - edge;
            if delta.abs() <= SNAP_DISTANCE {
                // Widgets may sit partly outside the canvas; no clamping here.
                return (position + delta, Some(candidate));
            }
        }
    }
    if snap {
        (grid_snap(position, grid), None)
    } else {
        (position, None)
    }
}

pub fn frame_geometry(input: &GeometryInput) -> GeometryOutput {
    let min_w = input.min_w.max(1) as i32;
    let min_h = input.min_h.max(1) as i32;

    let mut x = input.x;
    let mut y = input.y;
    let mut w = input.w as i32;
    let mut h = input.h as i32;
    let mut guide_x = None;
    let mut guide_y = None;

    let west = input.handle.contains('w');
    let east = input.handle.contains('e');
    let north = input.handle.contains('n');
    let south = input.handle.contains('s');

    if input.handle == "move" || input.handle.is_empty() {
        // No clamping: a widget may be moved fully outside the visible panel.
        x += input.dx;
        y += input.dy;
        let (aligned_x, line_x) = resolve_axis(
            x, &[x, x + w / 2, x + w], &input.align_x, input.snap, input.grid,
        );
        x = aligned_x;
        guide_x = line_x;
        let (aligned_y, line_y) = resolve_axis(
            y, &[y, y + h / 2, y + h], &input.align_y, input.snap, input.grid,
        );
        y = aligned_y;
        guide_y = line_y;
    } else {
        // Corner resize: the opposite edge stays fixed, minimum size only.
        // Only the axes named by the handle may change: "e"/"w" touch width,
        // "n"/"s" touch height. Corners touch both.
        if west {
            let right = x + w;
            x = (x + input.dx).min(right - min_w);
            if input.snap { x = grid_snap(x, input.grid); }
            w = (right - x).max(min_w);
        } else if east {
            w = (w + input.dx).max(min_w);
            let edge = x + w;
            let (aligned, line) = resolve_axis(
                edge, &[edge], &input.align_x, input.snap, input.grid,
            );
            guide_x = line;
            if line.is_some() { w = (aligned - x).max(min_w); }
        }

        if north {
            let bottom = y + h;
            y = (y + input.dy).min(bottom - min_h);
            if input.snap { y = grid_snap(y, input.grid); }
            h = (bottom - y).max(min_h);
        } else if south {
            h = (h + input.dy).max(min_h);
            let edge = y + h;
            let (aligned, line) = resolve_axis(
                edge, &[edge], &input.align_y, input.snap, input.grid,
            );
            guide_y = line;
            if line.is_some() { h = (aligned - y).max(min_h); }
        }
    }

    if input.clamp_to_canvas {
        let canvas_w = input.canvas_w.max(1);
        let canvas_h = input.canvas_h.max(1);
        w = w.clamp(1, canvas_w);
        h = h.clamp(1, canvas_h);
        x = x.clamp(0, canvas_w - w);
        y = y.clamp(0, canvas_h - h);
    }

    let start_w = input.w.max(1) as i64;
    let text_size = if input.auto_scale && start_w > 0 {
        (((input.text_size as i64 * w as i64 + start_w / 2) / start_w)
            .clamp(8, 160)) as u32
    } else {
        input.text_size.clamp(8, 160)
    };

    GeometryOutput {
        x, y,
        w: w as u32,
        h: h as u32,
        text_size,
        guide_x,
        guide_y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(handle: &str, x: i32, y: i32, w: u32, h: u32, dx: i32, dy: i32) -> GeometryInput {
        GeometryInput {
            x, y, w, h, dx, dy,
            handle: handle.to_owned(),
            grid: 8,
            canvas_w: 320,
            canvas_h: 480,
            min_w: 8,
            min_h: 8,
            snap: true,
            text_size: 20,
            auto_scale: false,
            align_x: vec![0, 160, 320],
            align_y: vec![0, 240, 480],
            clamp_to_canvas: false,
        }
    }

    #[test]
    fn move_allows_outside_canvas() {
        let mut geometry = input("move", 300, 470, 40, 40, 50, 50);
        geometry.snap = false;
        geometry.align_x.clear();
        geometry.align_y.clear();
        let result = frame_geometry(&geometry);
        assert_eq!(result.x, 350);
        assert_eq!(result.y, 520);
    }

    #[test]
    fn resize_southeast_respects_minimum() {
        let result = frame_geometry(&input("se", 20, 20, 100, 100, -500, -500));
        assert_eq!(result.w, 8);
        assert_eq!(result.h, 8);
    }

    #[test]
    fn alignment_guide_wins_over_grid() {
        let result = frame_geometry(&input("move", 20, 100, 100, 50, -18, 0));
        assert_eq!(result.x, 0);
        assert!(result.guide_x.is_some());
    }

    #[test]
    fn widget_centre_and_edge_alignment_reports_a_guide() {
        // Another widget has its centre at 150 and its right edge at 320.
        let mut geometry = input("move", 20, 100, 100, 50, 78, 0);
        geometry.align_x = vec![150, 320];
        geometry.align_y.clear();
        geometry.snap = false;
        let result = frame_geometry(&geometry);
        assert_eq!(result.x + result.w as i32 / 2, 150);
        assert_eq!(result.guide_x, Some(150));

        let mut edge = input("move", 250, 100, 100, 50, -28, 0);
        edge.align_x = vec![150, 320];
        edge.align_y.clear();
        edge.snap = false;
        let result = frame_geometry(&edge);
        assert_eq!(result.x + result.w as i32, 320);
        assert_eq!(result.guide_x, Some(320));
    }

    #[test]
    fn grid_snap_applies_without_alignment() {
        let result = frame_geometry(&input("move", 50, 150, 100, 50, 3, 3));
        assert_eq!(result.x, 56);
        assert_eq!(result.y, 152);
    }

    #[test]
    fn edge_handles_change_only_their_axis() {
        let mut east = input("e", 20, 20, 100, 100, 30, 25);
        east.snap = false;
        east.align_x.clear();
        east.align_y.clear();
        let result = frame_geometry(&east);
        assert_eq!(result.w, 130);
        assert_eq!(result.h, 100);
        assert_eq!(result.x, 20);
        assert_eq!(result.y, 20);

        let mut south = input("s", 20, 20, 100, 100, 25, 30);
        south.snap = false;
        south.align_x.clear();
        south.align_y.clear();
        let result = frame_geometry(&south);
        assert_eq!(result.w, 100);
        assert_eq!(result.h, 130);
        assert_eq!(result.x, 20);
        assert_eq!(result.y, 20);
    }

    #[test]
    fn clamp_to_canvas_keeps_box_inside_the_screen() {
        let mut geometry = input("se", 300, 450, 100, 100, 500, 500);
        geometry.snap = false;
        geometry.align_x.clear();
        geometry.align_y.clear();
        geometry.clamp_to_canvas = true;
        let result = frame_geometry(&geometry);
        assert_eq!(result.w, 320);
        assert_eq!(result.h, 480);
        assert_eq!(result.x, 0);
        assert_eq!(result.y, 0);
    }

    #[test]
    fn auto_scale_scales_text_with_width() {
        let mut geometry = input("se", 20, 20, 100, 40, 100, 0);
        geometry.text_size = 20;
        geometry.auto_scale = true;
        geometry.align_x.clear();
        geometry.snap = false;
        let result = frame_geometry(&geometry);
        assert_eq!(result.w, 200);
        assert_eq!(result.text_size, 40);
    }
}
