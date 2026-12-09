//! Pure-Rust adaptive grid layout engine (`tycho-tiler`) for Project-Tycho.
//!
//! Implements multi-aspect integer lattices (`32:9` primary, `21:9`, and `16:9`/`16:10`),
//! seam-consistent pixel rounding, and atomic Slippery Tiles operations with zero
//! Wayland, Smithay, or Cosmic dependencies.

pub mod grid;
pub mod profile;
pub mod slippery;
pub mod sticky;

pub use grid::{
    lattice_to_pixels, AspectProfile, Direction, Edge, GroupId, KeyModEdge, LayoutError, Move,
    MoveCause, PixelRect, Rect, Tile, TileId, ZonePreset,
};
pub use profile::{resolve_startup, StartupPlacement, StartupRule};
pub use slippery::Layout;
pub use sticky::{
    bond_touching, resize_floating_seam, snap, unbond, FloatingWindow, SnapMode, SnapTargets,
};

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn cargo_toml_has_zero_wayland_or_smithay_deps() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let manifest = std::fs::read_to_string(&manifest_path)
            .expect("failed to read components/tycho-tiler/Cargo.toml");

        let lower = manifest.to_ascii_lowercase();
        for forbidden in ["wayland", "smithay", "cosmic", "gtk", "winit", "x11"] {
            assert!(
                !lower.contains(forbidden),
                "forbidden dependency token `{forbidden}` found in Cargo.toml"
            );
        }
    }
}
