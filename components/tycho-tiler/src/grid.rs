use serde::{Deserialize, Serialize};
use std::fmt;

/// Unique identifier for a tiled window in a workspace layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TileId(pub u64);

/// Optional identifier for Sticky Tiles coupled edge-bond groups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct GroupId(pub u64);

/// Half-open rectangle in bottom-left, Y-up integer lattice coordinates:
/// covers `x0 <= x < x1` and `y0 <= y < y1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    /// Constructs a validated non-empty half-open rectangle (`x0 < x1` and `y0 < y1`).
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Result<Self, LayoutError> {
        if x0 < x1 && y0 < y1 {
            Ok(Self { x0, y0, x1, y1 })
        } else {
            Err(LayoutError::InvalidRect)
        }
    }

    /// Returns the horizontal span in lattice units.
    pub const fn width(self) -> i32 {
        self.x1 - self.x0
    }

    /// Returns the vertical span in lattice units.
    pub const fn height(self) -> i32 {
        self.y1 - self.y0
    }

    /// Returns `true` if `self` and `other` share a non-empty area.
    pub const fn overlaps(self, other: Rect) -> bool {
        self.x0 < other.x1 && other.x0 < self.x1 && self.y0 < other.y1 && other.y0 < self.y1
    }

    /// Returns `true` if `inner` lies completely within `self` (inclusive of boundaries).
    pub const fn contains_rect(self, inner: Rect) -> bool {
        self.x0 <= inner.x0 && inner.x1 <= self.x1 && self.y0 <= inner.y0 && inner.y1 <= self.y1
    }

    /// Returns a copy of `self` translated by `(dx, dy)`.
    pub const fn shifted(self, dx: i32, dy: i32) -> Rect {
        Rect {
            x0: self.x0 + dx,
            y0: self.y0 + dy,
            x1: self.x1 + dx,
            y1: self.y1 + dy,
        }
    }
}

/// Top-left, Y-down pixel rectangle emitted for compositor geometry commits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PixelRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// A tiled window occupying a lattice rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tile {
    pub id: TileId,
    pub rect: Rect,
    pub group: Option<GroupId>,
}

/// Tile edge targeted by a resize operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Edge {
    Top,
    Left,
    Bottom,
    Right,
}

/// `Meta + W/A/S/D` edge-selection key modifier mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyModEdge {
    W,
    A,
    S,
    D,
}

impl KeyModEdge {
    /// Converts a `WASD` edge selector to the corresponding tile [`Edge`].
    pub const fn to_edge(self) -> Edge {
        match self {
            Self::W => Edge::Top,
            Self::A => Edge::Left,
            Self::S => Edge::Bottom,
            Self::D => Edge::Right,
        }
    }
}

/// Cardinal direction for resize, move, and edge-jump operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// Reason a tile changed geometry during an atomic layout operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MoveCause {
    Placed,
    Resized,
    Pushed,
    Slid,
    Settled,
    Moved,
}

/// Deterministic geometry delta emitted by layout operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Move {
    pub tile: TileId,
    pub from: Rect,
    pub to: Rect,
    pub cause: MoveCause,
}

/// Failure modes for atomic layout operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayoutError {
    NoFit,
    Blocked,
    TileNotFound(TileId),
    InvalidRect,
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFit => write!(f, "no free lattice space available for placement"),
            Self::Blocked => write!(f, "layout operation blocked"),
            Self::TileNotFound(id) => write!(f, "tile {} not found in layout", id.0),
            Self::InvalidRect => write!(f, "invalid lattice rectangle"),
        }
    }
}

impl std::error::Error for LayoutError {}

/// Adaptive lattice profile selected from monitor aspect ratio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AspectProfile {
    SuperUltrawide32x9,
    Wide21x9,
    Standard16x9,
}

impl AspectProfile {
    /// Selects the lattice profile from output pixel dimensions.
    ///
    /// - `width_px == 0 || height_px == 0` or `aspect >= 2.6` -> `SuperUltrawide32x9`
    /// - `1.9 <= aspect < 2.6` -> `Wide21x9`
    /// - `aspect < 1.9` -> `Standard16x9`
    pub const fn from_dimensions(width_px: u32, height_px: u32) -> Self {
        if width_px == 0 || height_px == 0 {
            return Self::SuperUltrawide32x9;
        }
        let w10 = (width_px as u64) * 10;
        let h26 = (height_px as u64) * 26;
        let h19 = (height_px as u64) * 19;
        if w10 >= h26 {
            Self::SuperUltrawide32x9
        } else if w10 >= h19 {
            Self::Wide21x9
        } else {
            Self::Standard16x9
        }
    }

