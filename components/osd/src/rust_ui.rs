use serde::{Deserialize, Serialize};

/// Default logical height (in pixels) of the pure-Rust OSD overlay pill surface.
pub const OSD_PILL_HEIGHT_PX: u32 = 64;

/// Minimum permitted logical height (in pixels) for the pure-Rust OSD overlay pill surface.
pub const MIN_OSD_PILL_HEIGHT_PX: u32 = 40;

/// Timing and buffer metrics returned by [`benchmark_osd_rasterization`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RustUiBenchmarkReport {
    pub backend: String,
    pub frames: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub pixel_bytes: usize,
    pub total_us: u128,
    pub avg_us_per_frame: f64,
}

#[cfg(feature = "rust-ui")]
mod imp {
    use std::hint::black_box;
    use std::io::{self, BufReader, ErrorKind};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use std::thread;
    use std::time::{Duration, Instant};

    use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
    use smithay_client_toolkit::output::{OutputHandler, OutputState};
    use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
    use smithay_client_toolkit::shell::wlr_layer::{
        Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
        LayerSurfaceConfigure,
    };
    use smithay_client_toolkit::shell::WaylandSurface;
    use smithay_client_toolkit::shm::slot::SlotPool;
    use smithay_client_toolkit::shm::{Shm, ShmHandler};
    use smithay_client_toolkit::{
        delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
        registry_handlers,
    };
    use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};
    use wayland_client::backend::WaylandError;
    use wayland_client::globals::registry_queue_init;
    use wayland_client::protocol::{wl_output, wl_shm, wl_surface};
    use wayland_client::{Connection, QueueHandle};

    use super::{RustUiBenchmarkReport, MIN_OSD_PILL_HEIGHT_PX, OSD_PILL_HEIGHT_PX};
    use crate::ui::{
        present_osd_event, run_compositor_ipc_session_loop_with_backoff, OsdPresentation,
        IPC_RECONNECT_INITIAL_MS, IPC_RECONNECT_MAX_MS, OSD_NAMESPACE,
    };
    use crate::{
        parse_osd_envelope_line, read_bounded_line, OsdConfig, OsdDisplayState, OsdError, OsdEvent,
        OsdSocketServer, MAX_OSD_LINE_BYTES, MIN_OSD_WIDTH_PX,
    };

    const PILL_BG: (u8, u8, u8) = (0x18, 0x1a, 0x1f);
    const PILL_BORDER_NORMAL: (u8, u8, u8) = (0x35, 0x3b, 0x45);
    const PILL_BORDER_ALERT: (u8, u8, u8) = (0xf3, 0x8b, 0xa8);
    pub(super) const TEXT_TITLE_NORMAL: (u8, u8, u8) = (0xe6, 0xe9, 0xef);
    pub(super) const TEXT_VALUE_NORMAL: (u8, u8, u8) = (0xb7, 0xc0, 0xcf);
    const TEXT_MUTED: (u8, u8, u8) = (0xa6, 0xad, 0xc8);
    const TEXT_ALERT: (u8, u8, u8) = (0xf3, 0x8b, 0xa8);
    const PROGRESS_TROUGH: (u8, u8, u8) = (0x28, 0x2d, 0x36);
    const PROGRESS_FILL_NORMAL: (u8, u8, u8) = (0x7a, 0xa2, 0xf7);
    const PROGRESS_FILL_MUTED: (u8, u8, u8) = (0x6c, 0x70, 0x86);
    const PROGRESS_FILL_ALERT: (u8, u8, u8) = (0xf3, 0x8b, 0xa8);

    pub(super) const PAD_X: u32 = 14;
    const GLYPH_W: u32 = 5;
    const GLYPH_H: u32 = 7;
    pub(super) const GLYPH_ADVANCE: u32 = 6;

    fn color_rgb((r, g, b): (u8, u8, u8)) -> Color {
        Color::from_rgba8(r, g, b, 0xff)
    }

    fn build_rounded_rect(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
        if w <= 0.0 || h <= 0.0 {
            return None;
        }
        let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
        let mut pb = PathBuilder::new();
        if r <= 0.0 {
            pb.push_rect(Rect::from_xywh(x, y, w, h)?);
            return pb.finish();
        }
        // Standard cubic Bezier quarter-circle control offset (kappa ~ 0.55228475).
        let k = r * 0.552_284_8;
        let right = x + w;
        let bottom = y + h;

        pb.move_to(x + r, y);
        pb.line_to(right - r, y);
        pb.cubic_to(right - r + k, y, right, y + r - k, right, y + r);
        pb.line_to(right, bottom - r);
        pb.cubic_to(
            right,
            bottom - r + k,
            right - r + k,
            bottom,
            right - r,
            bottom,
        );
        pb.line_to(x + r, bottom);
        pb.cubic_to(x + r - k, bottom, x, bottom - r + k, x, bottom - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
        pb.finish()
    }

    /// Returns a 5x7 bitmap (7 rows, bits 4..=0 from left to right) for printable ASCII.
    fn glyph_5x7(ch: char) -> [u8; 7] {
        match ch.to_ascii_uppercase() {
            ' ' => [0, 0, 0, 0, 0, 0, 0],
            '!' => [
                0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100,
            ],
            '%' => [
                0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011,
            ],
            '+' => [
                0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000,
            ],
            '-' => [
                0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000,
            ],
            '.' => [
                0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100,
            ],
            '/' => [
                0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000,
            ],
            ':' => [
                0b00000, 0b01100, 0b01100, 0b00000, 0b01100, 0b01100, 0b00000,
            ],
            '_' => [
                0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111,
            ],
            '(' => [
                0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010,
            ],
            ')' => [
                0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000,
            ],
            '0' => [
                0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
            ],
            '1' => [
                0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
            ],
            '2' => [
                0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111,
            ],
            '3' => [
                0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110,
            ],
            '4' => [
                0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
            ],
            '5' => [
                0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
            ],
            '6' => [
                0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
            ],
            '7' => [
                0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
            ],
            '8' => [
                0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
            ],
            '9' => [
                0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
            ],
            'A' => [
                0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
            ],
            'B' => [
                0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110,
            ],
            'C' => [
                0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110,
            ],
            'D' => [
                0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100,
            ],
            'E' => [
                0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111,
            ],
            'F' => [
                0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000,
            ],
            'G' => [
                0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110,
            ],
            'H' => [
                0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001,
            ],
            'I' => [
                0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
            ],
            'J' => [
                0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100,
            ],
            'K' => [
                0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001,
            ],
            'L' => [
                0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111,
            ],
            'M' => [
                0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001,
            ],
            'N' => [
                0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001,
            ],
            'O' => [
                0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
            ],
            'P' => [
                0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000,
            ],
            'Q' => [
                0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101,
            ],
            'R' => [
                0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001,
            ],
            'S' => [
                0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110,
            ],
            'T' => [
                0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100,
            ],
            'U' => [
                0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110,
            ],
            'V' => [
                0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100,
            ],
            'W' => [
                0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001,
            ],
            'X' => [
                0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001,
            ],
            'Y' => [
                0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100,
            ],
            'Z' => [
                0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111,
            ],
            _ => [
                0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111,
            ],
        }
    }

    pub(super) fn text_width_px(text: &str, scale: u32) -> u32 {
        let count = text.chars().count() as u32;
        if count == 0 {
            return 0;
        }
        (count * GLYPH_ADVANCE - 1) * scale
    }

    struct TextPlacement {
        start_x: u32,
        start_y: u32,
        max_x: u32,
        scale: u32,
    }

    fn draw_text_clipped(
        pixmap: &mut Pixmap,
        text: &str,
        placement: TextPlacement,
        rgb: (u8, u8, u8),
    ) {
        let width = pixmap.width();
        let height = pixmap.height();
        let data = pixmap.data_mut();
        let clip_x = placement.max_x.min(width);
        let scale = placement.scale;
        let mut cursor_x = placement.start_x;

        for ch in text.chars() {
            let glyph_end_x = cursor_x.saturating_add(GLYPH_W * scale);
            if glyph_end_x > clip_x {
                break;
            }
            let rows = glyph_5x7(ch);
            for (row_idx, row_bits) in rows.iter().enumerate() {
                for col_idx in 0..GLYPH_W {
                    let mask = 1u8 << (GLYPH_W - 1 - col_idx);
                    if (row_bits & mask) == 0 {
                        continue;
                    }
                    let base_x = cursor_x + col_idx * scale;
                    let base_y = placement.start_y + (row_idx as u32) * scale;
                    for dy in 0..scale {
                        let py = base_y + dy;
                        if py >= height {
                            continue;
                        }
                        for dx in 0..scale {
                            let px = base_x + dx;
                            if px >= clip_x {
                                continue;
                            }
                            let offset = ((py * width + px) * 4) as usize;
                            data[offset] = rgb.0;
                            data[offset + 1] = rgb.1;
                            data[offset + 2] = rgb.2;
                            data[offset + 3] = 0xff;
                        }
                    }
                }
            }
            cursor_x = cursor_x.saturating_add(GLYPH_ADVANCE * scale);
        }
    }

    /// Renders an [`OsdPresentation`] into Wayland `wl_shm::Format::Argb8888` (little-endian BGRA)
    /// bytes using `tiny-skia` and a zero-dependency 5x7 ASCII pixel font.
    pub fn render_osd_pill_argb8888(
        presentation: &OsdPresentation,
        width_px: u32,
        height_px: u32,
    ) -> Result<Vec<u8>, OsdError> {
        let min_width = MIN_OSD_WIDTH_PX as u32;
        if width_px < min_width {
            return Err(OsdError::Validation(format!(
                "width_px ({width_px}) must be >= {min_width}"
            )));
        }
        if height_px < MIN_OSD_PILL_HEIGHT_PX {
            return Err(OsdError::Validation(format!(
                "height_px ({height_px}) must be >= {MIN_OSD_PILL_HEIGHT_PX}"
            )));
        }

        let mut pixmap = Pixmap::new(width_px, height_px).ok_or_else(|| {
            OsdError::Validation(format!(
                "failed to allocate tiny-skia pixmap for {width_px}x{height_px}"
            ))
        })?;

        let is_muted =
            presentation.muted_or_alert && presentation.value_label.eq_ignore_ascii_case("muted");
        let is_alert = presentation.muted_or_alert && !is_muted;

        let border_rgb = if is_alert {
            PILL_BORDER_ALERT
        } else {
            PILL_BORDER_NORMAL
        };
        let title_rgb = if is_muted {
            TEXT_MUTED
        } else {
            TEXT_TITLE_NORMAL
        };
        let value_rgb = if is_muted {
            TEXT_MUTED
        } else if is_alert {
            TEXT_ALERT
        } else {
            TEXT_VALUE_NORMAL
        };
        let progress_rgb = if is_muted {
            PROGRESS_FILL_MUTED
        } else if is_alert {
            PROGRESS_FILL_ALERT
        } else {
            PROGRESS_FILL_NORMAL
        };

        // 1. Rounded pill background + 1px border matching OSD_CSS.
        if let Some(bg_path) = build_rounded_rect(
            0.5,
            0.5,
            width_px as f32 - 1.0,
            height_px as f32 - 1.0,
            10.0,
        ) {
            let mut fill_paint = Paint::default();
            fill_paint.set_color(color_rgb(PILL_BG));
            fill_paint.anti_alias = true;
            pixmap.fill_path(
                &bg_path,
                &fill_paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );

            let mut stroke_paint = Paint::default();
            stroke_paint.set_color(color_rgb(border_rgb));
            stroke_paint.anti_alias = true;
            let stroke = Stroke {
                width: 1.0,
                ..Stroke::default()
            };
            pixmap.stroke_path(
                &bg_path,
                &stroke_paint,
                &stroke,
                Transform::identity(),
                None,
            );
        }

        // 2. Built-in 5x7 ASCII text for title (left) and value_label (right), clipped inside padding.
        let inner_left = PAD_X;
        let inner_right = width_px.saturating_sub(PAD_X);
        let usable_w = inner_right.saturating_sub(inner_left);

        let gap_2x = 12;
        let needed_2x = text_width_px(&presentation.title, 2)
            .saturating_add(text_width_px(&presentation.value_label, 2))
            .saturating_add(gap_2x);
        let scale = if height_px >= 48 && needed_2x <= usable_w {
            2
        } else {
            1
        };

        let text_h = GLYPH_H * scale;
        let has_progress = presentation.progress_fraction.is_some();
        let text_y = if has_progress {
            12.min(height_px.saturating_sub(text_h + 16))
        } else {
            height_px.saturating_sub(text_h) / 2
        };

        let title_w = text_width_px(&presentation.title, scale);
        let value_w = text_width_px(&presentation.value_label, scale);
        let min_gap = 6 * scale;
        let reserved_title_w = title_w.min(usable_w / 2);
        let max_value_w = usable_w.saturating_sub(reserved_title_w.saturating_add(min_gap));
        let value_start_x = inner_right.saturating_sub(value_w.min(max_value_w));
        let title_max_x = value_start_x.saturating_sub(min_gap).max(inner_left);

        draw_text_clipped(
            &mut pixmap,
            &presentation.title,
            TextPlacement {
                start_x: inner_left,
                start_y: text_y,
                max_x: title_max_x,
                scale,
            },
            title_rgb,
        );
        draw_text_clipped(
            &mut pixmap,
            &presentation.value_label,
            TextPlacement {
                start_x: value_start_x,
                start_y: text_y,
                max_x: inner_right,
                scale,
            },
            value_rgb,
        );

        // 3. Optional progress trough and fill bar matching OSD_CSS.
        if let Some(raw_frac) = presentation.progress_fraction {
            let frac = if raw_frac.is_finite() {
                raw_frac.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let bar_h = 6.0_f32;
            let bar_y = (height_px as f32 - 14.0 - bar_h).max((text_y + text_h + 6) as f32);
            let bar_x = inner_left as f32;
            let bar_w = usable_w as f32;

            if let Some(trough_path) = build_rounded_rect(bar_x, bar_y, bar_w, bar_h, 3.0) {
                let mut trough_paint = Paint::default();
                trough_paint.set_color(color_rgb(PROGRESS_TROUGH));
                trough_paint.anti_alias = true;
                pixmap.fill_path(
                    &trough_path,
                    &trough_paint,
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }

            let fill_w = (bar_w * frac as f32).round();
            if fill_w >= 1.0 {
                if let Some(fill_path) = build_rounded_rect(bar_x, bar_y, fill_w, bar_h, 3.0) {
                    let mut fill_paint = Paint::default();
                    fill_paint.set_color(color_rgb(progress_rgb));
                    fill_paint.anti_alias = true;
                    pixmap.fill_path(
                        &fill_path,
                        &fill_paint,
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }

        // 4. Convert premultiplied RGBA -> Wayland wl_shm::Format::Argb8888 (little-endian BGRA).
        let rgba = pixmap.data();
        let expected_len = (width_px as usize) * (height_px as usize) * 4;
        let mut bgra = Vec::with_capacity(expected_len);
        for px in rgba.as_chunks::<4>().0 {
            bgra.push(px[2]);
            bgra.push(px[1]);
            bgra.push(px[0]);
            bgra.push(px[3]);
        }

        Ok(bgra)
    }

    /// Runs a deterministic offline rasterization microbenchmark over `frames` consecutive frames.
    pub fn benchmark_osd_rasterization(
        presentation: &OsdPresentation,
        width_px: u32,
        height_px: u32,
        frames: u32,
    ) -> Result<RustUiBenchmarkReport, OsdError> {
        if frames == 0 {
            return Err(OsdError::Validation(
                "benchmark frames must be >= 1".to_owned(),
            ));
        }

        let started = Instant::now();
        let mut pixel_bytes = 0usize;
        for _ in 0..frames {
            let rendered = render_osd_pill_argb8888(presentation, width_px, height_px)?;
            pixel_bytes = rendered.len();
            black_box(&rendered);
        }
        let elapsed = started.elapsed();
        let total_us = elapsed.as_micros();
        let avg_us_per_frame = (elapsed.as_secs_f64() * 1_000_000.0) / f64::from(frames);

        Ok(RustUiBenchmarkReport {
            backend: "rust-sctk-tiny-skia".to_owned(),
            frames,
            width_px,
            height_px,
            pixel_bytes,
            total_us,
            avg_us_per_frame,
        })
    }

    struct RustOsdWaylandState {
        registry_state: RegistryState,
        output_state: OutputState,
        shm: Shm,
        pool: SlotPool,
        layer: LayerSurface,
        width: u32,
        height: u32,
        configured: bool,
        mapped: bool,
        closed: bool,
        active_presentation: Option<OsdPresentation>,
    }

    impl RustOsdWaylandState {
        fn present(&mut self, presentation: &OsdPresentation) -> Result<(), OsdError> {
            self.active_presentation = Some(presentation.clone());
            if !self.configured {
                return Ok(());
            }
            self.render_and_commit(presentation)
        }

        fn render_and_commit(&mut self, presentation: &OsdPresentation) -> Result<(), OsdError> {
            let width = self.width.max(MIN_OSD_WIDTH_PX as u32);
            let height = self.height.max(MIN_OSD_PILL_HEIGHT_PX);
            let pixels = render_osd_pill_argb8888(presentation, width, height)?;
            let stride = (width * 4) as i32;

            let (buffer, canvas) = self
                .pool
                .create_buffer(
                    width as i32,
                    height as i32,
                    stride,
                    wl_shm::Format::Argb8888,
                )
                .map_err(|err| {
                    OsdError::Io(io::Error::other(format!("SHM buffer error: {err}")))
                })?;

            let copy_len = canvas.len().min(pixels.len());
            canvas[..copy_len].copy_from_slice(&pixels[..copy_len]);

            self.layer
                .wl_surface()
                .damage_buffer(0, 0, width as i32, height as i32);
            buffer.attach_to(self.layer.wl_surface()).map_err(|err| {
                OsdError::Io(io::Error::other(format!("buffer attach error: {err}")))
            })?;
            self.layer.commit();
            self.mapped = true;
            Ok(())
        }

        fn unmap(&mut self) {
            self.active_presentation = None;
            if self.mapped {
                self.layer.wl_surface().attach(None, 0, 0);
                self.layer.commit();
                self.mapped = false;
            }
        }
    }

    impl CompositorHandler for RustOsdWaylandState {
        fn scale_factor_changed(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _surface: &wl_surface::WlSurface,
            _new_factor: i32,
        ) {
        }

        fn transform_changed(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _surface: &wl_surface::WlSurface,
            _new_transform: wl_output::Transform,
        ) {
        }

        fn frame(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _surface: &wl_surface::WlSurface,
            _time: u32,
        ) {
        }

        fn surface_enter(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _surface: &wl_surface::WlSurface,
            _output: &wl_output::WlOutput,
        ) {
        }

        fn surface_leave(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _surface: &wl_surface::WlSurface,
            _output: &wl_output::WlOutput,
        ) {
        }
    }

    impl OutputHandler for RustOsdWaylandState {
        fn output_state(&mut self) -> &mut OutputState {
            &mut self.output_state
        }

        fn new_output(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _output: wl_output::WlOutput,
        ) {
        }

        fn update_output(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _output: wl_output::WlOutput,
        ) {
        }

        fn output_destroyed(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _output: wl_output::WlOutput,
        ) {
        }
    }

    impl LayerShellHandler for RustOsdWaylandState {
        fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {
            self.closed = true;
        }

        fn configure(
            &mut self,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
            _layer: &LayerSurface,
            configure: LayerSurfaceConfigure,
            _serial: u32,
        ) {
            if configure.new_size.0 >= MIN_OSD_WIDTH_PX as u32 {
                self.width = configure.new_size.0;
            }
            if configure.new_size.1 >= MIN_OSD_PILL_HEIGHT_PX {
                self.height = configure.new_size.1;
            }
            self.configured = true;
            if let Some(pres) = self.active_presentation.clone() {
                let _ = self.render_and_commit(&pres);
            }
        }
    }

    impl ShmHandler for RustOsdWaylandState {
        fn shm_state(&mut self) -> &mut Shm {
            &mut self.shm
        }
    }

    impl ProvidesRegistryState for RustOsdWaylandState {
        fn registry(&mut self) -> &mut RegistryState {
            &mut self.registry_state
        }

        registry_handlers![OutputState];
    }

    delegate_compositor!(RustOsdWaylandState);
    delegate_output!(RustOsdWaylandState);
    delegate_shm!(RustOsdWaylandState);
    delegate_layer!(RustOsdWaylandState);
    delegate_registry!(RustOsdWaylandState);

    /// Runs the pure-Rust `zwlr_layer_shell_v1` + `tiny-skia` SHM transient OSD daemon.
    pub fn run_rust_ui_osd_daemon(
        config: OsdConfig,
        osd_socket: PathBuf,
        compositor_socket: Option<PathBuf>,
        read_stdin: bool,
    ) -> Result<(), OsdError> {
        config.validate()?;

        let effective_width = config.width_px.max(MIN_OSD_WIDTH_PX);
        let width_u32 = effective_width as u32;
        let height_u32 = OSD_PILL_HEIGHT_PX;
        let hide_timeout_ms = config.hide_timeout_ms;

        let conn = Connection::connect_to_env().map_err(|err| {
            OsdError::Io(io::Error::other(format!("Wayland connect failed: {err}")))
        })?;
        let (globals, mut event_queue) = registry_queue_init::<RustOsdWaylandState>(&conn)
            .map_err(|err| {
                OsdError::Io(io::Error::other(format!(
                    "Wayland registry init failed: {err}"
                )))
            })?;
        let qh = event_queue.handle();

        let compositor = CompositorState::bind(&globals, &qh).map_err(|err| {
            OsdError::Io(io::Error::other(format!(
                "wl_compositor unavailable: {err}"
            )))
        })?;
        let layer_shell = LayerShell::bind(&globals, &qh).map_err(|err| {
            OsdError::Io(io::Error::other(format!(
                "zwlr_layer_shell_v1 unavailable: {err}"
            )))
        })?;
        let shm = Shm::bind(&globals, &qh)
            .map_err(|err| OsdError::Io(io::Error::other(format!("wl_shm unavailable: {err}"))))?;

        let surface = compositor.create_surface(&qh);
        let layer = layer_shell.create_layer_surface(
            &qh,
            surface,
            Layer::Overlay,
            Some(OSD_NAMESPACE),
            None,
        );
        layer.set_anchor(Anchor::BOTTOM);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        layer.set_margin(0, 0, config.margin_bottom_px, 0);
        layer.set_size(width_u32, height_u32);
        layer.commit();

        let pool_size = (width_u32 as usize) * (height_u32 as usize) * 4 * 2;
        let pool = SlotPool::new(pool_size, &shm).map_err(|err| {
            OsdError::Io(io::Error::other(format!("SHM SlotPool init failed: {err}")))
        })?;

        let mut wayland_state = RustOsdWaylandState {
            registry_state: RegistryState::new(&globals),
            output_state: OutputState::new(&globals, &qh),
            shm,
            pool,
            layer,
            width: width_u32,
            height: height_u32,
            configured: false,
            mapped: false,
            closed: false,
            active_presentation: None,
        };

        let (tx, rx) = mpsc::channel::<OsdEvent>();

        let server = OsdSocketServer::bind(&osd_socket)?;
        let tx_socket = tx.clone();
        let _socket_handle = server.spawn_reader(move |envelope| {
            let _ = tx_socket.send(envelope.event);
        });

        let stop_ipc = Arc::new(AtomicBool::new(false));
        if config.subscribe_compositor_ipc {
            if let Some(comp_sock) = compositor_socket {
                let tx_comp = tx.clone();
                let stop_for_thread = Arc::clone(&stop_ipc);
                let _ = thread::Builder::new()
                    .name("tycho-osd-compositor-ipc".to_owned())
                    .spawn(move || {
                        run_compositor_ipc_session_loop_with_backoff(
                            &comp_sock,
                            &stop_for_thread,
                            Duration::from_millis(IPC_RECONNECT_INITIAL_MS),
                            Duration::from_millis(IPC_RECONNECT_MAX_MS),
                            move |event| tx_comp.send(event).is_ok(),
                        );
                    });
            }
        }

        if read_stdin {
            let tx_stdin = tx;
            let _ = thread::Builder::new()
                .name("tycho-osd-stdin".to_owned())
                .spawn(move || {
                    let stdin = io::stdin();
                    let mut reader = BufReader::new(stdin.lock());
                    while let Ok(Some(line)) = read_bounded_line(&mut reader, MAX_OSD_LINE_BYTES) {
                        if line.trim().is_empty() {
                            continue;
                        }
                        if let Ok(envelope) = parse_osd_envelope_line(&line) {
                            if tx_stdin.send(envelope.event).is_err() {
                                return;
                            }
                        }
                    }
                });
        }

        let started = Instant::now();
        let mut display_state = OsdDisplayState::new();

        while !wayland_state.closed {
            event_queue
                .dispatch_pending(&mut wayland_state)
                .map_err(|err| OsdError::Io(io::Error::other(err.to_string())))?;
            event_queue
                .flush()
                .map_err(|err| OsdError::Io(io::Error::other(err.to_string())))?;

            if let Some(guard) = event_queue.prepare_read() {
                match guard.read() {
                    Ok(_) => {
                        event_queue
                            .dispatch_pending(&mut wayland_state)
                            .map_err(|err| OsdError::Io(io::Error::other(err.to_string())))?;
                    }
                    Err(WaylandError::Io(err)) if err.kind() == ErrorKind::WouldBlock => {}
                    Err(err) => {
                        stop_ipc.store(true, Ordering::Release);
                        return Err(OsdError::Io(io::Error::other(err.to_string())));
                    }
                }
            }

            let mut latest_event = match rx.recv_timeout(Duration::from_millis(25)) {
                Ok(event) => Some(event),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            while let Ok(event) = rx.try_recv() {
                latest_event = Some(event);
            }

            let now_ms = started.elapsed().as_millis() as u64;
            if let Some(event) = latest_event {
                let applied = display_state.apply_event(event, now_ms, hide_timeout_ms);
                let pres = present_osd_event(applied, effective_width);
                wayland_state.present(&pres)?;
            } else if display_state.tick_expire(now_ms) {
                wayland_state.unmap();
            }
        }

        stop_ipc.store(true, Ordering::Release);
        Ok(())
    }
}

#[cfg(feature = "rust-ui")]
pub use imp::{benchmark_osd_rasterization, render_osd_pill_argb8888, run_rust_ui_osd_daemon};

/// Fallback when compiled without the `rust-ui` feature.
#[cfg(not(feature = "rust-ui"))]
pub fn benchmark_osd_rasterization(
    _presentation: &crate::ui::OsdPresentation,
    _width_px: u32,
    _height_px: u32,
    _frames: u32,
) -> Result<RustUiBenchmarkReport, crate::OsdError> {
    Err(crate::OsdError::Validation(
        "tycho-osd was built without the `rust-ui` feature".to_owned(),
    ))
}

/// Fallback when compiled without the `rust-ui` feature.
#[cfg(not(feature = "rust-ui"))]
pub fn run_rust_ui_osd_daemon(
    _config: crate::OsdConfig,
    _osd_socket: std::path::PathBuf,
    _compositor_socket: Option<std::path::PathBuf>,
    _read_stdin: bool,
) -> Result<(), crate::OsdError> {
    Err(crate::OsdError::Validation(
        "tycho-osd was built without the `rust-ui` feature".to_owned(),
    ))
}

#[cfg(all(test, feature = "rust-ui"))]
mod tests {
    use super::*;
    use crate::ui::present_osd_event;
    use crate::{OsdError, OsdEvent, MIN_OSD_WIDTH_PX};

    #[test]
    fn osd_rust_ui_renders_narrow_long_text_alert_and_benchmark() {
        let width = MIN_OSD_WIDTH_PX as u32;
        let height = OSD_PILL_HEIGHT_PX;
        let expected_len = (width * height * 4) as usize;

        // 1. Volume with progress bar at narrow 240x64.
        let vol_pres = present_osd_event(
            &OsdEvent::Volume {
                volume_pct: 75,
                muted: false,
            },
            MIN_OSD_WIDTH_PX,
        );
        let vol_buf =
            render_osd_pill_argb8888(&vol_pres, width, height).expect("render normal volume");
        assert_eq!(vol_buf.len(), expected_len);
        // Verify non-zero pill background, text, and progress accent pixels (#7aa2f7 -> BGRA 0xf7, 0xa2, 0x7a, 0xff).
        assert!(vol_buf.iter().any(|&b| b != 0));
        assert!(vol_buf
            .as_chunks::<4>()
            .0
            .contains(&[0xf7, 0xa2, 0x7a, 0xff]));
        assert!(vol_buf
            .as_chunks::<4>()
            .0
            .contains(&[0xef, 0xe9, 0xe6, 0xff]));

        // 2. Muted volume produces distinct output with muted text color (#a6adc8 -> BGRA 0xc8, 0xad, 0xa6, 0xff).
        let muted_pres = present_osd_event(
            &OsdEvent::Volume {
                volume_pct: 60,
                muted: true,
            },
            MIN_OSD_WIDTH_PX,
        );
        let muted_buf =
            render_osd_pill_argb8888(&muted_pres, width, height).expect("render muted volume");
        assert_eq!(muted_buf.len(), expected_len);
        assert_ne!(vol_buf, muted_buf);
        assert!(muted_buf
            .as_chunks::<4>()
            .0
            .contains(&[0xc8, 0xad, 0xa6, 0xff]));

        // 3. Caps Lock alert with long text at narrow 240x64 safely clips and renders alert pixels (#f38ba8 -> BGRA 0xa8, 0x8b, 0xf3, 0xff).
        let mut caps_alert =
            present_osd_event(&OsdEvent::CapsLock { active: true }, MIN_OSD_WIDTH_PX);
        caps_alert.value_label = "ON — ".to_owned() + &"LONGTEXT".repeat(12);
        let alert_buf = render_osd_pill_argb8888(&caps_alert, width, height)
            .expect("render caps lock alert with long text");
        assert_eq!(alert_buf.len(), expected_len);
        assert_ne!(vol_buf, alert_buf);
        assert!(alert_buf
            .as_chunks::<4>()
            .0
            .contains(&[0xa8, 0x8b, 0xf3, 0xff]));

        // 4. Reject invalid narrow dimensions (< 240 width or < 40 height).
        assert!(matches!(
            render_osd_pill_argb8888(&vol_pres, width - 1, height),
            Err(OsdError::Validation(_))
        ));
        assert!(matches!(
            render_osd_pill_argb8888(&vol_pres, width, MIN_OSD_PILL_HEIGHT_PX - 1),
            Err(OsdError::Validation(_))
        ));

        // 5. Offline rasterization benchmark for 10 frames (and rejection of 0 frames).
        let report =
            benchmark_osd_rasterization(&vol_pres, width, height, 10).expect("benchmark 10 frames");
        assert_eq!(report.backend, "rust-sctk-tiny-skia");
        assert_eq!(report.frames, 10);
        assert_eq!(report.width_px, width);
        assert_eq!(report.height_px, height);
        assert_eq!(report.pixel_bytes, expected_len);
        assert!(report.avg_us_per_frame >= 0.0);

        assert!(matches!(
            benchmark_osd_rasterization(&vol_pres, width, height, 0),
            Err(OsdError::Validation(_))
        ));
    }

    fn rgb_to_bgra((r, g, b): (u8, u8, u8)) -> [u8; 4] {
        [b, g, r, 0xff]
    }

    fn scan_color_x_bounds(
        buf: &[u8],
        width: u32,
        height: u32,
        bgra: [u8; 4],
    ) -> Option<(u32, u32)> {
        let mut min_x: Option<u32> = None;
        let mut max_x: Option<u32> = None;
        for y in 0..height {
            for x in 0..width {
                let offset = ((y * width + x) * 4) as usize;
                if buf[offset..offset + 4] == bgra {
                    min_x = Some(min_x.map_or(x, |cur| cur.min(x)));
                    max_x = Some(max_x.map_or(x, |cur| cur.max(x)));
                }
            }
        }
        min_x.zip(max_x)
    }

    fn has_color_in_column(buf: &[u8], width: u32, height: u32, x: u32, bgra: [u8; 4]) -> bool {
        (0..height).any(|y| {
            let offset = ((y * width + x) * 4) as usize;
            buf[offset..offset + 4] == bgra
        })
    }

    #[test]
    fn osd_rust_ui_media_play_pause_and_long_value_bounds() {
        let height = OSD_PILL_HEIGHT_PX;
        let title_bgra = rgb_to_bgra(imp::TEXT_TITLE_NORMAL);
        let value_bgra = rgb_to_bgra(imp::TEXT_VALUE_NORMAL);

        // 1. Short title ("Media") + "play-pause" (118px at scale 2) renders unclipped at 240x64 and 260x64.
        for width in [240u32, 260u32] {
            let pres = present_osd_event(
                &OsdEvent::Media {
                    action: "play-pause".to_owned(),
                },
                width as i32,
            );
            assert_eq!(pres.title, "Media");
            assert_eq!(pres.value_label, "play-pause");

            let buf = render_osd_pill_argb8888(&pres, width, height)
                .expect("render media play-pause pill");
            let (title_min_x, title_max_x) =
                scan_color_x_bounds(&buf, width, height, title_bgra).expect("title pixels");
            let (value_min_x, value_max_x) =
                scan_color_x_bounds(&buf, width, height, value_bgra).expect("value pixels");

            let inner_right = width - imp::PAD_X;
            let expected_value_w = imp::text_width_px(&pres.value_label, 2);
            assert_eq!(expected_value_w, 118);
            let expected_value_start = inner_right - expected_value_w;

            // 'P' has leftmost column set and 'E' has rightmost column set, so rendered pixels span the exact 118px width.
            assert_eq!(value_min_x, expected_value_start);
            assert_eq!(value_max_x, inner_right - 1);
            assert_eq!(value_max_x - value_min_x + 1, expected_value_w);

            // Title and value stay strictly inside horizontal padding with >= 12px separation.
            assert!(title_min_x >= imp::PAD_X);
            assert!(value_max_x < inner_right);
            assert!(value_min_x >= title_max_x + 1 + 12);
        }

        // 2. Long Media action (20-char "..."-truncated label at 240x64, scale = 1) fits unclipped including trailing "...".
        let narrow_w = 240u32;
        let long_media = present_osd_event(
            &OsdEvent::Media {
                action: "track-with-very-long-title-name".to_owned(),
            },
            narrow_w as i32,
        );
        assert_eq!(long_media.value_label.chars().count(), 20);
        assert!(long_media.value_label.ends_with("..."));

        let long_buf = render_osd_pill_argb8888(&long_media, narrow_w, height)
            .expect("render long media pill");
        let (long_title_min, long_title_max) =
            scan_color_x_bounds(&long_buf, narrow_w, height, title_bgra)
                .expect("long media title pixels");
        let (long_val_min, long_val_max) =
            scan_color_x_bounds(&long_buf, narrow_w, height, value_bgra)
                .expect("long media value pixels");

        let narrow_inner_right = narrow_w - imp::PAD_X;
        let long_value_w = imp::text_width_px(&long_media.value_label, 1);
        assert_eq!(long_value_w, 119);
        let expected_long_start = narrow_inner_right - long_value_w;

        assert_eq!(long_val_min, expected_long_start);
        // Each '.' glyph lights columns 1 and 2 within its 5px cell; verify all three trailing dots rendered.
        for dot_idx in 17u32..20u32 {
            let glyph_x = expected_long_start + dot_idx * imp::GLYPH_ADVANCE;
            assert!(has_color_in_column(
                &long_buf,
                narrow_w,
                height,
                glyph_x + 1,
                value_bgra
            ));
            assert!(has_color_in_column(
                &long_buf,
                narrow_w,
                height,
                glyph_x + 2,
                value_bgra
            ));
        }
        assert_eq!(
            long_val_max,
            expected_long_start + 19 * imp::GLYPH_ADVANCE + 2
        );
        assert!(long_title_min >= imp::PAD_X);
        assert!(long_val_max < narrow_inner_right);
        assert!(long_val_min >= long_title_max + 1 + 6);

        // 3. Both title and value_label exceed 25 chars at 240x64: >= 6px separation and zero out-of-padding text pixels.
        let both_long = crate::ui::OsdPresentation {
            icon_name: "media-playback-start-symbolic".to_owned(),
            title: "VERY-LONG-TITLE-EXCEEDING-25-CHARS".to_owned(),
            value_label: "VERY-LONG-VALUE-LABEL-EXCEEDING-25-CHARS".to_owned(),
            progress_fraction: None,
            muted_or_alert: false,
        };
        let both_buf =
            render_osd_pill_argb8888(&both_long, narrow_w, height).expect("render both-long pill");
        let (both_title_min, both_title_max) =
            scan_color_x_bounds(&both_buf, narrow_w, height, title_bgra)
                .expect("both-long title pixels");
        let (both_val_min, both_val_max) =
            scan_color_x_bounds(&both_buf, narrow_w, height, value_bgra)
                .expect("both-long value pixels");

        assert!(both_title_min >= imp::PAD_X);
        assert!(both_val_max < narrow_inner_right);
        assert!(both_val_min >= both_title_max + 1 + 6);
    }
}
