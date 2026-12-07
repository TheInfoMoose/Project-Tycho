use std::collections::HashSet;

use smithay::input::keyboard::{keysyms, Keysym};
use tycho_tiler::{Direction, Edge, KeyModEdge, SnapMode, ZonePreset};

use crate::ipc::IpcEvent;

/// Linux input event code for the primary (left) pointer button.
pub const BTN_LEFT: u32 = 0x110;

/// High-level compositor actions produced by [`InputRouter`] from unified keyboard input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompositorAction {
    ResizeEdge(Edge, Direction),
    MoveTile(Direction),
    EdgeJump(Direction),
    SwitchWorkspace(u32),
    ToggleFloating,
    ToggleFullscreen,
    ApplyZonePreset(ZonePreset),
    ExitSession,
}

/// Backend-agnostic keyboard modifier snapshot fed into [`InputRouter`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct ModifierState {
    pub logo: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub caps_lock: bool,
    pub num_lock: bool,
}

/// Output of a single key event processed by [`InputRouter`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InputOutcome {
    pub action: Option<CompositorAction>,
    pub ipc_event: Option<IpcEvent>,
    pub consumed: bool,
}

/// Unified, backend-agnostic input state machine shared across headless, `winit`,
/// `DRM/libinput`, and virtual input/seat paths.
///
/// Translates `Meta + W/A/S/D + Arrow` edge-resize chords, `Meta + Arrow` / `Meta + Shift + Arrow`
/// tile movement and edge-jump commands, workspace switching, Sticky floating snap modifiers,
/// and `Caps Lock` / `Num Lock` state transitions for OSD/IPC subscribers.
#[derive(Debug, Default)]
pub struct InputRouter {
    modifiers: ModifierState,
    held_edges: Vec<KeyModEdge>,
    consumed_edge_keys: HashSet<KeyModEdge>,
    sticky_mod_active: bool,
    pointer_position: (f64, f64),
    pressed_buttons: HashSet<u32>,
}

impl InputRouter {
    /// Creates a new [`InputRouter`] with all modifiers and held chord keys cleared.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the last observed modifier state.
    pub const fn modifiers(&self) -> ModifierState {
        self.modifiers
    }

    /// Returns the currently active edge selector (`W`/`A`/`S`/`D`) if held with `Meta`.
    pub fn active_edge(&self) -> Option<Edge> {
        self.held_edges.last().map(|edge_key| edge_key.to_edge())
    }

    /// Returns the last observed logical pointer position.
    pub const fn pointer_position(&self) -> (f64, f64) {
        self.pointer_position
    }

    /// Returns `true` if any pointer button is currently pressed.
    pub fn is_pointer_dragging(&self) -> bool {
        !self.pressed_buttons.is_empty()
    }

    /// Explicitly activates or deactivates the Sticky floating snap modifier override.
    pub fn set_sticky_modifier(&mut self, active: bool) {
        self.sticky_mod_active = active;
    }

    /// Clears held `WASD` edge-resize chord keys and consumed edge-key release
    /// tracking without altering modifier state, sticky override, pointer
    /// position, or pressed buttons.
    pub fn clear_chords(&mut self) {
        self.held_edges.clear();
        self.consumed_edge_keys.clear();
    }

    /// Returns [`SnapMode::MagneticAll`] when the Sticky modifier (`Meta + Shift` or explicit
    /// `sticky_mod_active`) is held, and [`SnapMode::Free`] otherwise.
    pub const fn snap_mode(&self) -> SnapMode {
        if self.sticky_mod_active || (self.modifiers.logo && self.modifiers.shift) {
            SnapMode::MagneticAll
        } else {
            SnapMode::Free
        }
    }

    /// Updates keyboard modifier state, clearing held `WASD` edge keys if `Meta` (`logo`)
    /// is released, and emits [`IpcEvent::ModifiersChanged`] whenever `caps_lock` or
    /// `num_lock` changes.
    pub fn update_modifiers(&mut self, modifiers: ModifierState) -> Option<IpcEvent> {
        let lock_changed = modifiers.caps_lock != self.modifiers.caps_lock
            || modifiers.num_lock != self.modifiers.num_lock;
        self.modifiers = modifiers;
        if !self.modifiers.logo {
            self.held_edges.clear();
        }
        if lock_changed {
            Some(IpcEvent::ModifiersChanged {
                caps_lock: self.modifiers.caps_lock,
                num_lock: self.modifiers.num_lock,
            })
        } else {
            None
        }
    }

