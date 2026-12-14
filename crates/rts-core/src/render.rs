//! 320x480 RGB565 renderer. The exact bytes produced here are both the
//! editor preview (converted to BGRA) and the payload sent to the screen.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::SystemTime;

use ab_glyph::{point, Font, FontArc, Glyph, PxScale, ScaleFont};
use chrono::{DateTime, Local};
use serde_json::Value;

use crate::dynamic::DynamicConfig;
use crate::project::{canvas_size, parse_hex_color, Platform, Project, StreamerRef};
use std::fs;
use crate::protocol::rgb565;
use crate::sensors::SensorSnapshot;
use crate::presence::PresenceSnapshot;
use crate::{DISPLAY_HEIGHT, DISPLAY_WIDTH};

/// Horizontal advance of `text` in pixels, including kerning. Alignment uses
/// the same value so centred and right-aligned text matches the drawn glyphs.
fn text_advance(font: &FontArc, size: f32, text: &str) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size.max(1.0)));
    let mut advance = 0.0;
    let mut previous = None;
    for character in text.chars() {
        let id = font.glyph_id(character);
        if let Some(previous_id) = previous {
            advance += scaled.kern(previous_id, id);
        }
        advance += scaled.h_advance(id);
        previous = Some(id);
    }
    advance
}

/// Pixel buffer plus the exact frame handed to the transport.
pub struct RenderResult {
    pub rgb565: Vec<u16>,
    /// BGRA8888 bytes for a WinUI `WriteableBitmap` preview.
    pub bgra: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Minimum frame size that fits `text` rendered at `font_size`.
/// Shared backend logic for the size slider's auto-expand behaviour.
pub fn text_frame_size(
    project_json: &str,
    assets_dir: &str,
    element_id: &str,
    font_size: f32,
) -> Result<(u32, u32), String> {
    let project: Project = serde_json::from_str(project_json)
        .map_err(|error| format!("invalid project JSON: {error}"))?;
    let element = project.elements.iter()
        .find(|item| item.id == element_id)
        .ok_or_else(|| format!("no element with id '{element_id}'"))?;

    let name = prop_str(&element.props, "font", "");
    let path = font_path(assets_dir, &name);
    let font = cached_font(&path)?;

    let scale = PxScale::from(font_size.max(1.0));
    let scaled = font.as_scaled(scale);
    let text = prop_str(&element.props, "text", "");
    let advance = text_advance(&font, font_size, &text);
    let height = scaled.ascent() - scaled.descent();
    let (canvas_w, canvas_h) = canvas_size(&project.orientation);

    Ok((
        ((advance + 4.0).ceil() as u32).max(element.w).min(canvas_w),
        ((height + 4.0).ceil() as u32).max(element.h).min(canvas_h),
    ))
}

/// Converts a logical frame into the panel's native 320x480 RGB565 layout.
///
/// Portrait frames pass through unchanged. Landscape frames (480x320) are
/// rotated so the top-left corner in the editor becomes the top-left corner
/// of the panel when the enclosure is held in landscape (USB connector on the
/// left): logical `(u, v)` maps to native `(v, 479 - u)`.
pub fn rotate_to_native(frame: &RenderResult) -> Result<Vec<u16>, String> {
    rotate_rgb565_to_native(&frame.rgb565, frame.width, frame.height)
}

/// Converts a logical RGB565 slice into the panel's native 320x480 layout.
pub fn rotate_rgb565_to_native(rgb565: &[u16], width: u32, height: u32) -> Result<Vec<u16>, String> {
    let width = width as usize;
    let height = height as usize;
    let native_width = DISPLAY_WIDTH as usize;
    let native_height = DISPLAY_HEIGHT as usize;

    if width == native_width && height == native_height {
        return Ok(rgb565.to_vec());
    }
    if width != native_height || height != native_width {
        return Err(format!("unsupported logical frame size {width}x{height}"));
    }

    let mut native = vec![0u16; native_width * native_height];
    for v in 0..height {
        let row_offset = v * width;
        for u in 0..width {
            let pixel = rgb565[row_offset + u];
            let y = native_height - 1 - u;
            native[y * native_width + v] = pixel;
        }
    }
    Ok(native)
}

/// Renders a project and returns the exact framebuffer to send over COM.
pub fn render_native(project_json: &str, assets_dir: &str) -> Result<Vec<u16>, String> {
    rotate_to_native(&render_project(project_json, assets_dir)?)
}

pub struct Framebuffer {
    width: usize,
    height: usize,
    pixels: Vec<u16>,
    opacity: f32,
}

impl Framebuffer {
    pub fn new(background: u16, width: u32, height: u32) -> Self {
        Self {
            width: width as usize,
            height: height as usize,
            pixels: vec![background; width as usize * height as usize],
            opacity: 1.0,
        }
    }

    /// Scales everything drawn from now on into the existing pixels. Used by
    /// the editor to draw ghost layers at a fixed opacity.
    pub fn set_opacity(&mut self, opacity: f32) {
        self.opacity = opacity.clamp(0.0, 1.0);
    }

    pub fn set(&mut self, x: i32, y: i32, color: u16) {
        if self.opacity >= 1.0 {
            if x >= 0 && y >= 0 && x < self.width as i32 && y < self.height as i32 {
                self.pixels[y as usize * self.width + x as usize] = color;
            }
            return;
        }
        self.blend(x, y, color, 1.0);
    }

    pub fn get(&self, x: usize, y: usize) -> u16 {
        self.pixels[y * self.width + x]
    }

    /// Alpha-blends a foreground colour into the existing pixel. The frame
    /// opacity is applied on top of the primitive's own coverage.
    pub fn blend(&mut self, x: i32, y: i32, color: u16, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let coverage = (coverage * self.opacity).clamp(0.0, 1.0);
        if coverage <= 0.0 {
            return;
        }
        let index = y as usize * self.width + x as usize;
        if coverage >= 0.999 {
            self.pixels[index] = color;
            return;
        }
        // Fixed-point 0..=256 blend avoids per-pixel float divisions and round().
        let alpha = (coverage * 256.0 + 0.5) as u32;
        let inv = 256 - alpha;
        let old = self.pixels[index] as u32;
        let fg = color as u32;
        let r = (((old >> 11) & 31) * inv + ((fg >> 11) & 31) * alpha + 128) >> 8;
        let g = (((old >> 5) & 63) * inv + ((fg >> 5) & 63) * alpha + 128) >> 8;
        let b = ((old & 31) * inv + (fg & 31) * alpha + 128) >> 8;
        self.pixels[index] = ((r << 11) | (g << 5) | b) as u16;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: u32, h: u32, color: u16) {
        let x0 = x.max(0).min(self.width as i32) as usize;
        let y0 = y.max(0).min(self.height as i32) as usize;
        let x1 = (x + w as i32).max(0).min(self.width as i32) as usize;
        let y1 = (y + h as i32).max(0).min(self.height as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        if self.opacity >= 1.0 {
            for py in y0..y1 {
                let row = py * self.width;
                self.pixels[row + x0..row + x1].fill(color);
            }
            return;
        }
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend(px as i32, py as i32, color, 1.0);
            }
        }
    }

    pub fn outline_rect(&mut self, x: i32, y: i32, w: u32, h: u32, color: u16) {
        if w == 0 || h == 0 { return; }
        for px in x..x + w as i32 { self.set(px, y, color); self.set(px, y + h as i32 - 1, color); }
        for py in y..y + h as i32 { self.set(x, py, color); self.set(x + w as i32 - 1, py, color); }
    }

    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u16) {
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            self.set(x, y, color);
            if x == x1 && y == y1 { break; }
            let twice = 2 * error;
            if twice >= dy { error += dy; x += sx; }
            if twice <= dx { error += dx; y += sy; }
        }
    }

    /// A line with a thickness in pixels. Each Bresenham point is filled as a
    /// disc, so the width does not depend on the size of the chart container.
    pub fn thick_line(
        &mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u16, width: u32,
    ) {
        self.thick_line_coverage(x0, y0, x1, y1, color, width, 1.0);
    }

    /// Same as `thick_line`, but blends each pixel with the current framebuffer
    /// content. Used when a chart colour has partial alpha.
    pub fn thick_line_coverage(
        &mut self, x0: i32, y0: i32, x1: i32, y1: i32, color: u16, width: u32,
        coverage: f32,
    ) {
        let radius = ((width.max(1) - 1) / 2) as i32;
        let mut x = x0;
        let mut y = y0;
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut error = dx + dy;
        loop {
            for offset_y in -radius..=radius {
                for offset_x in -radius..=radius {
                    if offset_x * offset_x + offset_y * offset_y <= radius * radius {
                        self.blend(x + offset_x, y + offset_y, color, coverage);
                    }
                }
            }
            if x == x1 && y == y1 { break; }
            let twice = 2 * error;
            if twice >= dy { error += dy; x += sx; }
            if twice <= dx { error += dx; y += sy; }
        }
    }

    pub fn disc(&mut self, cx: i32, cy: i32, radius: i32, color: u16) {
        for y in -radius..=radius {
            for x in -radius..=radius {
                if x * x + y * y <= radius * radius {
                    self.set(cx + x, cy + y, color);
                }
            }
        }
    }

    /// Draws UTF-8 text with its baseline at `(x, y)`.
    pub fn text(&mut self, font: &FontArc, text: &str, x: i32, y: i32, size: f32, color: u16) {
        let scale = PxScale::from(size.max(1.0));
        let scaled = font.as_scaled(scale);
        let mut pen_x = x as f32;
        let baseline = y as f32 + scaled.ascent();
        let mut previous = None;

        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if let Some(previous_id) = previous {
                pen_x += scaled.kern(previous_id, id);
            }
            let glyph = Glyph {
                id,
                scale,
                position: point(pen_x, baseline),
            };
            if let Some(outlined) = font.outline_glyph(glyph) {
                // draw() yields coordinates relative to px_bounds(), so offset
                // them into the framebuffer's coordinate space.
                let origin = outlined.px_bounds().min;
                outlined.draw(|gx, gy, coverage| {
                    self.blend(
                        origin.x as i32 + gx as i32,
                        origin.y as i32 + gy as i32,
                        color,
                        coverage,
                    );
                });
            }
            pen_x += scaled.h_advance(id);
            previous = Some(id);
        }
    }

    pub fn to_bgra(&self) -> Vec<u8> {
        let mut bytes = vec![0u8; self.pixels.len() * 4];
        for (pixel, out) in self.pixels.iter().zip(bytes.chunks_exact_mut(4)) {
            let r5 = (pixel >> 11) & 31;
            let g6 = (pixel >> 5) & 63;
            let b5 = pixel & 31;
            out[0] = ((b5 << 3) | (b5 >> 2)) as u8;
            out[1] = ((g6 << 2) | (g6 >> 4)) as u8;
            out[2] = ((r5 << 3) | (r5 >> 2)) as u8;
            out[3] = 255;
        }
        bytes
    }
}