    /// Number of integer columns in the lattice.
    pub const fn cols(self) -> i32 {
        match self {
            Self::SuperUltrawide32x9 | Self::Wide21x9 => 12,
            Self::Standard16x9 => 6,
        }
    }

    /// Number of integer rows in the lattice.
    pub const fn rows(self) -> i32 {
        6
    }

    /// Default placement rectangle (top-left) for a new tile in this profile.
    pub const fn default_rect(self) -> Rect {
        match self {
            Self::SuperUltrawide32x9 | Self::Standard16x9 => Rect {
                x0: 0,
                y0: 3,
                x1: 3,
                y1: 6,
            },
            Self::Wide21x9 => Rect {
                x0: 0,
                y0: 3,
                x1: 4,
                y1: 6,
            },
        }
    }

    /// Minimum allowed `(width, height)` span in lattice units.
    pub const fn min_span(self) -> (i32, i32) {
        (2, 2)
    }

    /// Resize snap quantum `(step_x, step_y)` in lattice units.
    pub const fn resize_step(self) -> (i32, i32) {
        (2, 2)
    }

    /// Full screen bounding rectangle `(0, 0, cols, rows)`.
    pub const fn bounds(self) -> Rect {
        Rect {
            x0: 0,
            y0: 0,
            x1: self.cols(),
            y1: self.rows(),
        }
    }
}

/// Optional virtual-zone presets adapted to the active [`AspectProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZonePreset {
    Cockpit,
    TripleEqual,
    Dual16x9,
}

impl ZonePreset {
    /// Returns the preset rectangles adapted to `profile`.
    pub fn rects_for_profile(self, profile: AspectProfile) -> Vec<Rect> {
        match profile {
            AspectProfile::SuperUltrawide32x9 | AspectProfile::Wide21x9 => match self {
                Self::Cockpit => vec![
                    Rect {
                        x0: 0,
                        y0: 0,
                        x1: 3,
                        y1: 6,
                    },
                    Rect {
                        x0: 3,
                        y0: 0,
                        x1: 9,
                        y1: 6,
                    },
                    Rect {
                        x0: 9,
                        y0: 0,
                        x1: 12,
                        y1: 6,
                    },
                ],
                Self::TripleEqual => vec![
                    Rect {
                        x0: 0,
                        y0: 0,
                        x1: 4,
                        y1: 6,
                    },
                    Rect {
                        x0: 4,
                        y0: 0,
                        x1: 8,
                        y1: 6,
                    },
                    Rect {
                        x0: 8,
                        y0: 0,
                        x1: 12,
                        y1: 6,
                    },
                ],
                Self::Dual16x9 => vec![
                    Rect {
                        x0: 0,
                        y0: 0,
                        x1: 6,
                        y1: 6,
                    },
                    Rect {
                        x0: 6,
                        y0: 0,
                        x1: 12,
                        y1: 6,
                    },
                ],
            },
            AspectProfile::Standard16x9 => match self {
                Self::Dual16x9 => vec![
                    Rect {
                        x0: 0,
                        y0: 0,
                        x1: 3,
                        y1: 6,
                    },
                    Rect {
                        x0: 3,
                        y0: 0,
                        x1: 6,
                        y1: 6,
                    },
                ],
                Self::TripleEqual => vec![
                    Rect {
                        x0: 0,
                        y0: 0,
                        x1: 2,
                        y1: 6,
                    },
                    Rect {
                        x0: 2,
                        y0: 0,
                        x1: 4,
                        y1: 6,
                    },
                    Rect {
                        x0: 4,
                        y0: 0,
                        x1: 6,
                        y1: 6,
                    },
                ],
                Self::Cockpit => vec![
                    Rect {
                        x0: 0,
                        y0: 0,
                        x1: 4,
                        y1: 6,
                    },
                    Rect {
                        x0: 4,
                        y0: 3,
                        x1: 6,
                        y1: 6,
                    },
                    Rect {
                        x0: 4,
                        y0: 0,
                        x1: 6,
                        y1: 3,
                    },
                ],
            },
        }
    }

    /// Returns the full-height `12×6` preset rectangles.
    pub fn rects(self) -> Vec<Rect> {
        self.rects_for_profile(AspectProfile::SuperUltrawide32x9)
    }
}