    /// Processes a keyboard press or release event with its associated [`ModifierState`].
    pub fn handle_key(
        &mut self,
        keysym: Keysym,
        pressed: bool,
        modifiers: ModifierState,
    ) -> InputOutcome {
        let ipc_event = self.update_modifiers(modifiers);
        let raw = keysym.raw();

        if let Some(edge_key) = keysym_to_edge_mod(raw) {
            let consumed = if pressed {
                if self.modifiers.logo {
                    self.held_edges.retain(|&existing| existing != edge_key);
                    self.held_edges.push(edge_key);
                    self.consumed_edge_keys.insert(edge_key);
                    true
                } else {
                    false
                }
            } else {
                let prev_len = self.held_edges.len();
                self.held_edges.retain(|&existing| existing != edge_key);
                let was_consumed = self.consumed_edge_keys.remove(&edge_key);
                was_consumed || self.held_edges.len() < prev_len
            };
            return InputOutcome {
                action: None,
                ipc_event,
                consumed,
            };
        }

        if !pressed || !self.modifiers.logo {
            return InputOutcome {
                action: None,
                ipc_event,
                consumed: false,
            };
        }

        let action = if let Some(direction) = keysym_to_direction(raw) {
            if let Some(edge) = self.active_edge() {
                Some(CompositorAction::ResizeEdge(edge, direction))
            } else if self.modifiers.shift {
                Some(CompositorAction::EdgeJump(direction))
            } else {
                Some(CompositorAction::MoveTile(direction))
            }
        } else if self.held_edges.is_empty() {
            match raw {
                keysyms::KEY_f | keysyms::KEY_F => Some(CompositorAction::ToggleFullscreen),
                keysyms::KEY_space => Some(CompositorAction::ToggleFloating),
                keysyms::KEY_q | keysyms::KEY_Q if self.modifiers.shift => {
                    Some(CompositorAction::ExitSession)
                }
                ws_key => keysym_to_workspace(ws_key).map(CompositorAction::SwitchWorkspace),
            }
        } else {
            None
        };

        let consumed = action.is_some() || !self.held_edges.is_empty();
        InputOutcome {
            action,
            ipc_event,
            consumed,
        }
    }

    /// Updates the tracked logical pointer coordinates.
    pub fn handle_pointer_motion(&mut self, x: f64, y: f64) {
        self.pointer_position = (x, y);
    }

    /// Updates pressed pointer button state for floating drag tracking.
    pub fn handle_pointer_button(&mut self, button: u32, pressed: bool) {
        if pressed {
            self.pressed_buttons.insert(button);
        } else {
            self.pressed_buttons.remove(&button);
        }
    }
}

const fn keysym_to_edge_mod(raw: u32) -> Option<KeyModEdge> {
    match raw {
        keysyms::KEY_w | keysyms::KEY_W => Some(KeyModEdge::W),
        keysyms::KEY_a | keysyms::KEY_A => Some(KeyModEdge::A),
        keysyms::KEY_s | keysyms::KEY_S => Some(KeyModEdge::S),
        keysyms::KEY_d | keysyms::KEY_D => Some(KeyModEdge::D),
        _ => None,
    }
}

const fn keysym_to_direction(raw: u32) -> Option<Direction> {
    match raw {
        keysyms::KEY_Up => Some(Direction::Up),
        keysyms::KEY_Down => Some(Direction::Down),
        keysyms::KEY_Left => Some(Direction::Left),
        keysyms::KEY_Right => Some(Direction::Right),
        _ => None,
    }
}