fn prop_str(props: &Value, key: &str, default: &str) -> String {
    props.get(key).and_then(Value::as_str).unwrap_or(default).to_owned()
}

fn prop_u32(props: &Value, key: &str, default: u32) -> u32 {
    props.get(key).and_then(Value::as_u64).unwrap_or(default as u64) as u32
}

fn prop_f32(props: &Value, key: &str, default: f32) -> f32 {
    props.get(key).and_then(Value::as_f64).unwrap_or(default as f64) as f32
}

fn prop_color(props: &Value, key: &str, default: &str) -> u16 {
    let text = prop_str(props, key, default);
    let (r, g, b) = parse_hex_color(&text).unwrap_or((0, 0, 0));
    rgb565(r, g, b)
}

fn font_path(assets_dir: &str, name: &str) -> std::path::PathBuf {
    if name.is_empty() {
        Path::new(assets_dir).join("Fonts").join("NotoSans-Regular.ttf")
    } else {
        Path::new(assets_dir).join("Fonts").join(name)
    }
}

/// TTF parsing is expensive and the editor re-renders on every gesture. Cache
/// parsed fonts by path and modification time, so dropping a new font in the
/// store still takes effect immediately.
static FONT_CACHE: OnceLock<RwLock<HashMap<String, (SystemTime, FontArc)>>> = OnceLock::new();

/// Bounded caches for decoded and resized widget images. Keyed by path and
/// modification time so replacing a file in `Images/` takes effect immediately,
/// while normal editor gestures and runtime ticks avoid disk I/O and decoding.
const MAX_DECODED_IMAGES: usize = 16;
const MAX_RESIZED_IMAGES: usize = 32;

type ResizedKey = (String, SystemTime, u32, u32);
static IMAGE_CACHE: OnceLock<Mutex<HashMap<String, (SystemTime, Arc<image::DynamicImage>)>>> =
    OnceLock::new();
static RESIZED_IMAGE_CACHE: OnceLock<Mutex<HashMap<ResizedKey, Arc<image::RgbaImage>>>> =
    OnceLock::new();

fn cached_image_dims_and_resized(
    path: &Path,
    frame_w: u32,
    frame_h: u32,
    fit: &str,
) -> Option<(i32, i32, Arc<image::RgbaImage>)> {
    let key = path.to_string_lossy().into_owned();
    let modified = fs::metadata(path).and_then(|meta| meta.modified()).ok()?;

    let decoded = {
        let cache = IMAGE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = cache.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((stored, img)) = guard.get(&key) {
            if *stored == modified {
                Arc::clone(img)
            } else {
                let loaded = Arc::new(image::open(path).ok()?);
                guard.insert(key.clone(), (modified, Arc::clone(&loaded)));
                loaded
            }
        } else {
            drop(guard);
            let loaded = Arc::new(image::open(path).ok()?);
            let mut guard = cache.lock().unwrap_or_else(|p| p.into_inner());
            if guard.len() >= MAX_DECODED_IMAGES {
                if let Some(evict) = guard.keys().next().cloned() {
                    guard.remove(&evict);
                }
            }
            guard.insert(key.clone(), (modified, Arc::clone(&loaded)));
            loaded
        }
    };

    let (ox, oy, iw, ih) = image_rect(decoded.width(), decoded.height(), frame_w, frame_h, fit);
    let rkey = (key, modified, iw, ih);
    let rcache = RESIZED_IMAGE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let guard = rcache.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(img) = guard.get(&rkey) {
            return Some((ox, oy, Arc::clone(img)));
        }
    }

    let resized = Arc::new(
        decoded
            .resize_exact(iw, ih, image::imageops::FilterType::Triangle)
            .to_rgba8(),
    );
    let mut guard = rcache.lock().unwrap_or_else(|p| p.into_inner());
    if guard.len() >= MAX_RESIZED_IMAGES {
        if let Some(evict) = guard.keys().next().cloned() {
            guard.remove(&evict);
        }
    }
    guard.insert(rkey, Arc::clone(&resized));
    Some((ox, oy, resized))
}

fn cached_font(path: &Path) -> Result<FontArc, String> {
    let key = path.to_string_lossy().into_owned();
    let modified = fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .map_err(|error| format!("cannot stat font {}: {error}", path.display()))?;
    let cache = FONT_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Some((stored, font)) = cache.read().unwrap().get(&key) {
        if *stored == modified {
            return Ok(font.clone());
        }
    }
    let bytes = fs::read(path)
        .map_err(|error| format!("cannot load font {}: {error}", path.display()))?;
    let font = FontArc::try_from_vec(bytes)
        .map_err(|error| format!("invalid TTF {}: {error}", path.display()))?;
    cache.write().unwrap().insert(key, (modified, font.clone()));
    Ok(font)
}

/// Number of most recent readings a chart draws. The sensor hub keeps a
/// longer FIFO, so changing this does not affect other widgets.
pub const CHART_POINTS: usize = 20;

/// X position for a sample inside a `CHART_POINTS`-slot viewport. Fewer
/// samples are right-aligned, so the newest reading always touches the right
/// edge and the horizontal step stays constant.
fn chart_x(index: usize, count: usize, width: u32) -> i32 {
    let slots = (CHART_POINTS - 1) as f32;
    let offset = CHART_POINTS.saturating_sub(count) as f32;
    ((offset + index as f32) / slots * width.saturating_sub(1) as f32).round() as i32
}

/// Upper bound for the Y axis. Percent-like sensors use 100, temperatures get
/// a padded range around the peak, and other sensors get a padded dynamic max.
/// An explicit `max` property always wins.
fn chart_y_max(id: &str, values: &[f32], explicit: Option<f32>, min: f32) -> f32 {
    if let Some(max) = explicit.filter(|value| *value > min) {
        return max;
    }
    let lower = id.to_ascii_lowercase();
    if lower.contains("pct") || lower.contains("usage") || lower.contains("percent") {
        return 100.0;
    }
    let peak = values.iter().copied().fold(min, f32::max).max(min + 1.0);
    if lower.contains("temp") || lower.contains("hotspot") {
        // A fixed floor of 100 keeps ordinary 30-60 C readings in the lower
        // half of the chart instead of pinning them to the top.
        return ((peak / 10.0).ceil() * 10.0 + 10.0).max(100.0);
    }
    let span = (peak - min).max(1.0);
    min + (span * 1.25 / 10.0).ceil() * 10.0
}

/// Image placement inside the element frame. `stretch` fills the frame;
/// `contain` keeps the aspect ratio and centers the image (letterboxing).
fn image_rect(img_w: u32, img_h: u32, w: u32, h: u32, fit: &str) -> (i32, i32, u32, u32) {
    let frame_w = w.max(1);
    let frame_h = h.max(1);
    if fit.eq_ignore_ascii_case("stretch") {
        return (0, 0, frame_w, frame_h);
    }
    let source_w = img_w.max(1) as f32;
    let source_h = img_h.max(1) as f32;
    let scale = (frame_w as f32 / source_w).min(frame_h as f32 / source_h);
    let draw_w = ((source_w * scale).floor() as u32).max(1);
    let draw_h = ((source_h * scale).floor() as u32).max(1);
    (
        ((frame_w - draw_w) / 2) as i32,
        ((frame_h - draw_h) / 2) as i32,
        draw_w,
        draw_h,
    )
}

/// Replaces `{sensor.id}` placeholders with formatted live readings.
/// Maps the short tokens people type in the editor to chrono's strftime
/// directives. Explicit `%` directives are left untouched.
fn expand_datetime_spec(spec: &str) -> String {
    spec.replace("yyyy", "%Y")
        .replace("YYYY", "%Y")
        .replace("hh", "%H")
        .replace("HH", "%H")
        .replace("mm", "%M")
        .replace("MM", "%m")
        .replace("ss", "%S")
        .replace("SS", "%S")
        .replace("dd", "%d")
        .replace("DD", "%d")
}