#[inline]
fn boundary(u: i32, span: i32, total: u32) -> i32 {
    if span <= 0 {
        return 0;
    }
    let u64_val = i64::from(u);
    let span_val = i64::from(span);
    let total_val = i64::from(total);
    ((u64_val * total_val + (span_val / 2)) / span_val) as i32
}

/// Converts a bottom-left Y-up lattice rectangle `[x0, x1) × [y0, y1)` into
/// top-left Y-down pixel coordinates with monotonic seam-consistent boundary rounding.
pub fn lattice_to_pixels(
    rect: Rect,
    cols: i32,
    rows: i32,
    usable_x: i32,
    usable_y: i32,
    usable_w: u32,
    usable_h: u32,
) -> PixelRect {
    let px_x0 = usable_x + boundary(rect.x0, cols, usable_w);
    let px_x1 = usable_x + boundary(rect.x1, cols, usable_w);

    let top_row = rows - rect.y1;
    let bottom_row = rows - rect.y0;
    let px_y0 = usable_y + boundary(top_row, rows, usable_h);
    let px_y1 = usable_y + boundary(bottom_row, rows, usable_h);

    PixelRect {
        x: px_x0,
        y: px_y0,
        width: (px_x1 - px_x0).max(0) as u32,
        height: (px_y1 - px_y0).max(0) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_profiles_and_5120_pixel_seam_exactness() {
        assert_eq!(
            AspectProfile::from_dimensions(5120, 1440),
            AspectProfile::SuperUltrawide32x9
        );
        assert_eq!(
            AspectProfile::from_dimensions(3440, 1440),
            AspectProfile::Wide21x9
        );
        assert_eq!(
            AspectProfile::from_dimensions(2560, 1440),
            AspectProfile::Standard16x9
        );
        assert_eq!(
            AspectProfile::from_dimensions(3840, 2160),
            AspectProfile::Standard16x9
        );
        assert_eq!(
            AspectProfile::from_dimensions(2560, 1600),
            AspectProfile::Standard16x9
        );
        assert_eq!(
            AspectProfile::from_dimensions(0, 0),
            AspectProfile::SuperUltrawide32x9
        );

        let profile = AspectProfile::SuperUltrawide32x9;
        assert_eq!(profile.cols(), 12);
        assert_eq!(profile.rows(), 6);
        assert_eq!(profile.default_rect(), Rect::new(0, 3, 3, 6).unwrap());
        assert_eq!(profile.min_span(), (2, 2));
        assert_eq!(profile.resize_step(), (2, 2));

        assert_eq!(
            AspectProfile::Wide21x9.default_rect(),
            Rect::new(0, 3, 4, 6).unwrap()
        );
        assert_eq!(AspectProfile::Standard16x9.cols(), 6);
        assert_eq!(
            AspectProfile::Standard16x9.default_rect(),
            Rect::new(0, 3, 3, 6).unwrap()
        );

        // Verify contiguous 2-unit tiles spanning x = 0..12 on 5120x1440 have zero gaps/overlaps
        // and reach exact x = 5120 at the right edge.
        let mut prev_right = 0i32;
        for col in (0..12).step_by(2) {
            let r = Rect::new(col, 0, col + 2, 6).unwrap();
            let px = lattice_to_pixels(r, 12, 6, 0, 0, 5120, 1440);
            assert_eq!(px.x, prev_right);
            assert_eq!(px.y, 0);
            assert_eq!(px.height, 1440);
            prev_right = px.x + px.width as i32;
        }
        assert_eq!(prev_right, 5120);

        // Verify triple-equal preset [0..4, 4..8, 8..12] on 5120x1440 with usable offset.
        let triple = ZonePreset::TripleEqual.rects();
        let mut expected_x = 16i32;
        for r in triple {
            let px = lattice_to_pixels(r, 12, 6, 16, 32, 5120, 1408);
            assert_eq!(px.x, expected_x);
            assert_eq!(px.y, 32);
            assert_eq!(px.height, 1408);
            expected_x = px.x + px.width as i32;
        }
        assert_eq!(expected_x, 16 + 5120);

        // Verify Y-up to Y-down flip: top half (y = 3..6) maps to y = 0..720,
        // bottom half (y = 0..3) maps to y = 720..1440.
        let top = lattice_to_pixels(Rect::new(0, 3, 3, 6).unwrap(), 12, 6, 0, 0, 5120, 1440);
        let bottom = lattice_to_pixels(Rect::new(0, 0, 3, 3).unwrap(), 12, 6, 0, 0, 5120, 1440);
        assert_eq!(top.y, 0);
        assert_eq!(top.height, 720);
        assert_eq!(bottom.y, 720);
        assert_eq!(bottom.height, 720);
        assert_eq!(top.width, 1280);
    }

    #[test]
    fn key_mod_edge_and_zone_presets() {
        assert_eq!(KeyModEdge::W.to_edge(), Edge::Top);
        assert_eq!(KeyModEdge::A.to_edge(), Edge::Left);
        assert_eq!(KeyModEdge::S.to_edge(), Edge::Bottom);
        assert_eq!(KeyModEdge::D.to_edge(), Edge::Right);

        assert_eq!(
            ZonePreset::Cockpit.rects(),
            vec![
                Rect::new(0, 0, 3, 6).unwrap(),
                Rect::new(3, 0, 9, 6).unwrap(),
                Rect::new(9, 0, 12, 6).unwrap(),
            ]
        );
        assert_eq!(
            ZonePreset::Dual16x9.rects(),
            vec![
                Rect::new(0, 0, 6, 6).unwrap(),
                Rect::new(6, 0, 12, 6).unwrap(),
            ]
        );
    }

    #[test]
    fn zone_presets_standard_16x9_fit_6x6_layout() {
        use crate::slippery::Layout;

        let profile = AspectProfile::Standard16x9;
        assert_eq!(
            ZonePreset::Dual16x9.rects_for_profile(profile),
            vec![
                Rect::new(0, 0, 3, 6).unwrap(),
                Rect::new(3, 0, 6, 6).unwrap(),
            ]
        );
        assert_eq!(
            ZonePreset::TripleEqual.rects_for_profile(profile),
            vec![
                Rect::new(0, 0, 2, 6).unwrap(),
                Rect::new(2, 0, 4, 6).unwrap(),
                Rect::new(4, 0, 6, 6).unwrap(),
            ]
        );
        assert_eq!(
            ZonePreset::Cockpit.rects_for_profile(profile),
            vec![
                Rect::new(0, 0, 4, 6).unwrap(),
                Rect::new(4, 3, 6, 6).unwrap(),
                Rect::new(4, 0, 6, 3).unwrap(),
            ]
        );

        for preset in [
            ZonePreset::Cockpit,
            ZonePreset::TripleEqual,
            ZonePreset::Dual16x9,
        ] {
            // 12x6 profiles preserve existing rects().
            assert_eq!(
                preset.rects_for_profile(AspectProfile::SuperUltrawide32x9),
                preset.rects()
            );
            assert_eq!(
                preset.rects_for_profile(AspectProfile::Wide21x9),
                preset.rects()
            );

            let rects = preset.rects_for_profile(profile);
            let tiles: Vec<Tile> = rects
                .iter()
                .enumerate()
                .map(|(idx, &rect)| Tile {
                    id: TileId((idx + 1) as u64),
                    rect,
                    group: None,
                })
                .collect();

            let layout = Layout::from_tiles(profile, tiles)
                .expect("Standard16x9 preset must satisfy 6x6 layout invariants");
            assert_eq!(layout.tiles().len(), rects.len());

            // Verify exact 1920x1080 pixel coverage with zero overlaps and in-bounds extents.
            let pixels: Vec<PixelRect> = rects
                .iter()
                .map(|&r| lattice_to_pixels(r, profile.cols(), profile.rows(), 0, 0, 1920, 1080))
                .collect();
            let mut total_area: u64 = 0;
            for (i, a) in pixels.iter().enumerate() {
                assert!(a.x >= 0 && a.y >= 0);
                assert!(a.width > 0 && a.height > 0);
                assert!(a.x + a.width as i32 <= 1920);
                assert!(a.y + a.height as i32 <= 1080);
                total_area += u64::from(a.width) * u64::from(a.height);

                for b in &pixels[(i + 1)..] {
                    let overlaps_x = a.x < b.x + b.width as i32 && b.x < a.x + a.width as i32;
                    let overlaps_y = a.y < b.y + b.height as i32 && b.y < a.y + a.height as i32;
                    assert!(
                        !(overlaps_x && overlaps_y),
                        "pixel rects overlapped for {preset:?}: {a:?} vs {b:?}"
                    );
                }
            }
            assert_eq!(total_area, 1920 * 1080);
        }
    }
}