const fn keysym_to_workspace(raw: u32) -> Option<u32> {
    match raw {
        keysyms::KEY_1 => Some(1),
        keysyms::KEY_2 => Some(2),
        keysyms::KEY_3 => Some(3),
        keysyms::KEY_4 => Some(4),
        keysyms::KEY_5 => Some(5),
        keysyms::KEY_6 => Some(6),
        keysyms::KEY_7 => Some(7),
        keysyms::KEY_8 => Some(8),
        keysyms::KEY_9 => Some(9),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> ModifierState {
        ModifierState {
            logo: true,
            ..ModifierState::default()
        }
    }

    fn meta_shift() -> ModifierState {
        ModifierState {
            logo: true,
            shift: true,
            ..ModifierState::default()
        }
    }

    #[test]
    fn meta_wasd_arrow_chords_and_caps_lock_events() {
        let mut router = InputRouter::new();
        assert_eq!(router.snap_mode(), SnapMode::Free);

        // Hold Meta + W, then press Up -> ResizeEdge(Top, Up).
        let press_w = router.handle_key(Keysym::new(keysyms::KEY_w), true, meta());
        assert_eq!(press_w.action, None);
        assert_eq!(router.active_edge(), Some(Edge::Top));

        let resize_up = router.handle_key(Keysym::new(keysyms::KEY_Up), true, meta());
        assert_eq!(
            resize_up.action,
            Some(CompositorAction::ResizeEdge(Edge::Top, Direction::Up))
        );

        // Release W, then Meta + Right -> MoveTile(Right).
        let release_w = router.handle_key(Keysym::new(keysyms::KEY_w), false, meta());
        assert_eq!(release_w.action, None);
        assert_eq!(router.active_edge(), None);

        let move_right = router.handle_key(Keysym::new(keysyms::KEY_Right), true, meta());
        assert_eq!(
            move_right.action,
            Some(CompositorAction::MoveTile(Direction::Right))
        );

        // Meta + Shift + Right -> EdgeJump(Right).
        let edge_jump = router.handle_key(Keysym::new(keysyms::KEY_Right), true, meta_shift());
        assert_eq!(
            edge_jump.action,
            Some(CompositorAction::EdgeJump(Direction::Right))
        );

        // Floating drag with Meta + Shift held -> SnapMode::MagneticAll.
        router.handle_pointer_motion(1200.0, 500.0);
        router.handle_pointer_button(0x110, true);
        assert!(router.is_pointer_dragging());
        assert_eq!(router.snap_mode(), SnapMode::MagneticAll);

        // Release Shift -> SnapMode::Free unless explicit sticky override is active.
        let _ = router.update_modifiers(meta());
        assert_eq!(router.snap_mode(), SnapMode::Free);
        router.set_sticky_modifier(true);
        assert_eq!(router.snap_mode(), SnapMode::MagneticAll);
        router.set_sticky_modifier(false);
        router.handle_pointer_button(0x110, false);

        // Caps Lock transition emits IpcEvent::ModifiersChanged.
        let caps_mods = ModifierState {
            caps_lock: true,
            ..ModifierState::default()
        };
        let caps_event = router.update_modifiers(caps_mods);
        assert_eq!(
            caps_event,
            Some(IpcEvent::ModifiersChanged {
                caps_lock: true,
                num_lock: false,
            })
        );
        // Repeat with unchanged lock state emits None.
        assert_eq!(router.update_modifiers(caps_mods), None);
    }

    #[test]
    fn workspace_fullscreen_floating_and_exit_bindings() {
        let mut router = InputRouter::new();

        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_f), true, meta())
                .action,
            Some(CompositorAction::ToggleFullscreen)
        );
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_space), true, meta())
                .action,
            Some(CompositorAction::ToggleFloating)
        );
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_3), true, meta())
                .action,
            Some(CompositorAction::SwitchWorkspace(3))
        );
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_Q), true, meta_shift())
                .action,
            Some(CompositorAction::ExitSession)
        );
        // Meta + Q without Shift does not exit session.
        assert_eq!(
            router
                .handle_key(Keysym::new(keysyms::KEY_q), true, meta())
                .action,
            None
        );
    }

    #[test]
    fn chord_prefix_consumed_without_leaking_to_client() {
        let mut router = InputRouter::new();

        // Plain `w` and `Ctrl + w` are not compositor keys and must not be consumed.
        let plain_w =
            router.handle_key(Keysym::new(keysyms::KEY_w), true, ModifierState::default());
        assert!(!plain_w.consumed);
        assert_eq!(plain_w.action, None);

        let ctrl = ModifierState {
            ctrl: true,
            ..ModifierState::default()
        };
        let ctrl_w = router.handle_key(Keysym::new(keysyms::KEY_w), true, ctrl);
        assert!(!ctrl_w.consumed);
        assert_eq!(ctrl_w.action, None);

        // Meta + c with no held chord edges is not consumed.
        let meta_c = router.handle_key(Keysym::new(keysyms::KEY_c), true, meta());
        assert!(!meta_c.consumed);
        assert_eq!(meta_c.action, None);

        // Meta + W press consumes the prefix without emitting an action yet.
        let press_w = router.handle_key(Keysym::new(keysyms::KEY_w), true, meta());
        assert!(press_w.consumed);
        assert_eq!(press_w.action, None);

        // Meta + Up with W held consumes and emits ResizeEdge(Top, Up).
        let press_up = router.handle_key(Keysym::new(keysyms::KEY_Up), true, meta());
        assert!(press_up.consumed);
        assert_eq!(
            press_up.action,
            Some(CompositorAction::ResizeEdge(Edge::Top, Direction::Up))
        );

        // Unbound key while chord edge is held is still consumed.
        let chord_c = router.handle_key(Keysym::new(keysyms::KEY_c), true, meta());
        assert!(chord_c.consumed);
        assert_eq!(chord_c.action, None);

        // Releasing W removes the held chord edge and is consumed.
        let release_w = router.handle_key(Keysym::new(keysyms::KEY_w), false, meta());
        assert!(release_w.consumed);
        assert_eq!(release_w.action, None);

        // Releasing W again when not held is not consumed.
        let extra_release_w = router.handle_key(Keysym::new(keysyms::KEY_w), false, meta());
        assert!(!extra_release_w.consumed);
        assert_eq!(extra_release_w.action, None);

        // Meta-first release: Meta + W pressed, Meta released (clears active_edge), then W released
        // must still be consumed so no orphan release leaks to clients.
        let press_w2 = router.handle_key(Keysym::new(keysyms::KEY_w), true, meta());
        assert!(press_w2.consumed);
        assert_eq!(router.active_edge(), Some(Edge::Top));
        let _ = router.update_modifiers(ModifierState::default());
        assert_eq!(router.active_edge(), None);
        let release_w_after_meta =
            router.handle_key(Keysym::new(keysyms::KEY_w), false, ModifierState::default());
        assert!(release_w_after_meta.consumed);
        assert_eq!(release_w_after_meta.action, None);

        // Plain W pressed without Meta and released must never be consumed.
        let plain_press =
            router.handle_key(Keysym::new(keysyms::KEY_w), true, ModifierState::default());
        assert!(!plain_press.consumed);
        let plain_release =
            router.handle_key(Keysym::new(keysyms::KEY_w), false, ModifierState::default());
        assert!(!plain_release.consumed);
    }
}