fn resolve_text_inner(
    text: &str,
    snapshot: Option<&SensorSnapshot>,
    fixed_now: Option<&DateTime<Local>>,
) -> String {
    if !text.contains('{') {
        return text.to_owned();
    }
    let mut now: Option<DateTime<Local>> = fixed_now.copied();
    let mut result = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let (before, after_brace) = rest.split_at(start);
        result.push_str(before);
        let after = &after_brace[1..];
        if let Some(end) = after.find('}') {
            let inner = &after[..end];
            if let Some((id, spec)) = inner.split_once(':') {
                if id == "time" || id == "date" {
                    let pattern = expand_datetime_spec(spec);
                    if pattern.contains('%') {
                        let current = *now.get_or_insert_with(Local::now);
                        result.push_str(&current.format(&pattern).to_string());
                        rest = &after[end + 1..];
                        continue;
                    }
                }
            } else if let Some(value) = snapshot.and_then(|snap| snap.values.get(inner)) {
                result.push_str(&value.display);
                rest = &after[end + 1..];
                continue;
            }
        }
        result.push('{');
        rest = after;
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
fn resolve_datetime_placeholders(text: &str, now: &DateTime<Local>) -> String {
    resolve_text_inner(text, None, Some(now))
}

pub fn resolve_text(text: &str, snapshot: Option<&SensorSnapshot>) -> String {
    resolve_text_inner(text, snapshot, None)
}

/// Anti-aliased coverage of a filled disc of `radius` at `distance` from the
/// centre. One pixel of transition keeps small avatars from looking jagged.
fn disc_coverage(distance: f32, radius: f32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    (radius + 0.5 - distance).clamp(0.0, 1.0)
}

/// Coverage of an annulus drawn just inside `radius`.
fn ring_coverage(distance: f32, radius: f32, thickness: f32) -> f32 {
    let inner = (radius - thickness).max(0.0);
    (disc_coverage(distance, radius) - disc_coverage(distance, inner)).clamp(0.0, 1.0)
}

/// Draws a circular avatar with an optional status ring. `avatar` is already
/// decoded by the presence poller; `None` paints the built-in silhouette so the
/// widget never depends on a downloaded file.
#[allow(clippy::too_many_arguments)]
fn draw_streamer_circle(
    frame: &mut Framebuffer,
    center_x: i32,
    center_y: i32,
    radius: f32,
    avatar: Option<&image::RgbaImage>,
    ring_color: u16,
    ring_width: f32,
    dim: f32,
) {
    let radius_px = radius.round().max(1.0) as i32;
    if let Some(image) = avatar {
        let diameter = (radius_px * 2).max(1) as u32;
        let resized = image::imageops::resize(
            image,
            diameter,
            diameter,
            image::imageops::FilterType::Triangle,
        );
        let max_dist_sq = (radius + 0.5) * (radius + 0.5);
        let dim_scale = (1.0 - dim.clamp(0.0, 1.0)).max(0.0);
        for py in 0..diameter as i32 {
            let dy = (py - radius_px) as f32;
            let dy_sq = dy * dy;
            for px in 0..diameter as i32 {
                let dx = (px - radius_px) as f32;
                let dist_sq = dx * dx + dy_sq;
                if dist_sq >= max_dist_sq {
                    continue;
                }
                let coverage = disc_coverage(dist_sq.sqrt(), radius);
                if coverage <= 0.0 {
                    continue;
                }
                let pixel = resized.get_pixel(px as u32, py as u32);
                let alpha = (pixel[3] as f32 / 255.0) * coverage;
                if alpha > 0.0 {
                    let color = if dim > 0.0 {
                        rgb565(
                            (pixel[0] as f32 * dim_scale) as u8,
                            (pixel[1] as f32 * dim_scale) as u8,
                            (pixel[2] as f32 * dim_scale) as u8,
                        )
                    } else {
                        rgb565(pixel[0], pixel[1], pixel[2])
                    };
                    frame.blend(
                        center_x + px - radius_px,
                        center_y + py - radius_px,
                        color,
                        alpha,
                    );
                }
            }
        }
    } else {
        let background = rgb565(42, 42, 50);
        let silhouette = rgb565(132, 132, 142);
        for py in -radius_px..=radius_px {
            for px in -radius_px..=radius_px {
                let distance = ((px * px + py * py) as f32).sqrt();
                let coverage = disc_coverage(distance, radius);
                if coverage > 0.0 {
                    frame.blend(center_x + px, center_y + py, background, coverage);
                }
            }
        }
        frame.disc(
            center_x,
            center_y - (radius * 0.18).round() as i32,
            (radius * 0.30).round().max(1.0) as i32,
            silhouette,
        );
        frame.disc(
            center_x,
            center_y + (radius * 0.55).round() as i32,
            (radius * 0.34).round().max(1.0) as i32,
            silhouette,
        );
    }

    if ring_color != 0 && ring_width > 0.0 {
        let ring_r = radius + ring_width / 2.0;
        let outer_limit = ring_r + 0.5;
        let inner_limit = (ring_r - ring_width - 0.5).max(0.0);
        let outer_sq = outer_limit * outer_limit;
        let inner_sq = inner_limit * inner_limit;
        let outer = radius_px + ring_width.ceil() as i32 + 1;
        for py in -outer..=outer {
            let py_sq = (py * py) as f32;
            for px in -outer..=outer {
                let dist_sq = (px * px) as f32 + py_sq;
                if dist_sq > outer_sq || dist_sq < inner_sq {
                    continue;
                }
                let coverage = ring_coverage(dist_sq.sqrt(), ring_r, ring_width);
                if coverage > 0.0 {
                    frame.blend(center_x + px, center_y + py, ring_color, coverage);
                }
            }
        }
    }
}

fn streamer_ring(online: bool) -> u16 {
    if online {
        rgb565(0, 230, 118)
    } else {
        rgb565(255, 59, 48)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_notifications(
    frame: &mut Framebuffer,
    props: &Value,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    font_scale: f32,
    default_color: &str,
    default_size: f32,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    presence: Option<&PresenceSnapshot>,
    fonts: &mut HashMap<String, FontArc>,
) {
    let entries = crate::project::streamer_entries(props);
    let active = presence.and_then(|data| data.active_alert.as_ref());
    let chosen = active
        .and_then(|target| {
            let target_key = target.key();
            entries.iter().find(|entry| entry.key() == target_key)
        })
        .or_else(|| {
            entries
                .iter()
                .find(|entry| presence.is_some_and(|data| data.is_live(entry.platform, &entry.login)))
        })
        .or_else(|| entries.first());
    let login = chosen
        .map(|entry| entry.login.clone())
        .unwrap_or_else(|| "nickname".to_owned());
    let online = chosen
        .is_some_and(|entry| presence.is_some_and(|data| data.is_live(entry.platform, &entry.login)));
    let status = chosen
        .and_then(|entry| presence.and_then(|data| data.status(entry.platform, &entry.login)));
    let shown_name = status
        .map(|item| item.display_name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| login.clone());
    let avatar = status.and_then(|item| item.avatar.as_deref());

    let layout = prop_str(props, "layout", "side");
    let below = layout == "below";
    let width = w as f32;
    let height = h as f32;
    let pad = (width.min(height) * 0.05).max(1.0);
    let diameter = if below {
        (height * 0.5).min(width * 0.6)
    } else {
        height.min(width * 0.45)
    }
    .max(8.0);
    let radius = diameter / 2.0;
    let gap = (diameter * 0.16).max(2.0);

    let (center_x, center_y, text_x, text_y, text_w, text_h) = if below {
        (
            x + (width / 2.0).round() as i32,
            y + pad.round() as i32 + radius.round() as i32,
            x,
            y + (pad + diameter + gap).round() as i32,
            w,
            (height - pad - diameter - gap).max(1.0).round() as u32,
        )
    } else {
        (
            x + pad.round() as i32 + radius.round() as i32,
            y + (height / 2.0).round() as i32,
            x + (pad + diameter + gap).round() as i32,
            y,
            (width - pad - diameter - gap).max(1.0).round() as u32,
            h,
        )
    };

    draw_streamer_circle(
        frame,
        center_x,
        center_y,
        radius,
        avatar,
        streamer_ring(online),
        (radius / 12.0).max(1.0),
        0.0,
    );

    let template = prop_str(props, "text", "{nickname} went live");
    let text = template
        .replace("{nickname}", &shown_name)
        .replace("{display_name}", &shown_name);
    if text.is_empty() || text_w == 0 || text_h == 0 {
        return;
    }
    let mut text_props = props.clone();
    if let Value::Object(ref mut map) = text_props {
        map.insert(
            "align".to_owned(),
            Value::String(if below { "center" } else { "left" }.to_owned()),
        );
        map.insert(
            "valign".to_owned(),
            Value::String(if below { "top" } else { "center" }.to_owned()),
        );
    }
    draw_text(
        frame,
        &text,
        &text_props,
        text_x,
        text_y,
        text_w,
        text_h,
        font_scale,
        default_color,
        default_size,
        assets_dir,
        snapshot,
        fonts,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_is_live(
    frame: &mut Framebuffer,
    props: &Value,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    presence: Option<&PresenceSnapshot>,
) {
    let mut entries = crate::project::streamer_entries(props);
    entries.truncate(crate::project::MAX_IS_LIVE_STREAMERS);
    if entries.is_empty() {
        // Nothing configured yet: keep the offline placeholder visible so the
        // widget still has a size in the editor.
        entries.push(StreamerRef::new(Platform::Twitch, ""));
    }
    let count = entries.len();
    let width = w as f32;
    let height = h as f32;
    let layout = prop_str(props, "layout", "auto");
    let resolved = match layout.as_str() {
        "row" | "column" | "grid" => layout.as_str(),
        _ if count == 1 => "single",
        _ if width / height.max(1.0) >= 1.7 => "row",
        _ if width / height.max(1.0) <= 0.7 => "column",
        _ => "grid",
    };
    let (columns, rows) = match resolved {
        "row" => (count, 1),
        "column" => (1, count),
        "grid" => (2, count.div_ceil(2)),
        _ => (1, 1),
    };
    let cell_w = width / columns as f32;
    let cell_h = height / rows as f32;
    let radius = (cell_w.min(cell_h) * 0.44).max(3.0);

    for (index, entry) in entries.iter().enumerate() {
        let column = index % columns;
        let row = index / columns;
        let center_x = x + ((column as f32 + 0.5) * cell_w).round() as i32;
        let center_y = y + ((row as f32 + 0.5) * cell_h).round() as i32;
        let online = !entry.login.is_empty()
            && presence.is_some_and(|data| data.is_live(entry.platform, &entry.login));
        let avatar = presence
            .and_then(|data| data.status(entry.platform, &entry.login))
            .and_then(|status| status.avatar.as_deref());
        draw_streamer_circle(
            frame,
            center_x,
            center_y,
            radius,
            avatar,
            streamer_ring(online),
            (radius / 8.0).max(1.5),
            if online { 0.0 } else { 0.35 },
        );
    }
}

fn bound_value(props: &Value, key: &str, default: f32, snapshot: Option<&SensorSnapshot>) -> f32 {
    if let Some(id) = props.get("bind").and_then(Value::as_str) {
        if let Some(snapshot) = snapshot {
            if let Some(value) = snapshot.numeric(id) {
                return value as f32;
            }
        }
    }
    prop_f32(props, key, default)
}

/// Draws one widget into `frame`. Shared by the main canvas and the DYNAMIC
/// sub-canvas, so both surfaces use exactly the same primitives, alignment
/// and sensor bindings. `font_scale` keeps glyphs unchanged in stretch mode
/// (1.0) and scales them with the uniform factor in scale mode. `default_color`
/// and `default_size` differ because DYNAMIC sits on a black design space.
#[allow(clippy::too_many_arguments)]
fn draw_element(
    frame: &mut Framebuffer,
    kind: &str,
    props: &Value,
    x: i32, y: i32, w: u32, h: u32,
    font_scale: f32,
    default_color: &str,
    default_size: f32,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    presence: Option<&PresenceSnapshot>,
    fonts: &mut HashMap<String, FontArc>,
) {
    match kind {
        "notifications" => draw_notifications(
            frame,
            props,
            x,
            y,
            w,
            h,
            font_scale,
            default_color,
            default_size,
            assets_dir,
            snapshot,
            presence,
            fonts,
        ),
        "is-live" => draw_is_live(frame, props, x, y, w, h, presence),
        "rect" => {
            let color = prop_color(props, "color", default_color);
            frame.fill_rect(x, y, w, h, color);
            if props.get("outline").and_then(Value::as_bool).unwrap_or(false) {
                frame.outline_rect(x, y, w, h, color);
            }
        }
        "line" => {
            let color = prop_color(props, "color", default_color);
            frame.line(x, y, x + w as i32, y + h as i32, color);
        }
        "text" => {
            let raw = prop_str(props, "text", "");
            draw_text(
                frame, &raw, props, x, y, w, h, font_scale, default_color,
                default_size, assets_dir, snapshot, fonts,
            );
        }
        "image" => {
            let name = prop_str(props, "path", "");
            if !name.is_empty() {
                let path = Path::new(assets_dir).join("Images").join(name);
                let fit = prop_str(props, "fit", "contain");
                if let Some((ox, oy, resized)) = cached_image_dims_and_resized(&path, w, h, &fit) {
                    let widget_alpha = prop_u32(props, "alpha", 255).min(255);
                    let widget_alpha_f = widget_alpha as f32 / 255.0;
                    for (px, py, pixel) in resized.enumerate_pixels() {
                        // The PNG's own alpha and the widget opacity both
                        // apply. Zero coverage leaves lower layers intact.
                        if pixel[3] == 0 {
                            continue;
                        }
                        let target_x = x + ox + px as i32;
                        let target_y = y + oy + py as i32;
                        let color = rgb565(pixel[0], pixel[1], pixel[2]);
                        if pixel[3] == 255 && widget_alpha == 255 {
                            frame.set(target_x, target_y, color);
                        } else {
                            let coverage = (pixel[3] as f32 / 255.0) * widget_alpha_f;
                            if coverage > 0.0 {
                                frame.blend(target_x, target_y, color, coverage);
                            }
                        }
                    }
                }
            }
        }
        "progress" => {
            let color = prop_color(props, "color", default_color);
            let background_color = prop_color(props, "background", "#FFFFFF");
            frame.fill_rect(x, y, w, h, background_color);
            let min = prop_f32(props, "min", 0.0);
            let max = prop_f32(props, "max", 100.0);
            let value = bound_value(props, "value", 0.0, snapshot);
            let fraction = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
            if props.get("vertical").and_then(Value::as_bool).unwrap_or(false) {
                let filled = (h as f32 * fraction).round() as u32;
                frame.fill_rect(x, y + h as i32 - filled as i32, w, filled, color);
            } else {
                let filled = (w as f32 * fraction).round() as u32;
                frame.fill_rect(x, y, filled, h, color);
            }
            if props.get("outline").and_then(Value::as_bool).unwrap_or(false) {
                frame.outline_rect(x, y, w, h, color);
            }
        }
        "radial" => {
            let color = prop_color(props, "color", default_color);
            let radius = prop_u32(props, "radius", h.min(w) / 2).max(1) as i32;
            let thickness = prop_u32(props, "bar_width", 6).max(1) as i32;
            let start = prop_f32(props, "start_angle", 120.0);
            let end = prop_f32(props, "end_angle", 60.0);
            let min = prop_f32(props, "min", 0.0);
            let max = prop_f32(props, "max", 100.0);
            let value = bound_value(props, "value", 0.0, snapshot);
            let fraction = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
            let sweep = if end >= start { end - start } else { end + 360.0 - start };
            let center_x = x + w as i32 / 2;
            let center_y = y + h as i32 / 2;
            let ring = radius - thickness / 2;
            let mut angle = start;
            while angle <= start + sweep * fraction {
                let radians = angle.to_radians();
                let px = center_x + (radians.cos() * ring as f32).round() as i32;
                let py = center_y + (radians.sin() * ring as f32).round() as i32;
                frame.disc(px, py, thickness / 2, color);
                angle += 1.0;
            }
            let center_text = resolve_text(&prop_str(props, "center_text", ""), snapshot);
            if !center_text.is_empty() {
                let name = prop_str(props, "font", "");
                let path = font_path(assets_dir, &name);
                let Ok(font) = cached_font(&path) else { return; };
                let size = (prop_f32(props, "size", 16.0) * font_scale).max(1.0);
                frame.text(&font, &center_text, center_x - w as i32 / 4, center_y, size, color);
            }
        }
        "linegraph" => {
            let legacy_color = prop_str(props, "color", "#00FF9C");
            let line_color = prop_color(props, "lineColor", &legacy_color);
            let axis_color = prop_color(props, "axisColor", &legacy_color);
            let line_alpha = prop_u32(props, "lineAlpha", 255).min(255) as f32 / 255.0;
            let axis_alpha = prop_u32(props, "axisAlpha", 255).min(255) as f32 / 255.0;
            let min = prop_f32(props, "min", 0.0);
            let explicit_max = props.get("max").and_then(Value::as_f64)
                .map(|value| value as f32);
            let sensor_id = props.get("bind").and_then(Value::as_str).unwrap_or("");
            let mut values: Vec<f32> = match (sensor_id.is_empty(), snapshot) {
                (false, Some(snapshot)) if snapshot.numeric(sensor_id).is_some() =>
                    snapshot.history(sensor_id).into_iter().map(|value| value as f32).collect(),
                _ => props.get("values")
                    .and_then(Value::as_array)
                    .map(|items| items.iter().filter_map(Value::as_f64)
                        .map(|value| value as f32).collect())
                    .unwrap_or_default(),
            };
            if values.len() > CHART_POINTS {
                let skip = values.len() - CHART_POINTS;
                values.drain(..skip);
            }
            let max = chart_y_max(sensor_id, &values, explicit_max, min);
            let line_width = prop_u32(props, "lineWidth", 2).max(1);
            let axis_width = prop_u32(props, "axisWidth", 1).max(1);
            let scale = |value: f32| -> i32 {
                let clamped = value.clamp(min, max);
                y + h as i32
                    - ((clamped - min) / (max - min).max(0.001) * h as f32).round() as i32
            };
            if values.len() > 1 {
                for index in 1..values.len() {
                    frame.thick_line_coverage(
                        x + chart_x(index - 1, values.len(), w),
                        scale(values[index - 1]),
                        x + chart_x(index, values.len(), w),
                        scale(values[index]),
                        line_color,
                        line_width,
                        line_alpha,
                    );
                }
            }
            if props.get("showXAxis").and_then(Value::as_bool).unwrap_or(true) {
                frame.thick_line_coverage(
                    x, y + h as i32 - 1, x + w as i32 - 1, y + h as i32 - 1,
                    axis_color, axis_width, axis_alpha,
                );
            }
            if props.get("showYAxis").and_then(Value::as_bool).unwrap_or(true) {
                frame.thick_line_coverage(
                    x, y, x, y + h as i32 - 1, axis_color, axis_width, axis_alpha,
                );
            }
        }
        _ => {
            // Sensor catalogue kinds and the legacy dot-style aliases all
            // render as text. An explicit `text` wins so a page can add a
            // label around the value; otherwise use the sensor placeholder.
            let raw = match props.get("text").and_then(Value::as_str) {
                Some(text) if !text.is_empty() => text.to_owned(),
                _ => crate::dynamic::inner_placeholder(kind).unwrap_or_default(),
            };
            if !raw.is_empty() {
                draw_text(
                    frame, &raw, props, x, y, w, h, font_scale,
                    default_color, default_size, assets_dir, snapshot, fonts,
                );
            }
        }
    }
}

/// Text primitive shared by `text` and every sensor kind.
#[allow(clippy::too_many_arguments)]
fn draw_text(
    frame: &mut Framebuffer,
    raw: &str,
    props: &Value,
    x: i32, y: i32, w: u32, h: u32,
    font_scale: f32,
    default_color: &str,
    default_size: f32,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    fonts: &mut HashMap<String, FontArc>,
) {
    if raw.is_empty() { return; }
    let text = resolve_text(raw, snapshot);
    let name = prop_str(props, "font", "");
    let path = font_path(assets_dir, &name);
    let font = if let Some(font) = fonts.get(&name) {
        font
    } else {
        let Ok(loaded) = cached_font(&path) else { return; };
        fonts.entry(name.clone()).or_insert(loaded)
    };
    let color = prop_color(props, "color", default_color);
    let size = (prop_f32(props, "size", default_size) * font_scale).max(1.0);
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let advance = text_advance(font, size, &text);
    let draw_x = match prop_str(props, "align", "left").as_str() {
        "center" => x + ((w as f32 - advance) / 2.0).round() as i32,
        "right" => x + (w as f32 - advance).round() as i32,
        _ => x,
    };
    let line_height = scaled.ascent() - scaled.descent();
    let draw_y = match prop_str(props, "valign", "top").as_str() {
        "center" => y + ((h as f32 - line_height) / 2.0).round() as i32,
        "bottom" => y + h as i32 - line_height.round() as i32,
        _ => y,
    };
    frame.text(font, &text, draw_x, draw_y, size, color);
}

/// Draws one page of the DYNAMIC widget. Inner elements are stored in design
/// units; stretch uses independent X/Y factors with unchanged glyph sizes,
/// scale uses one uniform factor for both positions and glyphs.
#[allow(clippy::too_many_arguments)]
fn draw_dynamic(
    frame: &mut Framebuffer,
    config: &DynamicConfig,
    page_index: usize,
    x: i32, y: i32, w: u32, h: u32,
    snapshot: Option<&SensorSnapshot>,
    presence: Option<&PresenceSnapshot>,
    assets_dir: &str,
    fonts: &mut HashMap<String, FontArc>,
) {
    if config.is_page_empty(page_index) { return; }
    let Some(page) = config.pages.get(page_index) else { return; };
    let base_w = config.base_width.max(1) as f32;
    let base_h = config.base_height.max(1) as f32;
    let sx = w as f32 / base_w;
    let sy = h as f32 / base_h;
    let (fx, fy, content_scale, offset_x, offset_y) = if config.mode == "scale" {
        let scale = sx.min(sy);
        (scale, scale, scale,
            (w as f32 - base_w * scale) / 2.0,
            (h as f32 - base_h * scale) / 2.0)
    } else {
        (sx, sy, 1.0, 0.0, 0.0)
    };

    for element in &page.elements {
        let px = x + (offset_x + element.x as f32 * fx).round() as i32;
        let py = y + (offset_y + element.y as f32 * fy).round() as i32;
        // The element box follows the widget frame; only the glyph size is
        // kept in stretch mode. Using the unscaled box here would push
        // centred and right-aligned text outside the widget.
        let pw = (element.w as f32 * fx).round().max(1.0) as u32;
        let ph = (element.h as f32 * fy).round().max(1.0) as u32;
        draw_element(
            frame, &element.kind, &element.props, px, py, pw, ph,
            content_scale, "#FFFFFF", 16.0, assets_dir, snapshot, presence, fonts,
        );
    }
}

/// Renders a project JSON document. `assets_dir` contains `Fonts/` and `Images/`.
pub fn render_project(project_json: &str, assets_dir: &str) -> Result<RenderResult, String> {
    render_project_with_sensors(project_json, assets_dir, None)
}

/// Same as `render_project`, resolving text and numeric bindings from live data.
pub fn render_project_with_sensors(
    project_json: &str,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
) -> Result<RenderResult, String> {
    render_project_with_sensors_dynamic(project_json, assets_dir, snapshot, None)
}

/// Same as `render_project_with_sensors`, but draws the active DYNAMIC page
/// when the project contains a `dynamic` element.
pub fn render_project_with_sensors_dynamic(
    project_json: &str,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    dynamic: Option<(&DynamicConfig, usize)>,
) -> Result<RenderResult, String> {
    render_project_with_sensors_dynamic_streamers(project_json, assets_dir, snapshot, dynamic, None)
}

/// Runtime-only fast path: renders an already-parsed `Project` directly into
/// RGB565 pixels without allocating or converting a 614 KB BGRA preview buffer.
pub fn render_project_rgb565_parsed(
    project: &Project,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    dynamic: Option<(&DynamicConfig, usize)>,
    presence: Option<&PresenceSnapshot>,
) -> (Vec<u16>, u32, u32) {
    let background = parse_hex_color(&project.background)
        .map(|(r, g, b)| rgb565(r, g, b))
        .unwrap_or_else(|| rgb565(255, 255, 255));
    let (width, height) = canvas_size(&project.orientation);
    let mut frame = Framebuffer::new(background, width, height);
    let mut fonts: HashMap<String, FontArc> = HashMap::new();
    draw_project_elements(
        &mut frame, project, assets_dir, snapshot, dynamic, presence, &mut fonts, false,
    );
    (frame.pixels, width, height)
}

/// Runtime variant that also receives the streamer presence snapshot. The
/// editor keeps calling the function above, so its preview never touches the
/// network and always draws the offline placeholder.
pub fn render_project_with_sensors_dynamic_streamers(
    project_json: &str,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    dynamic: Option<(&DynamicConfig, usize)>,
    presence: Option<&PresenceSnapshot>,
) -> Result<RenderResult, String> {
    let project: Project = serde_json::from_str(project_json)
        .map_err(|error| format!("invalid project JSON: {error}"))?;
    let background = parse_hex_color(&project.background)
        .map(|(r, g, b)| rgb565(r, g, b))
        .unwrap_or_else(|| rgb565(255, 255, 255));
    // Logical canvas dimensions follow the editor's orientation. The native
    // framebuffer rotation is applied later, only in the deploy path.
    let (width, height) = canvas_size(&project.orientation);
    let mut frame = Framebuffer::new(background, width, height);
    let mut fonts: HashMap<String, FontArc> = HashMap::new();
    draw_project_elements(
        &mut frame, &project, assets_dir, snapshot, dynamic, presence, &mut fonts, false,
    );
    let bgra = frame.to_bgra();
    Ok(RenderResult {
        rgb565: frame.pixels,
        bgra,
        width,
        height,
    })
}

/// Draws every visible element of `project` into `frame`. `skip_dynamic`
/// leaves the DYNAMIC widget out, so the editor can ghost the main canvas
/// without drawing the widget content twice.
fn draw_project_elements(
    frame: &mut Framebuffer,
    project: &Project,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    dynamic: Option<(&DynamicConfig, usize)>,
    presence: Option<&PresenceSnapshot>,
    fonts: &mut HashMap<String, FontArc>,
    skip_dynamic: bool,
) {
    for element in project.ordered_elements() {
        if skip_dynamic && element.kind == "dynamic" {
            continue;
        }
        if element.kind == "dynamic" {
            if let Some((config, page)) = dynamic {
                draw_dynamic(
                    frame, config, page, element.x, element.y, element.w, element.h,
                    snapshot, presence, assets_dir, fonts,
                );
            }
            continue;
        }
        draw_element(
            frame, &element.kind, &element.props,
            element.x, element.y, element.w, element.h,
            1.0, "#000000", 20.0,
            assets_dir, snapshot, presence, fonts,
        );
    }
}

/// Editor-only layer toggles for the DYNAMIC tab. Ghost layers are drawn at
/// `ghost_opacity` on top of the project background, while the active page
/// keeps full opacity.
#[derive(Debug, Clone, Copy)]
pub struct DynamicEditLayers {
    pub main_canvas: bool,
    pub pages: [bool; 3],
    pub ghost_opacity: f32,
}

/// Cached ghost stack of the DYNAMIC tab. Editing the active page only changes
/// its own elements, so the main canvas and the inactive pages can be reused
/// instead of being redrawn on every slider tick or keystroke.
struct DynamicEditCache {
    key: String,
    width: u32,
    height: u32,
    pixels: Vec<u16>,
}

static EDIT_CACHE: OnceLock<Mutex<Option<DynamicEditCache>>> = OnceLock::new();

/// Identifies the ghost stack, deliberately ignoring the active page elements.
fn dynamic_edit_cache_key(
    project_json: &str,
    assets_dir: &str,
    dynamic: &DynamicConfig,
    active_page: usize,
    layers: DynamicEditLayers,
    width: u32,
    height: u32,
    snapshot: Option<&SensorSnapshot>,
) -> String {
    let mut ghost = dynamic.clone();
    if let Some(page) = ghost.pages.get_mut(active_page) {
        page.elements.clear();
    }
    format!(
        "{project_json}|{assets_dir}|{active_page}|{}|{:?}|{}|{width}x{height}|{}|{}",
        layers.main_canvas,
        layers.pages,
        layers.ghost_opacity.to_bits(),
        snapshot.map(|value| value.updated_ms).unwrap_or(0),
        serde_json::to_string(&ghost).unwrap_or_default(),
    )
}

/// Renders the DYNAMIC tab artboard: the main canvas and the inactive pages as
/// ghosts, then the active page on top. The artboard is the full logical
/// canvas, so page content is drawn at `(0, 0, width, height)`.
pub fn render_dynamic_edit_preview(
    project_json: &str,
    assets_dir: &str,
    snapshot: Option<&SensorSnapshot>,
    dynamic: &DynamicConfig,
    active_page: usize,
    layers: DynamicEditLayers,
) -> Result<RenderResult, String> {
    let project: Project = serde_json::from_str(project_json)
        .map_err(|error| format!("invalid project JSON: {error}"))?;
    let background = parse_hex_color(&project.background)
        .map(|(r, g, b)| rgb565(r, g, b))
        .unwrap_or_else(|| rgb565(255, 255, 255));
    let (width, height) = canvas_size(&project.orientation);
    let mut frame = Framebuffer::new(background, width, height);
    let mut fonts: HashMap<String, FontArc> = HashMap::new();
    let ghost = layers.ghost_opacity.clamp(0.0, 1.0);

    // Reuse the ghost stack when only the active page changed. A cache hit
    // copies the precomposed background and skips the whole main canvas.
    let key = dynamic_edit_cache_key(
        project_json, assets_dir, dynamic, active_page, layers, width, height, snapshot,
    );
    let cache = EDIT_CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = cache.lock().unwrap_or_else(|poison| poison.into_inner());
    let cached = guard.as_ref().is_some_and(|entry| {
        entry.key == key && entry.width == width && entry.height == height
    });
    if cached {
        if let Some(entry) = guard.as_ref() {
            frame.pixels.copy_from_slice(&entry.pixels);
        }
    } else {
        if layers.main_canvas {
            frame.set_opacity(ghost);
            draw_project_elements(
                &mut frame, &project, assets_dir, snapshot, None, None, &mut fonts, true,
            );
        }

        frame.set_opacity(ghost);
        for (index, visible) in layers.pages.iter().enumerate() {
            if !*visible || index == active_page {
                continue;
            }
            draw_dynamic(
                &mut frame, dynamic, index, 0, 0, width, height,
                snapshot, None, assets_dir, &mut fonts,
            );
        }

        *guard = Some(DynamicEditCache {
            key,
            width,
            height,
            pixels: frame.pixels.clone(),
        });
    }
    drop(guard);

    frame.set_opacity(1.0);
    if layers.pages.get(active_page).copied().unwrap_or(false) {
        draw_dynamic(
            &mut frame, dynamic, active_page, 0, 0, width, height,
            snapshot, None, assets_dir, &mut fonts,
        );
    }

    let bgra = frame.to_bgra();
    Ok(RenderResult {
        rgb565: frame.pixels,
        bgra,
        width,
        height,
    })
}

/// Renders one element into a transparent 320x480 PNG so the editor can move
/// the real widget artwork on the canvas while dragging.
pub fn render_element_png(
    project_json: &str,
    assets_dir: &str,
    element_id: &str,
    output: &Path,
) -> Result<(), String> {
    let mut project: Project = serde_json::from_str(project_json)
        .map_err(|error| format!("invalid project JSON: {error}"))?;
    project.elements.retain(|element| element.id == element_id);
    if project.elements.is_empty() {
        return Err(format!("no element with id '{element_id}'"));
    }

    // Magenta is used as a chroma key: exact magenta pixels become transparent.
    project.background = "#FF00FF".to_owned();
    let isolated = serde_json::to_string(&project)
        .map_err(|error| format!("cannot serialize isolated element: {error}"))?;
    let result = render_project(&isolated, assets_dir)?;

    let mut rgba = Vec::with_capacity(result.rgb565.len() * 4);
    for pixel in result.rgb565 {
        let red = ((pixel >> 11) & 31) * 255 / 31;
        let green = ((pixel >> 5) & 63) * 255 / 63;
        let blue = (pixel & 31) * 255 / 31;
        if red == 255 && green == 0 && blue == 255 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else {
            rgba.extend_from_slice(&[red as u8, green as u8, blue as u8, 255]);
        }
    }

    let buffer = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(
        result.width, result.height, rgba,
    )
    .ok_or_else(|| "cannot build element image".to_owned())?;
    buffer.save(output).map_err(|error| format!("cannot save {}: {error}", output.display()))
}

/// Renders a project and writes a 320x480 PNG preview to `output`.
pub fn render_project_png(project_json: &str, assets_dir: &str, output: &Path) -> Result<(), String> {
    render_project_png_with_sensors(project_json, assets_dir, output, None)
}

/// PNG preview with optional live sensor bindings.
pub fn render_project_png_with_sensors(
    project_json: &str,
    assets_dir: &str,
    output: &Path,
    snapshot: Option<&SensorSnapshot>,
) -> Result<(), String> {
    let result = render_project_with_sensors(project_json, assets_dir, snapshot)?;
    let mut rgba = Vec::with_capacity(result.bgra.len());
    for pixel in result.bgra.chunks_exact(4) {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    let buffer = image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(
        result.width, result.height, rgba,
    )
    .ok_or_else(|| "cannot build preview image".to_owned())?;
    buffer.save(output).map_err(|error| format!("cannot save {}: {error}", output.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sensors::{SensorSnapshot, SensorValue};

    #[test]
    fn image_stretch_fills_the_frame() {
        assert_eq!(image_rect(100, 50, 40, 40, "stretch"), (0, 0, 40, 40));
    }

    #[test]
    fn image_contain_keeps_aspect_ratio_and_centers() {
        assert_eq!(image_rect(200, 100, 100, 100, "contain"), (0, 25, 100, 50));
        assert_eq!(image_rect(50, 100, 100, 100, "contain"), (25, 0, 50, 100));
    }

    fn bundled_fonts_dir() -> String {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../native/RustyTuringScreen/Assets")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn landscape_project_renders_logical_480x320() {
        let json = r##"{
            "schema_version": 1, "name": "Landscape", "author": "",
            "background": "#FFFFFF", "orientation": "landscape",
            "brightness": 80, "elements": []
        }"##;
        let result = render_project(json, &bundled_fonts_dir()).unwrap();
        assert_eq!((result.width, result.height), (480, 320));
        assert_eq!(result.rgb565.len(), 480 * 320);
        assert_eq!(rotate_to_native(&result).unwrap().len(), 320 * 480);
    }

    #[test]
    fn landscape_rect_maps_into_rotated_native_frame() {
        let json = r##"{
            "schema_version": 1, "name": "Rotated", "author": "",
            "background": "#FFFFFF", "orientation": "landscape",
            "brightness": 80,
            "elements": [
                { "id": "r", "type": "rect", "x": 10, "y": 20, "w": 30, "h": 40,
                  "z": 0, "visible": true, "locked": false,
                  "props": { "color": "#000000" } }
            ]
        }"##;
        let result = render_project(json, &bundled_fonts_dir()).unwrap();
        assert_eq!((result.width, result.height), (480, 320));

        let native = rotate_to_native(&result).unwrap();
        assert_eq!(native.len(), 320 * 480);

        // Logical (u,v) -> native (x=v, y=479-u).
        // Rect x=10..39, y=20..59 maps to native x=20..59, y=440..469.
        assert_eq!(native[450 * 320 + 25], 0x0000); // inside rotated rect
        assert_eq!(native[450 * 320 + 65], 0xFFFF); // outside, still white
        assert_eq!(native[430 * 320 + 25], 0xFFFF); // above the rect
    }

    #[test]
    fn outside_canvas_is_clipped() {
        let json = r##"{
            "schema_version": 1, "name": "Clipped", "author": "",
            "background": "#FFFFFF", "orientation": "portrait",
            "brightness": 80,
            "elements": [
                { "id": "r", "type": "rect", "x": -10, "y": -10, "w": 50, "h": 50,
                  "z": 0, "visible": true, "locked": false,
                  "props": { "color": "#000000" } }
            ]
        }"##;
        let result = render_project(json, &bundled_fonts_dir()).unwrap();
        assert_eq!(result.rgb565.len(), 320 * 480);
        assert_eq!(result.rgb565[10 * 320 + 10], 0x0000); // visible part
        assert_eq!(result.rgb565[100 * 320 + 100], 0xFFFF); // outside, untouched
    }

    #[test]
    fn resolves_sensor_placeholders() {
        let mut snapshot = SensorSnapshot::default();
        snapshot.values.insert(
            "cpu.usage".to_owned(),
            SensorValue::new("cpu.usage", Some(42.0), "42%".to_owned()),
        );
        assert_eq!(
            resolve_text("CPU {cpu.usage} now", Some(&snapshot)),
            "CPU 42% now"
        );
        assert_eq!(resolve_text("CPU {cpu.usage}", None), "CPU {cpu.usage}");
    }

    #[test]
    fn dynamic_widget_renders_only_its_active_nonempty_page() {
        let project = r##"{
            "schema_version": 1, "name": "DynamicTest", "author": "test",
            "background": "#000000", "orientation": "portrait", "brightness": 80,
            "elements": [{
                "id": "dyn1", "type": "dynamic", "x": 0, "y": 0, "w": 160, "h": 120,
                "z": 0, "visible": true, "props": { "file": "dynamic.json" }
            }]
        }"##;
        let inner = |id: &str, text: &str, color: &str| -> crate::dynamic::DynamicElement {
            crate::dynamic::DynamicElement {
                id: id.to_owned(),
                kind: "text".to_owned(),
                x: 0, y: 0, w: 40, h: 20,
                props: serde_json::json!({
                    "text": text, "color": color, "size": 16
                }),
            }
        };
        let mut config = crate::dynamic::DynamicConfig::default();
        config.pages[0].elements.push(inner("dyn:a", "AAA", "#FFFFFF"));
        config.pages[2].elements.push(inner("dyn:c", "CCC", "#FF0000"));
        let snapshot = SensorSnapshot::default();
        let count = |page: usize, color: u16| -> usize {
            let frame = render_project_with_sensors_dynamic(
                project, &bundled_fonts_dir(), Some(&snapshot), Some((&config, page)),
            ).unwrap();
            frame.rgb565.iter().filter(|pixel| **pixel == color).count()
        };
        let background = render_project_with_sensors_dynamic(
            project, &bundled_fonts_dir(), Some(&snapshot), None,
        ).unwrap();
        assert!(background.rgb565.iter().all(|pixel| *pixel == 0x0000));
        let painted = |page: usize| background.rgb565.len() - count(page, 0x0000);
        assert!(painted(0) > 0, "page 1 should draw text");
        assert_eq!(painted(1), 0, "empty page should draw nothing");
        assert!(painted(2) > 0, "page 3 should draw text");
    }

    #[test]
    fn notification_renders_the_specific_active_alert_streamer() {
        let project = r##"{
            "schema_version": 1, "name": "AlertTarget", "author": "test",
            "background": "#000000", "orientation": "landscape", "brightness": 80,
            "elements": [{
                "id": "n1", "type": "notifications", "x": 0, "y": 0, "w": 480, "h": 160,
                "z": 0, "visible": true,
                "props": {
                    "streamers": [
                        { "login": "alice", "platform": "twitch" },
                        { "login": "bob", "platform": "kick" }
                    ],
                    "text": "{nickname}",
                    "size": 24,
                    "color": "#FFFFFF"
                }
            }]
        }"##;
        let mut presence = PresenceSnapshot::default();
        presence.streamers.insert(
            (Platform::Twitch, "alice".to_owned()),
            crate::presence::StreamerStatus {
                platform: Platform::Twitch,
                login: "alice".to_owned(),
                display_name: "A".to_owned(),
                live: true,
                avatar: None,
                checked_ms: 1,
            },
        );
        presence.streamers.insert(
            (Platform::Kick, "bob".to_owned()),
            crate::presence::StreamerStatus {
                platform: Platform::Kick,
                login: "bob".to_owned(),
                display_name: "BOBBBBBBBBBBB".to_owned(),
                live: true,
                avatar: None,
                checked_ms: 1,
            },
        );

        let first_live = render_project_with_sensors_dynamic_streamers(
            project, &bundled_fonts_dir(), None, None, Some(&presence),
        )
        .unwrap();
        presence.active_alert = Some(StreamerRef::new(Platform::Kick, "bob"));
        let targeted = render_project_with_sensors_dynamic_streamers(
            project, &bundled_fonts_dir(), None, None, Some(&presence),
        )
        .unwrap();
        assert_ne!(
            first_live.rgb565, targeted.rgb565,
            "active_alert should render bob instead of always picking the first live streamer"
        );
    }

    #[test]
    fn dynamic_renders_every_catalogue_kind() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let assets = std::env::temp_dir().join(format!("rts-dyn-kinds-{nanos}"));
        let images = assets.join("Images");
        let fonts = assets.join("Fonts");
        fs::create_dir_all(&images).unwrap();
        fs::create_dir_all(&fonts).unwrap();
        fs::copy(
            Path::new(&bundled_fonts_dir()).join("Fonts/NotoSans-Regular.ttf"),
            fonts.join("NotoSans-Regular.ttf"),
        ).unwrap();
        image::RgbImage::from_pixel(8, 8, image::Rgb([255, 255, 255]))
            .save(images.join("dot.png")).unwrap();
        let assets_dir = assets.to_string_lossy().into_owned();

        let project = r##"{
            "schema_version": 1, "name": "AllKinds", "author": "test",
            "background": "#000000", "orientation": "portrait", "brightness": 80,
            "elements": [{
                "id": "dyn1", "type": "dynamic", "x": 0, "y": 0, "w": 320, "h": 480,
                "z": 0, "visible": true, "props": { "file": "dynamic.json" }
            }]
        }"##;

        for widget in crate::dynamic::inner_kinds() {
            let mut config = crate::dynamic::DynamicConfig::default();
            let mut props = crate::dynamic::inner_default_props(&widget.kind);
            if widget.kind == "image" {
                props["path"] = serde_json::json!("dot.png");
            }
            let (w, h) = crate::dynamic::inner_default_box(&widget.kind);
            config.pages[0].elements.push(crate::dynamic::DynamicElement {
                id: "dyn:one".to_owned(),
                kind: widget.kind.clone(),
                x: 8, y: 8, w, h, props,
            });
            let frame = render_project_with_sensors_dynamic(
                project, &assets_dir, None, Some((&config, 0)),
            ).unwrap();
            assert!(
                frame.rgb565.iter().any(|pixel| *pixel != 0x0000),
                "DYNAMIC kind '{}' should paint pixels",
                widget.kind,
            );
        }
        fs::remove_dir_all(&assets).ok();
    }

    #[test]
    fn legacy_dynamic_sensor_kind_renders_like_the_catalogue_kind() {
        let project = r##"{
            "schema_version": 1, "name": "Legacy", "author": "test",
            "background": "#000000", "orientation": "portrait", "brightness": 80,
            "elements": [{
                "id": "dyn1", "type": "dynamic", "x": 0, "y": 0, "w": 320, "h": 480,
                "z": 0, "visible": true, "props": { "file": "dynamic.json" }
            }]
        }"##;
        let render = |kind: &str| -> Vec<u16> {
            let mut config = crate::dynamic::DynamicConfig::default();
            config.pages[0].elements.push(crate::dynamic::DynamicElement {
                id: "dyn:one".to_owned(),
                kind: kind.to_owned(),
                x: 8, y: 8, w: 96, h: 20,
                props: serde_json::json!({
                    "size": 16, "color": "#FFFFFF", "align": "left", "valign": "top"
                }),
            });
            render_project_with_sensors_dynamic(
                project, &bundled_fonts_dir(), None, Some((&config, 0)),
            ).unwrap().rgb565
        };
        assert_eq!(render("gpu.temp"), render("sensor-gpu-temp"));
    }

    #[test]
    fn dynamic_stretch_alignment_stays_inside_the_widget_frame() {
        let project = r##"{
            "schema_version": 1, "name": "AlignTest", "author": "test",
            "background": "#000000", "orientation": "landscape", "brightness": 80,
            "elements": [{
                "id": "dyn1", "type": "dynamic", "x": 100, "y": 100, "w": 200, "h": 100,
                "z": 0, "visible": true, "props": { "file": "dynamic.json" }
            }]
        }"##;
        let mut config = crate::dynamic::DynamicConfig::default();
        config.base_width = 480;
        config.base_height = 320;
        config.pages[0].elements.push(crate::dynamic::DynamicElement {
            id: "dyn:right".to_owned(),
            kind: "text".to_owned(),
            x: 300, y: 0, w: 100, h: 20,
            props: serde_json::json!({
                "text": "WWW", "color": "#FFFFFF", "size": 20,
                "align": "right", "valign": "top"
            }),
        });
        let frame = render_project_with_sensors_dynamic(
            project, &bundled_fonts_dir(), None, Some((&config, 0)),
        ).unwrap();
        let max_x = frame.rgb565.iter().enumerate()
            .filter(|(_, pixel)| **pixel != 0)
            .map(|(index, _)| (index % frame.width as usize) as i32)
            .max()
            .unwrap_or(-1);
        assert!(max_x >= 100, "right-aligned text should be drawn");
        assert!(
            max_x <= 300,
            "right-aligned text must stay inside the widget frame, got {max_x}",
        );
    }

    #[test]
    fn dynamic_edit_preview_ghosts_main_canvas_without_the_widget() {
        let project = r##"{
            "schema_version": 1, "name": "GhostMain", "author": "test",
            "background": "#000000", "orientation": "landscape", "brightness": 80,
            "elements": [
                { "id": "bg", "type": "rect", "x": 0, "y": 0, "w": 480, "h": 320,
                  "z": 0, "visible": true, "props": { "color": "#FFFFFF" } },
                { "id": "dyn1", "type": "dynamic", "x": 0, "y": 0, "w": 480, "h": 320,
                  "z": 1, "visible": true, "props": { "file": "dynamic.json" } }
            ]
        }"##;
        let mut config = crate::dynamic::DynamicConfig::default();
        config.base_width = 480;
        config.base_height = 320;
        config.pages[0].elements.push(crate::dynamic::DynamicElement {
            id: "dyn:t".to_owned(),
            kind: "text".to_owned(),
            x: 0, y: 0, w: 480, h: 320,
            props: serde_json::json!({
                "text": "WIDGET", "color": "#FF0000", "size": 40,
                "align": "center", "valign": "center"
            }),
        });

        let ghost = render_dynamic_edit_preview(
            project, &bundled_fonts_dir(), None, &config, 0,
            DynamicEditLayers {
                main_canvas: true, pages: [false; 3], ghost_opacity: 0.25,
            },
        ).unwrap();
        let corner = ghost.rgb565[0];
        assert_ne!(corner, 0x0000, "the main canvas ghost should be visible");
        assert_ne!(corner, 0xFFFF, "the main canvas ghost should be dimmed");
        let green = (corner >> 5) & 0x3F;
        assert!(green > 8 && green < 24, "expected about 25% white, got {corner:#06x}");

        // The widget content is drawn by the page layers only, never by the
        // main-canvas ghost.
        let red = ghost.rgb565.iter().filter(|pixel| {
            let r = (*pixel >> 11) & 0x1F;
            let g = (*pixel >> 5) & 0x3F;
            let b = *pixel & 0x1F;
            r > g + 4 && r > b + 4
        }).count();
        assert_eq!(red, 0, "the main canvas ghost must not draw DYNAMIC content");

        let hidden = render_dynamic_edit_preview(
            project, &bundled_fonts_dir(), None, &config, 0,
            DynamicEditLayers {
                main_canvas: false, pages: [false; 3], ghost_opacity: 0.25,
            },
        ).unwrap();
        assert!(hidden.rgb565.iter().all(|pixel| *pixel == 0x0000));
    }

    #[test]
    fn dynamic_edit_preview_keeps_the_active_page_opaque_and_ghosts_the_rest() {
        let project = r##"{
            "schema_version": 1, "name": "GhostPages", "author": "test",
            "background": "#000000", "orientation": "landscape", "brightness": 80,
            "elements": [{
                "id": "dyn1", "type": "dynamic", "x": 0, "y": 0, "w": 480, "h": 320,
                "z": 0, "visible": true, "props": { "file": "dynamic.json" }
            }]
        }"##;
        let mut config = crate::dynamic::DynamicConfig::default();
        config.base_width = 480;
        config.base_height = 320;
        for (page, text, y) in [(0usize, "LIVE", 20i32), (1, "GHOST", 220)] {
            config.pages[page].elements.push(crate::dynamic::DynamicElement {
                id: format!("dyn:{page}"),
                kind: "text".to_owned(),
                x: 0, y, w: 480, h: 40,
                props: serde_json::json!({
                    "text": text, "color": "#FFFFFF", "size": 30,
                    "align": "center", "valign": "top"
                }),
            });
        }

        let full = render_dynamic_edit_preview(
            project, &bundled_fonts_dir(), None, &config, 0,
            DynamicEditLayers {
                main_canvas: false, pages: [true; 3], ghost_opacity: 0.25,
            },
        ).unwrap();
        assert!(full.rgb565.iter().any(|pixel| *pixel == 0xFFFF),
            "the active page must stay fully opaque");

        let active_hidden = render_dynamic_edit_preview(
            project, &bundled_fonts_dir(), None, &config, 0,
            DynamicEditLayers {
                main_canvas: false, pages: [false, true, false], ghost_opacity: 0.25,
            },
        ).unwrap();
        assert!(!active_hidden.rgb565.iter().any(|pixel| *pixel == 0xFFFF),
            "a hidden active page must not draw at full opacity");
        let ghost_max = active_hidden.rgb565.iter()
            .map(|pixel| (pixel >> 5) & 0x3F)
            .max()
            .unwrap_or(0);
        assert!(ghost_max > 0 && ghost_max < 24,
            "the other page should be drawn at 25%, got {ghost_max}");
    }

    #[test]
    fn dynamic_edit_preview_cache_keeps_ghosts_and_refreshes_the_active_page() {
        let project = r##"{
            "schema_version": 1, "name": "GhostCache", "author": "test",
            "background": "#000000", "orientation": "landscape", "brightness": 80,
            "elements": [{
                "id": "dyn1", "type": "dynamic", "x": 0, "y": 0, "w": 480, "h": 320,
                "z": 0, "visible": true, "props": { "file": "dynamic.json" }
            }]
        }"##;
        let mut config = crate::dynamic::DynamicConfig::default();
        config.base_width = 480;
        config.base_height = 320;
        let text = |id: &str, value: &str, y: i32| crate::dynamic::DynamicElement {
            id: id.to_owned(),
            kind: "text".to_owned(),
            x: 0, y, w: 480, h: 40,
            props: serde_json::json!({
                "text": value, "color": "#FFFFFF", "size": 30,
                "align": "center", "valign": "top"
            }),
        };
        config.pages[0].elements.push(text("dyn:live", "LIVE", 20));
        config.pages[1].elements.push(text("dyn:ghost", "GHOST", 220));
        let layers = DynamicEditLayers {
            main_canvas: false, pages: [true; 3], ghost_opacity: 0.25,
        };
        let render = |config: &crate::dynamic::DynamicConfig| {
            render_dynamic_edit_preview(
                project, &bundled_fonts_dir(), None, config, 0, layers,
            ).unwrap()
        };
        let first = render(&config);

        // Moving an element of the active page must repaint the active layer
        // while reusing the cached ghost stack.
        config.pages[0].elements[0].y = 100;
        let moved = render(&config);
        assert_ne!(first.rgb565, moved.rgb565);
        for y in 220..260 {
            assert_eq!(
                &first.rgb565[y * 480..(y + 1) * 480],
                &moved.rgb565[y * 480..(y + 1) * 480],
                "the ghost page must stay identical on a cache hit (row {y})"
            );
        }

        // Changing a ghost page must invalidate the cache.
        config.pages[1].elements[0].y = 250;
        let reg = render(&config);
        assert_ne!(
            first.rgb565[220 * 480..290 * 480].to_vec(),
            reg.rgb565[220 * 480..290 * 480].to_vec(),
            "a changed ghost page must not be served from the cache"
        );
    }

    #[test]
    fn chart_scales_every_sensor_kind_into_the_viewport() {
        // id, value, expected row of the newest sample in a 100 px tall chart
        let cases: &[(&str, f64, i32)] = &[
            ("cpu.usage", 54.0, 46),
            ("gpu0.usage", 54.0, 46),
            ("ram.used_pct", 54.0, 46),
            ("gpu0.vram_pct", 54.0, 46),
            ("cpu.temp", 54.0, 46),
            ("gpu0.temp", 54.0, 46),
            ("gpu0.hotspot", 54.0, 46),
            ("gpu0.clock", 2000.0, 20),
            ("gpu0.power", 1000.0, 20),
            ("gpu0.fan_rpm", 1000.0, 20),
            ("net.down_bps", 1000.0, 20),
            ("net.down_bytes", 1000.0, 20),
            ("uptime", 1000.0, 20),
        ];
        for (id, value, expected_row) in cases {
            let values = vec![*value; 20];
            let mut snapshot = SensorSnapshot::default();
            snapshot.values.insert((*id).to_owned(), SensorValue::new(
                id, Some(*value), format!("{value:.0}"),
            ));
            snapshot.set_history_for_test(id, values);
            let json = format!(
                r##"{{
                    "schema_version": 1, "name": "Scale", "author": "test",
                    "background": "#000000", "orientation": "portrait", "brightness": 80,
                    "elements": [{{
                        "id": "c", "type": "linegraph", "x": 0, "y": 0,
                        "w": 100, "h": 100, "z": 0, "visible": true,
                        "props": {{
                            "bind": "{id}",
                            "showXAxis": false, "showYAxis": false,
                            "axisWidth": 1, "lineWidth": 1,
                            "lineColor": "#00FF9C", "lineAlpha": 255
                        }}
                    }}]
                }}"##
            );
            let result = render_project_with_sensors(
                &json, &bundled_fonts_dir(), Some(&snapshot),
            ).unwrap();
            let line = rgb565(0, 255, 156);
            let pixel = result.rgb565[*expected_row as usize * 320 + 99];
            let above = result.rgb565[(*expected_row - 5) as usize * 320 + 99];
            assert_eq!(pixel, line, "{id} should draw at row {expected_row}");
            assert_ne!(above, line, "{id} should not be pinned to the top");
        }
    }

    #[test]
    fn image_alpha_is_composited_over_the_background() {
        use image::{DynamicImage, ImageBuffer, Rgba};
        let root = std::env::temp_dir().join(format!("rts-alpha-{}", std::process::id()));
        let images = root.join("Images");
        std::fs::create_dir_all(&images).unwrap();
        let mut buffer = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(3, 1);
        buffer.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        buffer.put_pixel(1, 0, Rgba([0, 0, 255, 128]));
        buffer.put_pixel(2, 0, Rgba([0, 0, 255, 0]));
        DynamicImage::ImageRgba8(buffer).save(images.join("alpha.png")).unwrap();

        let json = r##"{
            "schema_version": 1, "name": "Alpha", "author": "test",
            "background": "#FFFFFF", "orientation": "portrait", "brightness": 80,
            "elements": [{
                "id": "i", "type": "image", "x": 0, "y": 0, "w": 3, "h": 1,
                "z": 0, "visible": true,
                "props": { "path": "alpha.png", "fit": "stretch" }
            }]
        }"##;
        let result = render_project(json, root.to_str().unwrap()).unwrap();
        let channels = |index: usize| -> (u32, u32, u32) {
            let color = result.rgb565[index];
            (
                ((color >> 11) & 0x1F) as u32 * 255 / 31,
                ((color >> 5) & 0x3F) as u32 * 255 / 63,
                (color & 0x1F) as u32 * 255 / 31,
            )
        };
        assert_eq!(channels(0), (255, 0, 0));
        let (r, g, b) = channels(1);
        assert!((100..160).contains(&r), "r={r}");
        assert!((100..160).contains(&g), "g={g}");
        assert!(b > 240, "b={b}");
        assert_eq!(channels(2), (255, 255, 255));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn chart_axis_and_line_use_separate_colours_and_alpha() {
        let json = r##"{
            "schema_version": 1, "name": "ChartColours", "author": "test",
            "background": "#FFFFFF", "orientation": "portrait", "brightness": 80,
            "elements": [{
                "id": "c", "type": "linegraph", "x": 0, "y": 0, "w": 100, "h": 100,
                "z": 0, "visible": true,
                "props": {
                    "values": [50, 50, 50], "min": 0.0, "max": 100.0,
                    "axisColor": "#FF0000", "axisAlpha": 255,
                    "lineColor": "#0000FF", "lineAlpha": 128,
                    "showXAxis": true, "showYAxis": true,
                    "axisWidth": 1, "lineWidth": 2
                }
            }]
        }"##;
        let result = render_project(json, &bundled_fonts_dir()).unwrap();
        let channels = |index: usize| -> (u32, u32, u32) {
            let color = result.rgb565[index];
            (
                ((color >> 11) & 0x1F) as u32 * 255 / 31,
                ((color >> 5) & 0x3F) as u32 * 255 / 63,
                (color & 0x1F) as u32 * 255 / 31,
            )
        };
        let (ar, ag, ab) = channels(99 * 320 + 50); // bottom axis
        assert!(ar > 200 && ag < 60 && ab < 60, "axis=({ar},{ag},{ab})");
        let (lr, lg, lb) = channels(50 * 320 + 94); // flat chart line
        assert!(lb > 150 && lr > 0 && lg > 0, "line=({lr},{lg},{lb})");
    }

    #[test]
    fn image_widget_alpha_is_applied_on_top_of_png_alpha() {
        use image::{DynamicImage, ImageBuffer, Rgba};
        let root = std::env::temp_dir().join(format!("rts-widget-alpha-{}", std::process::id()));
        let images = root.join("Images");
        std::fs::create_dir_all(&images).unwrap();
        let mut buffer = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(1, 1);
        buffer.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
        DynamicImage::ImageRgba8(buffer).save(images.join("solid.png")).unwrap();

        let json = r##"{
            "schema_version": 1, "name": "WidgetAlpha", "author": "test",
            "background": "#FFFFFF", "orientation": "portrait", "brightness": 80,
            "elements": [{
                "id": "i", "type": "image", "x": 0, "y": 0, "w": 1, "h": 1,
                "z": 0, "visible": true,
                "props": { "path": "solid.png", "fit": "stretch", "alpha": 128 }
            }]
        }"##;
        let result = render_project(json, root.to_str().unwrap()).unwrap();
        let color = result.rgb565[0];
        let r = ((color >> 11) & 0x1F) as u32 * 255 / 31;
        let g = ((color >> 5) & 0x3F) as u32 * 255 / 63;
        assert_eq!(r, 255);
        assert!((100..160).contains(&g), "g={g}");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn chart_samples_use_a_fixed_twenty_slot_grid() {
        assert_eq!(chart_x(0, CHART_POINTS, 200), 0);
        assert_eq!(chart_x(19, CHART_POINTS, 200), 199);
        assert_eq!(chart_x(0, 2, 200), 189);
        assert_eq!(chart_x(1, 2, 200), 199);
    }

    #[test]
    fn chart_y_max_follows_sensor_kind() {
        assert_eq!(chart_y_max("cpu.usage", &[42.0], None, 0.0), 100.0);
        assert_eq!(chart_y_max("ram.used_pct", &[42.0], None, 0.0), 100.0);
        assert_eq!(chart_y_max("cpu.temp", &[45.0], None, 0.0), 100.0);
        assert_eq!(chart_y_max("net.down_bps", &[1200.0], None, 0.0), 1500.0);
        assert_eq!(chart_y_max("cpu.temp", &[45.0], Some(80.0), 0.0), 80.0);
    }

    #[test]
    fn datetime_placeholders_use_the_supplied_format() {
        use chrono::TimeZone;
        let now = Local.with_ymd_and_hms(2026, 11, 28, 14, 46, 52).single().unwrap();
        assert_eq!(
            resolve_datetime_placeholders("{time:hh:mm:ss}", &now),
            "14:46:52"
        );
        assert_eq!(
            resolve_datetime_placeholders("{date:yyyy-MM-dd}", &now),
            "2026-11-28"
        );
        assert_eq!(
            resolve_datetime_placeholders("{time:%H:%M}", &now),
            "14:46"
        );
        assert_eq!(
            resolve_datetime_placeholders("{time:hh:mm} / {date:dd.MM}", &now),
            "14:46 / 28.11"
        );
        assert_eq!(
            resolve_datetime_placeholders("{cpu.temp} {time:nope}", &now),
            "{cpu.temp} {time:nope}"
        );
    }

    #[test]
    fn framebuffer_converts_to_bgra() {
        let mut frame = Framebuffer::new(rgb565(255, 0, 0), 320, 480);
        assert_eq!(frame.get(0, 0), 0xF800);
        frame.fill_rect(0, 0, 2, 1, rgb565(0, 0, 255));
        let bgra = frame.to_bgra();
        assert_eq!(&bgra[0..4], &[255, 0, 0, 255]);
        assert_eq!(&bgra[4..8], &[255, 0, 0, 255]);
        assert_eq!(&bgra[8..12], &[0, 0, 255, 255]);
    }

    #[test]
    fn render_project_draws_text_and_shapes() {
        let json = r##"{
            "schema_version": 1,
            "name": "Render test",
            "background": "#FFFFFF",
            "orientation": "portrait",
            "brightness": 80,
            "elements": [
                { "id": "bg", "type": "rect", "x": 10, "y": 10, "w": 40, "h": 20,
                  "z": 0, "visible": true, "locked": false,
                  "props": { "color": "#000000" } },
                { "id": "label", "type": "text", "x": 60, "y": 20, "w": 120, "h": 30,
                  "z": 1, "visible": true, "locked": false,
                  "props": { "text": "CPU", "size": 20, "color": "#000000" } }
            ]
        }"##;

        let result = render_project(json, &bundled_fonts_dir()).unwrap();
        assert_eq!(result.rgb565.len(), 320 * 480);
        assert_eq!(result.bgra.len(), 320 * 480 * 4);

        // Solid rectangle: black at (10,10), white far away.
        assert_ne!(result.rgb565[10 * 320 + 10], 0xFFFF);
        assert_eq!(result.rgb565[100 * 320 + 300], 0xFFFF);

        // Text produced at least one dark pixel in its box.
        let dark = (20..50).flat_map(|y| (60..180).map(move |x| (x, y)))
            .any(|(x, y)| result.rgb565[y * 320 + x] != 0xFFFF);
        assert!(dark, "text rendering produced no pixels");
    }
}
