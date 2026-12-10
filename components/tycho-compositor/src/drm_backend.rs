use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::output_config::{
    arrange_outputs, OutputConfigError, OutputProfileConfig, ResolvedOutput, VrrMode,
    VrrSupportState,
};
#[cfg(any(feature = "drm-kms", test))]
use crate::output_power::OutputPowerMode;
use crate::state::CompositorInitError;
#[cfg(feature = "drm-kms")]
use crate::wlr_output_management::{WlrOutputHeadDescriptor, WlrOutputReconfigure};

/// Resolves whether Adaptive Sync (VRR) should be enabled on a DRM output given the
/// configured [`VrrMode`], hardware [`VrrSupportState`], session lock status, and whether
/// a fullscreen window is active.
pub const fn resolve_target_vrr_enabled(
    mode: VrrMode,
    support: VrrSupportState,
    session_locked: bool,
    has_fullscreen_window: bool,
) -> bool {
    if session_locked || matches!(support, VrrSupportState::NotSupported) {
        return false;
    }
    match mode {
        VrrMode::Off => false,
        VrrMode::On => true,
        VrrMode::FullscreenOnly => has_fullscreen_window,
    }
}

/// Returns `true` if a DRM `use_vrr(desired_vrr)` call should be attempted given the
/// desired VRR state, current actual state, and the last failed target state (if any).
pub fn should_attempt_vrr_update(
    desired_vrr: bool,
    actual_vrr: bool,
    last_attempted: Option<bool>,
) -> bool {
    desired_vrr != actual_vrr && last_attempted != Some(desired_vrr)
}

/// Page-flip synchronization mode selected for a DRM/KMS scanout submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlipMode {
    /// Standard VBlank-synchronized commit or page-flip.
    Sync,
    /// Immediate asynchronous (`DRM_MODE_PAGE_FLIP_ASYNC`) tearing page-flip.
    Async,
}

/// Selects whether the next DRM scanout submission may issue an asynchronous
/// (`DRM_MODE_PAGE_FLIP_ASYNC`) tearing page-flip or must use a synchronous flip.
///
/// Modeset commits (`commit_pending == true`, which require `ALLOW_MODESET`) and
/// driver-rejected configurations (`async_flip_rejected_for_config == true`) always
/// select [`FlipMode::Sync`].
pub const fn select_drm_flip_mode(
    tearing_active: bool,
    commit_pending: bool,
    async_flip_rejected_for_config: bool,
) -> FlipMode {
    if tearing_active && !commit_pending && !async_flip_rejected_for_config {
        FlipMode::Async
    } else {
        FlipMode::Sync
    }
}

/// Candidate hardware display mode reported by a DRM connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DrmModeCandidate {
    pub size_px: (u32, u32),
    pub refresh_mhz: u32,
    pub preferred: bool,
}

/// Configuration passed to [`run_drm_compositor`].
#[derive(Debug, Clone, Default)]
pub struct DrmBackendConfig {
    pub output_profiles: Vec<OutputProfileConfig>,
    pub ipc_socket_path: Option<PathBuf>,
    pub enable_xwayland: bool,
}

/// Structured errors returned by the DRM/KMS TTY backend.
#[derive(Debug, Error)]
pub enum DrmBackendError {
    #[error(
        "DRM/KMS backend is disabled in this build; rebuild tycho-compositor with `--features drm-kms`"
    )]
    FeatureDisabled,
    #[error("failed to initialize libseat session: {0}")]
    SessionInit(String),
    #[error("failed to initialize udev backend: {0}")]
    UdevInit(String),
    #[error("no primary DRM GPU device found on active seat")]
    NoPrimaryGpu,
    #[error("no connected DRM connector with a compatible CRTC and mode found")]
    NoConnectedOutput,
    #[error("failed to initialize DRM device: {0}")]
    DrmDevice(String),
    #[error("failed to initialize GBM device: {0}")]
    GbmInit(String),
    #[error("failed to initialize EGL display or context: {0}")]
    EglInit(String),
    #[error("failed to initialize Glow renderer: {0}")]
    RendererInit(String),
    #[error("failed to initialize libinput backend: {0}")]
    InputInit(String),
    #[error("compositor bootstrap failed: {0}")]
    CompositorInit(#[from] CompositorInitError),
    #[error("DRM event loop failed: {0}")]
    EventLoop(String),
    #[error("XWayland initialization failed: {0}")]
    XWayland(String),
}

/// Resolves the Unix-domain IPC socket path for the DRM/KMS backend:
/// returns `explicit` when `Some`, otherwise `$XDG_RUNTIME_DIR/tycho-compositor.sock`
/// when `XDG_RUNTIME_DIR` is non-empty, falling back to a process-scoped path inside
/// [`std::env::temp_dir`].
pub fn resolve_drm_ipc_socket_path(explicit: Option<PathBuf>) -> PathBuf {
    resolve_drm_ipc_socket_path_with_env(
        explicit,
        std::env::var_os("XDG_RUNTIME_DIR").as_deref(),
        std::process::id(),
    )
}

fn resolve_drm_ipc_socket_path_with_env(
    explicit: Option<PathBuf>,
    xdg_runtime_dir: Option<&std::ffi::OsStr>,
    pid: u32,
) -> PathBuf {
    if let Some(path) = explicit {
        return path;
    }
    if let Some(runtime_dir) = xdg_runtime_dir {
        if !runtime_dir.is_empty() {
            return PathBuf::from(runtime_dir).join("tycho-compositor.sock");
        }
    }
    std::env::temp_dir().join(format!("tycho-compositor-{pid}.sock"))
}

/// Selects the best hardware display mode from `modes` given optional target dimensions
/// (`target_px`) and refresh rate (`target_mhz`).
///
/// Selection priority:
/// 1. When `target_px` and `target_mhz` are both specified: exact `(size_px, refresh_mhz)` match,
///    otherwise matching `size_px` with the closest `refresh_mhz` (breaking ties by higher refresh
///    rate, then `preferred`).
/// 2. When only `target_px` is specified: matching `size_px`, preferring `preferred == true` then
///    highest `refresh_mhz`.
/// 3. When only `target_mhz` is specified: closest `refresh_mhz` (breaking ties by `preferred`,
///    then larger pixel area).
/// 4. When no target is specified (or no mode matches `target_px`): prefers `preferred == true`,
///    then largest pixel area (`width * height`), then highest `refresh_mhz`.
pub fn select_best_drm_mode(
    modes: &[DrmModeCandidate],
    target_px: Option<(u32, u32)>,
    target_mhz: Option<u32>,
) -> Option<DrmModeCandidate> {
    if modes.is_empty() {
        return None;
    }

    match (target_px, target_mhz) {
        (Some(px), Some(mhz)) => {
            if let Some(exact) = modes
                .iter()
                .copied()
                .filter(|m| m.size_px == px && m.refresh_mhz == mhz)
                .max_by_key(|m| m.preferred)
            {
                return Some(exact);
            }
            if let Some(same_res) = modes
                .iter()
                .copied()
                .filter(|m| m.size_px == px)
                .min_by_key(|m| {
                    (
                        m.refresh_mhz.abs_diff(mhz),
                        std::cmp::Reverse(m.refresh_mhz),
                        std::cmp::Reverse(m.preferred),
                    )
                })
            {
                return Some(same_res);
            }
            fallback_preferred_mode(modes)
        }
        (Some(px), None) => {
            if let Some(same_res) = modes
                .iter()
                .copied()
                .filter(|m| m.size_px == px)
                .max_by_key(|m| (m.preferred, m.refresh_mhz))
            {
                return Some(same_res);
            }
            fallback_preferred_mode(modes)
        }
        (None, Some(mhz)) => modes.iter().copied().min_by_key(|m| {
            (
                m.refresh_mhz.abs_diff(mhz),
                std::cmp::Reverse(m.preferred),
                std::cmp::Reverse(pixel_area(m.size_px)),
                std::cmp::Reverse(m.refresh_mhz),
            )
        }),
        (None, None) => fallback_preferred_mode(modes),
    }
}

/// Selects the winning [`DrmModeCandidate`] via [`select_best_drm_mode`] and returns
/// its exact index in `modes` so callers can map back to the corresponding hardware
/// `drm::control::Mode` deterministically.
pub fn select_drm_mode_index(
    modes: &[DrmModeCandidate],
    target_px: Option<(u32, u32)>,
    target_mhz: Option<u32>,
) -> Option<usize> {
    let selected = select_best_drm_mode(modes, target_px, target_mhz)?;
    modes.iter().position(|candidate| *candidate == selected)
}

/// Plans multi-output DRM/KMS mode selection and logical arrangement for all currently
/// connected connectors.
///
/// - Each connected connector is matched **strictly** by `profile.connector == connector_name`;
///   unlisted connectors never inherit `profiles.first()` and default to their preferred hardware
///   mode with `scale = 1.0`, `position = None`, `vrr = VrrMode::Off`, and `allow_tearing = false`.
/// - Listed connectors select the best hardware mode matching `(Some(profile.physical_px),
///   Some(profile.refresh_mhz))`, preserving `scale`, `position`, `vrr`, and `allow_tearing` while
///   recording the chosen hardware `size_px` and `refresh_mhz`.
/// - If an explicit `position` collides after mode substitution or hotplug, retries arrangement
///   with `position = None` auto-placement so hotplugging an unknown monitor never aborts the
///   compositor.
pub fn plan_drm_outputs_for_connectors(
    connected: &[(String, Vec<DrmModeCandidate>)],
    profiles: &[OutputProfileConfig],
) -> Result<Vec<(ResolvedOutput, DrmModeCandidate)>, OutputConfigError> {
    let planned =
        plan_drm_outputs_for_connectors_with_transforms(connected, profiles, &HashMap::new())?;
    Ok(planned
        .into_iter()
        .map(|(resolved, chosen, _transform)| (resolved, chosen))
        .collect())
}

/// Plans multi-output DRM/KMS mode selection and logical arrangement for all currently
/// connected connectors, honoring per-connector [`smithay::utils::Transform`] rotations.
///
/// For `90°`/`270°` rotated outputs (`_90`, `_270`, `Flipped90`, `Flipped270`), swapped
/// `(height, width)` dimensions are passed into [`arrange_outputs`] so rotated `logical_rect`,
/// `aspect_profile`, explicit overlap validation against flush neighbors, and auto-placement
/// offsets reflect rotated logical bounds, while each returned [`ResolvedOutput::physical_px`]
/// retains the chosen hardware mode's unrotated `(width, height)`.
pub fn plan_drm_outputs_for_connectors_with_transforms(
    connected: &[(String, Vec<DrmModeCandidate>)],
    profiles: &[OutputProfileConfig],
    transforms: &HashMap<String, smithay::utils::Transform>,
) -> Result<Vec<(ResolvedOutput, DrmModeCandidate, smithay::utils::Transform)>, OutputConfigError> {
    use smithay::utils::Transform;

    if connected.is_empty() {
        return Ok(Vec::new());
    }

    let mut effective_configs = Vec::with_capacity(connected.len());
    let mut chosen_modes = Vec::with_capacity(connected.len());
    let mut chosen_transforms = Vec::with_capacity(connected.len());

    for (connector_name, candidates) in connected {
        let matched_profile = profiles
            .iter()
            .find(|profile| profile.connector == *connector_name);

        let (mode_idx, scale, position, vrr, allow_tearing) = match matched_profile {
            Some(profile) => (
                select_drm_mode_index(
                    candidates,
                    Some(profile.physical_px),
                    Some(profile.refresh_mhz),
                ),
                profile.scale,
                profile.position,
                profile.vrr,
                profile.allow_tearing,
            ),
            None => (
                select_drm_mode_index(candidates, None, None),
                1.0,
                None,
                VrrMode::Off,
                false,
            ),
        };

        let Some(idx) = mode_idx else {
            continue;
        };
        let chosen = candidates[idx];
        let transform = transforms
            .get(connector_name)
            .copied()
            .unwrap_or(Transform::Normal);
        let arrange_physical_px = if matches!(
            transform,
            Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
        ) {
            (chosen.size_px.1, chosen.size_px.0)
        } else {
            chosen.size_px
        };
        effective_configs.push(OutputProfileConfig {
            connector: connector_name.clone(),
            physical_px: arrange_physical_px,
            refresh_mhz: chosen.refresh_mhz,
            scale,
            position,
            vrr,
            allow_tearing,
        });
        chosen_modes.push(chosen);
        chosen_transforms.push(transform);
    }

    let mut resolved = match arrange_outputs(&effective_configs) {
        Ok(arranged) => arranged,
        Err(OutputConfigError::OverlappingExplicitOutputs { .. }) => {
            for cfg in &mut effective_configs {
                cfg.position = None;
            }
            arrange_outputs(&effective_configs)?
        }
        Err(err) => return Err(err),
    };

    for (item, chosen) in resolved.iter_mut().zip(&chosen_modes) {
        item.physical_px = chosen.size_px;
    }

    Ok(resolved
        .into_iter()
        .zip(chosen_modes)
        .zip(chosen_transforms)
        .map(|((item, chosen), transform)| (item, chosen, transform))
        .collect())
}

fn fallback_preferred_mode(modes: &[DrmModeCandidate]) -> Option<DrmModeCandidate> {
    modes
        .iter()
        .copied()
        .max_by_key(|m| (m.preferred, pixel_area(m.size_px), m.refresh_mhz))
}

const fn pixel_area(size_px: (u32, u32)) -> u64 {
    (size_px.0 as u64) * (size_px.1 as u64)
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HotplugDecision {
    ReconfigureNow,
    DeferUntilActivate,
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivateDecision {
    ResetExistingBuffers,
    ReconfigureScanout,
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReconfigureReason {
    ActiveHotplug,
    FailedCommitRecovery,
    SessionActivate,
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnchangedScanoutAction {
    /// Active-session hotplug with identical connector/CRTC/mode: preserve swapchain
    /// buffers and any in-flight `pending_fb` / `pending_vblank`.
    PreserveInFlightFlip,
    /// Recovery after a failed modeset `commit()` where connector/CRTC/mode still match:
    /// re-read kernel CRTC state (`DrmSurface::reset_state()`) without churning allocations,
    /// falling back to a full rebuild only if `reset_state()` errors.
    RefreshSurfaceState,
    /// Post-VT-switch activation with identical connector/CRTC/mode: reset `DrmSurface`
    /// CRTC state, clear any pre-pause `pending_fb`, and reset swapchain buffers.
    ResetAfterVtSwitch,
}

#[cfg(any(feature = "drm-kms", test))]
const fn unchanged_scanout_action(reason: ReconfigureReason) -> UnchangedScanoutAction {
    match reason {
        ReconfigureReason::ActiveHotplug => UnchangedScanoutAction::PreserveInFlightFlip,
        ReconfigureReason::FailedCommitRecovery => UnchangedScanoutAction::RefreshSurfaceState,
        ReconfigureReason::SessionActivate => UnchangedScanoutAction::ResetAfterVtSwitch,
    }
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NextBufferFailureKind {
    /// `next_buffer()` failed before storing a new `self.next_fb` slot (preserving whatever
    /// `next_fb` state was already present).
    BeforeSlotCached,
    /// `next_buffer()` failed during `slot.export()` after `GbmBufferedSurface` already stored
    /// `self.next_fb = Some(slot)` (`GbmBufferedSurfaceError::AsDmabufError`).
    AfterSlotCached,
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueueBufferOutcome {
    /// `queue_buffer()` succeeded; `next_fb` was consumed.
    Queued,
    /// `queue_buffer()` returned `DrmError::DeviceInactive` before `self.next_fb.take()`,
    /// leaving `next_fb` cached in `GbmBufferedSurface`.
    RejectedBeforeTake,
    /// `queue_buffer()` took `next_fb` and failed during `submit()` (`commit` or `page_flip`).
    SubmitFailedAfterTake,
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlipSubmitFailureAction {
    /// Device was inactive before `next_fb` was consumed; keep cached buffer and back off.
    BackoffOnly,
    /// `page_flip()` failed while `commit_pending()` was `false`; refresh CRTC state via
    /// `DrmSurface::reset_state()` (falling back to `reconfigure_scanout` if `reset_state()` fails).
    ResetSurfaceStateOrReconfigure,
    /// Full modeset `commit()` itself failed (`commit_pending()` was `true`); re-probe
    /// connectors/modes via `reconfigure_scanout`.
    ReconfigureScanout,
}

#[cfg(any(feature = "drm-kms", test))]
const fn flip_submit_failure_action(
    outcome: QueueBufferOutcome,
    was_modeset_commit: bool,
) -> FlipSubmitFailureAction {
    match outcome {
        QueueBufferOutcome::Queued | QueueBufferOutcome::RejectedBeforeTake => {
            FlipSubmitFailureAction::BackoffOnly
        }
        QueueBufferOutcome::SubmitFailedAfterTake => {
            if was_modeset_commit {
                FlipSubmitFailureAction::ReconfigureScanout
            } else {
                FlipSubmitFailureAction::ResetSurfaceStateOrReconfigure
            }
        }
    }
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UdevEventKind {
    Added,
    Changed,
    Removed,
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UdevEventAction {
    Ignore,
    Hotplug,
    PrimaryDeviceRemoved,
}

#[cfg(any(feature = "drm-kms", test))]
fn classify_udev_device_event<D: Eq>(
    kind: UdevEventKind,
    event_device_id: D,
    active_drm_device_id: D,
    has_scanout: bool,
) -> UdevEventAction {
    let is_primary = event_device_id == active_drm_device_id;
    match kind {
        UdevEventKind::Added => {
            if is_primary || !has_scanout {
                UdevEventAction::Hotplug
            } else {
                UdevEventAction::Ignore
            }
        }
        UdevEventKind::Changed => {
            if is_primary {
                UdevEventAction::Hotplug
            } else {
                UdevEventAction::Ignore
            }
        }
        UdevEventKind::Removed => {
            if is_primary {
                UdevEventAction::PrimaryDeviceRemoved
            } else {
                UdevEventAction::Ignore
            }
        }
    }
}

/// Abstracts the three `GbmBufferedSurface` / `DrmSurface` operations required to safely
/// resume an existing scanout surface after `SessionEvent::ActivateSession`.
#[cfg(any(feature = "drm-kms", test))]
trait VtSwitchSurfaceReset {
    type StateError: std::fmt::Display;
    type FrameError: std::fmt::Display;

    fn has_cached_next_buffer(&self) -> bool;
    fn reset_drm_surface_state(&self) -> Result<(), Self::StateError>;
    fn clear_pending_frame(&mut self) -> Result<(), Self::FrameError>;
    fn reset_swapchain_buffers(&mut self);
}

/// Resets an existing scanout surface in place after a VT switch:
/// 1. Bails out to full rebuild if `next_buffer()` left an unqueued `next_fb` cached
///    (since `reset_buffers()` would clear the swapchain out from under `next_fb`).
/// 2. Calls `surface().reset_state()` so `DrmSurface` re-evaluates CRTC state modified
///    by another VT after `drm.activate(false)`, falling back to full rebuild on error.
/// 3. Calls `frame_submitted()` to clear any interrupted pre-pause `pending_fb` whose
///    VBlank never arrived while paused (falling back to full rebuild on error), then
///    `reset_buffers()` to zero buffer ages.
#[cfg(any(feature = "drm-kms", test))]
fn try_reset_scanout_after_vt_switch<S: VtSwitchSurfaceReset>(scanout: &mut Option<S>) -> bool {
    let keep_existing = match scanout.as_mut() {
        None => false,
        Some(active) if active.has_cached_next_buffer() => false,
        Some(active) => match active.reset_drm_surface_state() {
            Ok(()) => match active.clear_pending_frame() {
                Ok(()) => {
                    active.reset_swapchain_buffers();
                    true
                }
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "failed to clear pending GBM frame after session activation; rebuilding scanout"
                    );
                    false
                }
            },
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "failed to reset DRM surface state after session activation; rebuilding scanout"
                );
                false
            }
        },
    };
    if !keep_existing {
        *scanout = None;
    }
    keep_existing
}

/// Tracks whether `GbmBufferedSurface::next_buffer()` has cached an unqueued `next_fb` slot.
///
/// In Smithay 0.7, `next_buffer()` caches `next_fb` (even if `slot.export()` fails with
/// `AsDmabufError`) until `queue_buffer()` reaches `self.next_fb.take()`, while `reset_buffers()`
/// clears the `Swapchain` without clearing `next_fb`. Tracking exact cached-slot transitions
/// prevents calling `reset_buffers()` over a cached `next_fb` and forces damage `age = 0` when
/// retrying a cached buffer after a mid-frame failure.
#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct ScanoutBufferState {
    cached_next_buffer: bool,
    failed_on_cached_buffer: bool,
}

#[cfg(any(feature = "drm-kms", test))]
impl ScanoutBufferState {
    const fn new() -> Self {
        Self {
            cached_next_buffer: false,
            failed_on_cached_buffer: false,
        }
    }

    const fn has_cached_next_buffer(&self) -> bool {
        self.cached_next_buffer
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn on_next_buffer_acquired(&mut self, reported_age: u8) -> usize {
        self.cached_next_buffer = true;
        if self.failed_on_cached_buffer {
            0
        } else {
            usize::from(reported_age)
        }
    }

    fn on_next_buffer_failed(&mut self, kind: NextBufferFailureKind) {
        match kind {
            NextBufferFailureKind::BeforeSlotCached => {
                if self.cached_next_buffer {
                    self.failed_on_cached_buffer = true;
                }
            }
            NextBufferFailureKind::AfterSlotCached => {
                self.cached_next_buffer = true;
                self.failed_on_cached_buffer = true;
            }
        }
    }

    fn on_render_failed_before_queue(&mut self) {
        self.failed_on_cached_buffer = self.cached_next_buffer;
    }

    fn on_queue_buffer_result(&mut self, outcome: QueueBufferOutcome) {
        match outcome {
            QueueBufferOutcome::Queued | QueueBufferOutcome::SubmitFailedAfterTake => {
                self.cached_next_buffer = false;
                self.failed_on_cached_buffer = false;
            }
            QueueBufferOutcome::RejectedBeforeTake => {
                self.failed_on_cached_buffer = self.cached_next_buffer;
            }
        }
    }
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FlipSubmissionOutcome {
    mode_used: FlipMode,
    fell_back_to_sync: bool,
}

#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlipSubmitError<E> {
    NoBuffer,
    FlipAlreadyPending,
    DeviceInactive,
    Failed(E),
}

/// Pure swapchain buffer retention and async-flip fallback state machine.
///
/// Keeps both the currently scanned-out framebuffer (`current_fb`) and any in-flight
/// synchronous or asynchronous framebuffer (`pending_fb`) alive until `DrmEvent::VBlank`
/// retires the previous scanout buffer, preventing premature `rmfb` mid-scanout. When a
/// driver rejects an async page-flip (`EINVAL`), latches `async_flip_rejected_for_config`
/// and immediately retries the exact same rendered buffer via synchronous page-flip.
#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug)]
struct AsyncFlipBufferLifecycle<B> {
    current_fb: Option<B>,
    pending_fb: Option<B>,
    next_fb: Option<B>,
    hardware_async_flip_supported: bool,
    async_flip_rejected_for_config: bool,
}

#[cfg(any(feature = "drm-kms", test))]
fn io_error_is_device_inactive(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(1) | Some(13))
}

#[cfg(any(feature = "drm-kms", test))]
fn io_error_is_async_transient_busy(err: &std::io::Error) -> bool {
    err.raw_os_error() == Some(16)
}

#[cfg(any(feature = "drm-kms", test))]
trait FlipSubmitter<B> {
    type Error;

    fn on_submitted(&mut self, buffer: &B);
    fn submit_async(&mut self, buffer: &B) -> Result<(), Self::Error>;
    fn submit_sync(&mut self, buffer: &B) -> Result<(), Self::Error>;
    fn is_device_inactive(&self, err: &Self::Error) -> bool;
    fn is_async_transient_busy(&self, _err: &Self::Error) -> bool {
        false
    }
    fn on_async_rejected(&mut self, err: &Self::Error);
}

#[cfg(any(feature = "drm-kms", test))]
impl<B> AsyncFlipBufferLifecycle<B> {
    fn new(initial_current_fb: B, hardware_async_flip_supported: bool) -> Self {
        Self {
            current_fb: Some(initial_current_fb),
            pending_fb: None,
            next_fb: None,
            hardware_async_flip_supported,
            async_flip_rejected_for_config: false,
        }
    }

    #[cfg(test)]
    fn async_flip_rejected(&self) -> bool {
        self.async_flip_rejected_for_config
    }

    fn effective_tearing_supported(&self) -> bool {
        self.hardware_async_flip_supported && !self.async_flip_rejected_for_config
    }

    fn reset_async_rejection(&mut self) {
        self.async_flip_rejected_for_config = false;
    }

    fn ensure_next_buffer<E>(&mut self, acquire: impl FnOnce() -> Result<B, E>) -> Result<&B, E> {
        if self.next_fb.is_none() {
            let slot = acquire()?;
            self.next_fb = Some(slot);
        }
        // Safe because `self.next_fb` is guaranteed `Some` above.
        match self.next_fb.as_ref() {
            Some(slot) => Ok(slot),
            None => unreachable!("next_fb initialized immediately above"),
        }
    }

    fn submit_next_buffer<S: FlipSubmitter<B>>(
        &mut self,
        tearing_active: bool,
        commit_pending: bool,
        submitter: &mut S,
    ) -> Result<FlipSubmissionOutcome, FlipSubmitError<S::Error>> {
        if self.pending_fb.is_some() {
            return Err(FlipSubmitError::FlipAlreadyPending);
        }
        let Some(slot) = self.next_fb.take() else {
            return Err(FlipSubmitError::NoBuffer);
        };

        let mode = select_drm_flip_mode(
            tearing_active && self.hardware_async_flip_supported,
            commit_pending,
            self.async_flip_rejected_for_config,
        );

        match mode {
            FlipMode::Async => match submitter.submit_async(&slot) {
                Ok(()) => {
                    submitter.on_submitted(&slot);
                    self.pending_fb = Some(slot);
                    Ok(FlipSubmissionOutcome {
                        mode_used: FlipMode::Async,
                        fell_back_to_sync: false,
                    })
                }
                Err(async_err) => {
                    if submitter.is_device_inactive(&async_err) {
                        self.next_fb = Some(slot);
                        return Err(FlipSubmitError::DeviceInactive);
                    }
                    let transient_busy = submitter.is_async_transient_busy(&async_err);
                    if !transient_busy {
                        submitter.on_async_rejected(&async_err);
                        self.async_flip_rejected_for_config = true;
                    }
                    match submitter.submit_sync(&slot) {
                        Ok(()) => {
                            submitter.on_submitted(&slot);
                            self.pending_fb = Some(slot);
                            Ok(FlipSubmissionOutcome {
                                mode_used: FlipMode::Sync,
                                fell_back_to_sync: !transient_busy,
                            })
                        }
                        Err(sync_err) => {
                            if submitter.is_device_inactive(&sync_err) {
                                self.next_fb = Some(slot);
                                Err(FlipSubmitError::DeviceInactive)
                            } else {
                                Err(FlipSubmitError::Failed(sync_err))
                            }
                        }
                    }
                }
            },
            FlipMode::Sync => match submitter.submit_sync(&slot) {
                Ok(()) => {
                    submitter.on_submitted(&slot);
                    self.pending_fb = Some(slot);
                    Ok(FlipSubmissionOutcome {
                        mode_used: FlipMode::Sync,
                        fell_back_to_sync: false,
                    })
                }
                Err(sync_err) => {
                    if submitter.is_device_inactive(&sync_err) {
                        self.next_fb = Some(slot);
                        Err(FlipSubmitError::DeviceInactive)
                    } else {
                        Err(FlipSubmitError::Failed(sync_err))
                    }
                }
            },
        }
    }

    fn on_vblank(&mut self) -> bool {
        if let Some(pending) = self.pending_fb.take() {
            self.current_fb = Some(pending);
            true
        } else {
            false
        }
    }
}

/// Pure state coordinator for KMS scanout gating across VBlank page-flips,
/// `libseat` VT switches (`PauseSession` / `ActivateSession`), `udev` hotplug
/// events, and transient render/flip failures.
#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DrmScanoutTracker {
    pacer: crate::output_config::FramePacer,
    session_active: bool,
    has_scanout: bool,
    pending_hotplug: bool,
    last_render_failed: bool,
}

#[cfg(any(feature = "drm-kms", test))]
impl DrmScanoutTracker {
    const fn new(refresh_mhz: u32, has_scanout: bool) -> Self {
        Self {
            pacer: crate::output_config::FramePacer::new(refresh_mhz),
            session_active: true,
            has_scanout,
            pending_hotplug: false,
            last_render_failed: false,
        }
    }

    fn can_commit(&self, needs_redraw: bool) -> bool {
        self.session_active
            && self.has_scanout
            && needs_redraw
            && self.pacer.decide_commit() == crate::output_config::CommitDecision::CommitNow
    }

    #[cfg(test)]
    fn next_dispatch_timeout(
        &self,
        needs_redraw: bool,
        idle_poll: std::time::Duration,
    ) -> std::time::Duration {
        if self.can_commit(needs_redraw) && !self.last_render_failed {
            std::time::Duration::ZERO
        } else {
            idle_poll
        }
    }

    fn next_dispatch_timeout_opt(
        &self,
        needs_redraw: bool,
        has_active_ipc_clients: bool,
        backoff_poll: std::time::Duration,
    ) -> Option<std::time::Duration> {
        if self.can_commit(needs_redraw) && !self.last_render_failed {
            Some(std::time::Duration::ZERO)
        } else if self.last_render_failed || has_active_ipc_clients {
            Some(backoff_poll)
        } else {
            None
        }
    }

    const fn has_pending_vblank(&self) -> bool {
        self.pacer.pending_vblank()
    }

    fn next_dispatch_timeout_for_power(
        &self,
        applied_power_mode: OutputPowerMode,
        target_power_mode: OutputPowerMode,
        dirty_or_redraw: bool,
        dpms_off_retry_pending: bool,
        has_active_ipc_clients: bool,
        backoff_poll: std::time::Duration,
    ) -> Option<std::time::Duration> {
        let dpms_retry = self.session_active
            && !self.has_pending_vblank()
            && (dpms_off_retry_pending
                || (target_power_mode == OutputPowerMode::Off
                    && applied_power_mode == OutputPowerMode::On));
        if applied_power_mode == OutputPowerMode::Off && target_power_mode == OutputPowerMode::Off {
            return if has_active_ipc_clients || dpms_retry {
                Some(backoff_poll)
            } else {
                None
            };
        }
        let scanout_needs_redraw = applied_power_mode == OutputPowerMode::On
            && target_power_mode == OutputPowerMode::On
            && dirty_or_redraw;
        self.next_dispatch_timeout_opt(
            scanout_needs_redraw,
            has_active_ipc_clients || dpms_retry,
            backoff_poll,
        )
    }

    fn clear_render_failure(&mut self) {
        self.last_render_failed = false;
    }

    fn on_flip_queued(&mut self) -> u64 {
        self.last_render_failed = false;
        self.pacer.mark_commit_scheduled()
    }

    fn on_flip_failed(&mut self) {
        self.last_render_failed = true;
    }

    fn on_vblank(&mut self) {
        self.last_render_failed = false;
        self.pacer.on_vblank();
    }

    fn on_pause_session(&mut self) {
        self.session_active = false;
        self.last_render_failed = false;
        self.pacer.on_vblank();
    }

    fn on_udev_hotplug(&mut self) -> HotplugDecision {
        if self.session_active {
            self.pending_hotplug = false;
            HotplugDecision::ReconfigureNow
        } else {
            self.pending_hotplug = true;
            HotplugDecision::DeferUntilActivate
        }
    }

    fn on_activate_session(&mut self) -> ActivateDecision {
        self.session_active = true;
        self.last_render_failed = false;
        self.pacer.on_vblank();
        if self.pending_hotplug || !self.has_scanout {
            self.pending_hotplug = false;
            ActivateDecision::ReconfigureScanout
        } else {
            ActivateDecision::ResetExistingBuffers
        }
    }

    /// Preserves any in-flight `pending_vblank` state when an active-session udev event
    /// resolves to the exact same connector, CRTC, and hardware mode.
    fn on_active_scanout_unchanged(&mut self) {
        self.has_scanout = true;
        self.last_render_failed = false;
    }

    fn on_scanout_reconfigured(&mut self, refresh_mhz: Option<u32>) {
        self.last_render_failed = false;
        match refresh_mhz {
            Some(mhz) => {
                self.has_scanout = true;
                self.pacer = crate::output_config::FramePacer::new(mhz);
            }
            None => {
                self.has_scanout = false;
                self.pacer.on_vblank();
            }
        }
    }

    #[cfg(test)]
    const fn vblank_period(&self) -> std::time::Duration {
        self.pacer.vblank_period()
    }

    const fn frame_callback_interval(&self, tearing_active: bool) -> std::time::Duration {
        self.pacer.frame_callback_interval(tearing_active)
    }

    fn screencopy_dispatch(&self, flip_damaged: bool, has_immediate: bool) -> Option<bool> {
        if !self.session_active {
            None
        } else if flip_damaged {
            Some(true)
        } else if has_immediate {
            Some(false)
        } else {
            None
        }
    }
}

/// Outcome of attempting to transition an active DRM scanout from `OutputPowerMode::On`
/// to `OutputPowerMode::Off` via `DrmSurface::clear()`.
#[cfg(any(feature = "drm-kms", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DpmsOffOutcome<E> {
    /// A page-flip is still in flight; defer `DrmSurface::clear()` until VBlank settles.
    DeferredPendingVBlank,
    /// `DrmSurface::clear()` succeeded and the scanout is now DPMS-Off.
    Applied,
    /// `DrmSurface::clear()` failed; keep `applied_power_mode = OutputPowerMode::On`
    /// and schedule a backoff retry.
    RetryPending(E),
}

/// Mutable scanout power/lock fields updated by DPMS-Off transitions and VT-switch resets.
#[cfg(any(feature = "drm-kms", test))]
struct DpmsOffState<'a> {
    applied_power_mode: &'a mut OutputPowerMode,
    needs_dpms_restore_commit: &'a mut bool,
    dirty: &'a mut bool,
    locked_frame_queued: &'a mut bool,
    dpms_off_retry_pending: &'a mut bool,
}

/// Applies an `OutputPowerMode::On -> OutputPowerMode::Off` transition via `clear_surface`:
/// - Defers without calling `clear_surface` while a page-flip VBlank is in flight.
/// - On `Ok(())`, marks the scanout DPMS-Off and clears any pending retry flag without
///   fabricating VBlank completion.
/// - On `Err(err)`, keeps `applied_power_mode = OutputPowerMode::On` and marks a DPMS-Off
///   retry pending so subsequent wakeups retry `clear_surface`.
#[cfg(any(feature = "drm-kms", test))]
fn try_apply_dpms_off_clear<E>(
    state: DpmsOffState<'_>,
    tracker: &mut DrmScanoutTracker,
    clear_surface: impl FnOnce() -> Result<(), E>,
) -> DpmsOffOutcome<E> {
    if tracker.has_pending_vblank() {
        return DpmsOffOutcome::DeferredPendingVBlank;
    }
    match clear_surface() {
        Ok(()) => {
            *state.applied_power_mode = OutputPowerMode::Off;
            *state.needs_dpms_restore_commit = true;
            *state.dirty = false;
            *state.locked_frame_queued = false;
            *state.dpms_off_retry_pending = false;
            tracker.clear_render_failure();
            DpmsOffOutcome::Applied
        }
        Err(err) => {
            *state.applied_power_mode = OutputPowerMode::On;
            *state.dpms_off_retry_pending = true;
            DpmsOffOutcome::RetryPending(err)
        }
    }
}

/// Resets per-scanout DPMS and session-lock tracking after VT-switch activation so the
/// subsequent `sync_output_power()` pass re-applies `DrmSurface::clear()` for any panel
/// whose target power mode remains `OutputPowerMode::Off`.
#[cfg(any(feature = "drm-kms", test))]
fn reset_dpms_state_after_vt_switch(state: DpmsOffState<'_>) {
    *state.applied_power_mode = OutputPowerMode::On;
    *state.needs_dpms_restore_commit = true;
    *state.dirty = true;
    *state.locked_frame_queued = false;
    *state.dpms_off_retry_pending = false;
}

/// Returns `true` when the DRM backend may confirm a pending `ext_session_lock_v1.locked`
/// event: the session must be active, and every active scanout must either be DPMS-Off or
/// have already queued a locked blackout/lock-surface frame (vacuously `true` when zero
/// outputs are connected).
#[cfg(any(feature = "drm-kms", test))]
fn drm_can_confirm_session_lock(
    session_active: bool,
    scanout_states: &[(OutputPowerMode, bool)],
) -> bool {
    if !session_active {
        return false;
    }
    scanout_states
        .iter()
        .all(|&(applied_power_mode, locked_frame_queued)| {
            applied_power_mode == OutputPowerMode::Off || locked_frame_queued
        })
}

/// Selects a compatible CRTC for a connector, preferring its current CRTC when uncontested,
/// then any compatible CRTC not currently bound to another connector's active encoder, and
/// finally falling back to any compatible CRTC.
#[cfg(any(feature = "drm-kms", test))]
fn choose_crtc_avoiding_busy<C: Copy + Eq>(
    current_crtc: Option<C>,
    current_crtc_allowed: bool,
    encoder_possible_crtcs: &[Vec<C>],
    busy_crtcs: &[C],
) -> Option<C> {
    if let Some(crtc) = current_crtc {
        if current_crtc_allowed && !busy_crtcs.contains(&crtc) {
            return Some(crtc);
        }
    }

    for possible in encoder_possible_crtcs {
        if let Some(&free_crtc) = possible.iter().find(|crtc| !busy_crtcs.contains(crtc)) {
            return Some(free_crtc);
        }
    }

    if let Some(crtc) = current_crtc {
        if current_crtc_allowed {
            return Some(crtc);
        }
    }

    encoder_possible_crtcs
        .iter()
        .flat_map(|possible| possible.iter().copied())
        .next()
}

/// Applies `TYCHO_POINTER_*` and `TYCHO_TOUCHPAD_*` settings from [`CompositorInputConfig`]
/// to a single `libinput` device handle when the corresponding capability is supported.
#[cfg(feature = "drm-kms")]
pub fn apply_libinput_device_config(
    device: &mut smithay::reexports::input::Device,
    cfg: &crate::input::CompositorInputConfig,
) {
    use smithay::reexports::input::AccelProfile;

    if device.config_accel_is_available() {
        let target_profile = match cfg.pointer_accel_profile {
            crate::input::PointerAccelProfile::Flat => AccelProfile::Flat,
            crate::input::PointerAccelProfile::Adaptive => AccelProfile::Adaptive,
        };
        if device.config_accel_profiles().contains(&target_profile) {
            let _ = device.config_accel_set_profile(target_profile);
        }
        let _ = device.config_accel_set_speed(cfg.pointer_accel_speed.clamp(-1.0, 1.0));
    }

    if device.config_scroll_has_natural_scroll() {
        let _ = device.config_scroll_set_natural_scroll_enabled(cfg.pointer_natural_scroll);
    }

    if device.config_tap_finger_count() > 0 {
        let _ = device.config_tap_set_enabled(cfg.touchpad_tap_to_click);
    }
}

/// Runs the native TTY `DRM/KMS + GBM/EGL + libseat + libinput + udev` compositor backend.
#[cfg(feature = "drm-kms")]
pub fn run_drm_compositor(config: DrmBackendConfig) -> Result<(), DrmBackendError> {
    use std::os::fd::AsFd;
    use std::time::Duration;

    use calloop::generic::Generic;
    use calloop::{EventLoop, Interest, Mode as CalloopMode, PostAction};
    use smithay::backend::allocator::dmabuf::{AsDmabuf, Dmabuf};
    use smithay::backend::allocator::format::get_opaque;
    use smithay::backend::allocator::gbm::{GbmAllocator, GbmBuffer, GbmBufferFlags, GbmDevice};
    use smithay::backend::allocator::{Format, Fourcc, Modifier, Slot, Swapchain};
    use smithay::backend::drm::gbm::{framebuffer_from_bo, GbmFramebuffer};
    use smithay::backend::drm::{
        DrmDevice, DrmDeviceFd, DrmError, DrmEvent, DrmSurface, GbmBufferedSurfaceError,
        PlaneConfig, PlaneDamageClips, PlaneState, VrrSupport,
    };
    use smithay::backend::egl::{EGLContext, EGLDisplay};
    use smithay::backend::input::{
        AbsolutePositionEvent, Event as InputEventTrait, InputEvent, KeyboardKeyEvent,
        PointerButtonEvent, PointerMotionEvent, TouchEvent,
    };
    use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
    use smithay::backend::renderer::glow::GlowRenderer;
    use smithay::backend::renderer::{Bind, ImportDma};
    use smithay::backend::session::libseat::LibSeatSession;
    use smithay::backend::session::{Event as SessionEvent, Session};
    use smithay::backend::udev::{primary_gpu, UdevBackend, UdevEvent};
    use smithay::desktop::layer_map_for_output;
    use smithay::desktop::utils::send_frames_surface_tree;
    use smithay::input::pointer::CursorImageStatus;
    use smithay::output::Mode as SmithayOutputMode;
    use smithay::reexports::drm::control::atomic::AtomicModeReq;
    use smithay::reexports::drm::control::{
        connector, crtc, plane, property, AtomicCommitFlags, Device as ControlDevice,
        Mode as DrmControlMode, ModeTypeFlags, PageFlipFlags,
    };
    use smithay::reexports::drm::{Device as DrmBasicDevice, DriverCapability};
    use smithay::reexports::input::{Device as LibinputDevice, Libinput};
    use smithay::reexports::rustix::fs::OFlags;
    use smithay::utils::{DeviceFd, Logical, Physical, Rectangle, Size, Transform};

    use std::cell::RefCell;
    use std::collections::HashSet;
    use std::rc::Rc;

    use crate::state::{init_headless_compositor, HeadlessBootstrap};

    const BACKOFF_POLL_INTERVAL: Duration = Duration::from_millis(16);

    // Validate any configured output profiles up front so invalid scale/connector specs fail fast.
    let _ = arrange_outputs(&config.output_profiles)
        .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;

    let (mut session, session_notifier) =
        LibSeatSession::new().map_err(|err| DrmBackendError::SessionInit(err.to_string()))?;
    let seat_name = session.seat();

    let udev_backend =
        UdevBackend::new(&seat_name).map_err(|err| DrmBackendError::UdevInit(err.to_string()))?;
    let gpu_path = primary_gpu(&seat_name)
        .map_err(|err| DrmBackendError::UdevInit(err.to_string()))?
        .ok_or(DrmBackendError::NoPrimaryGpu)?;

    let gpu_fd = session
        .open(
            &gpu_path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )
        .map_err(|err| {
            DrmBackendError::DrmDevice(format!("failed to open {}: {err}", gpu_path.display()))
        })?;
    let drm_fd = DrmDeviceFd::new(DeviceFd::from(gpu_fd));

    let (mut drm_device, drm_notifier) = DrmDevice::new(drm_fd.clone(), true)
        .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;
    let gbm_device =
        GbmDevice::new(drm_fd).map_err(|err| DrmBackendError::GbmInit(err.to_string()))?;

    // SAFETY: `gbm_device` is a valid, live GBM device opened through `libseat` and kept alive
    // for the lifetime of the EGL display and Glow renderer.
    let egl_display = unsafe { EGLDisplay::new(gbm_device.clone()) }
        .map_err(|err| DrmBackendError::EglInit(err.to_string()))?;
    let egl_context =
        EGLContext::new(&egl_display).map_err(|err| DrmBackendError::EglInit(err.to_string()))?;
    // SAFETY: `egl_context` is freshly created from `egl_display` and exclusively owned here.
    let renderer = unsafe { GlowRenderer::new(egl_context) }
        .map_err(|err| DrmBackendError::RendererInit(err.to_string()))?;

    struct SelectedDrmOutput {
        connector: connector::Handle,
        connector_name: String,
        crtc: crtc::Handle,
        drm_mode: DrmControlMode,
        resolved: ResolvedOutput,
        transform: Transform,
    }

    /// Drains any unread kernel DRM events from the non-blocking device fd after
    /// scanout teardown or VT-switch reset so stale pre-reset `Event::PageFlip`
    /// notifications cannot prematurely unlatch the next surface's `pending_fb`.
    fn drain_stale_drm_events(drm: &DrmDevice) {
        for _ in 0..64 {
            match drm.receive_events() {
                Ok(mut events) => {
                    if events.next().is_none() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }

    fn resolve_connector_crtc(
        drm: &DrmDevice,
        res_handles: &smithay::reexports::drm::control::ResourceHandles,
        conn_info: &connector::Info,
        assigned_crtcs: &[crtc::Handle],
        busy_crtcs: &[crtc::Handle],
    ) -> Option<crtc::Handle> {
        let (current_crtc, current_crtc_allowed) = match conn_info
            .current_encoder()
            .and_then(|enc| drm.get_encoder(enc).ok())
        {
            Some(enc_info) => match enc_info.crtc() {
                Some(crtc) => {
                    let allowed = !assigned_crtcs.contains(&crtc)
                        && res_handles
                            .filter_crtcs(enc_info.possible_crtcs())
                            .contains(&crtc);
                    (Some(crtc), allowed)
                }
                None => (None, false),
            },
            None => (None, false),
        };

        let encoder_possible_crtcs: Vec<Vec<crtc::Handle>> = conn_info
            .encoders()
            .iter()
            .filter_map(|&enc_handle| drm.get_encoder(enc_handle).ok())
            .map(|enc_info| {
                res_handles
                    .filter_crtcs(enc_info.possible_crtcs())
                    .into_iter()
                    .filter(|crtc| !assigned_crtcs.contains(crtc))
                    .collect()
            })
            .collect();

        choose_crtc_avoiding_busy(
            current_crtc,
            current_crtc_allowed,
            &encoder_possible_crtcs,
            busy_crtcs,
        )
    }

    struct ConnectedDrmLayout {
        selected: Vec<SelectedDrmOutput>,
        all_connected_heads: Vec<WlrOutputHeadDescriptor>,
        connected_names: HashSet<String>,
    }

    fn select_connected_drm_outputs(
        drm: &DrmDevice,
        profiles: &[OutputProfileConfig],
        disabled_connectors: &HashSet<String>,
        output_transforms: &HashMap<String, Transform>,
    ) -> Result<ConnectedDrmLayout, DrmBackendError> {
        let res_handles = drm
            .resource_handles()
            .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;

        let connector_infos: Vec<(connector::Handle, connector::Info)> = res_handles
            .connectors()
            .iter()
            .filter_map(|&handle| {
                drm.get_connector(handle, true)
                    .ok()
                    .map(|info| (handle, info))
            })
            .collect();

        struct EligibleConnector {
            connector: connector::Handle,
            connector_name: String,
            crtc: crtc::Handle,
            hw_modes: Vec<DrmControlMode>,
            candidates: Vec<DrmModeCandidate>,
            physical_size_mm: (i32, i32),
        }

        let mut assigned_crtcs: Vec<crtc::Handle> = Vec::new();
        let mut eligible: Vec<EligibleConnector> = Vec::new();
        let mut disabled_heads: Vec<WlrOutputHeadDescriptor> = Vec::new();
        let mut connected_names: HashSet<String> = HashSet::new();

        for (connector_handle, conn_info) in &connector_infos {
            if conn_info.state() != connector::State::Connected || conn_info.modes().is_empty() {
                continue;
            }

            let conn_name = format!(
                "{}-{}",
                conn_info.interface().as_str(),
                conn_info.interface_id()
            );
            connected_names.insert(conn_name.clone());

            let (phys_w_mm, phys_h_mm) = conn_info.size().unwrap_or((0, 0));
            let physical_size_mm = (phys_w_mm as i32, phys_h_mm as i32);

            let hw_modes = conn_info.modes().to_vec();
            let candidates: Vec<DrmModeCandidate> = hw_modes
                .iter()
                .map(|mode| {
                    let (w, h) = mode.size();
                    let refresh_mhz = SmithayOutputMode::from(*mode).refresh.max(0) as u32;
                    let preferred = mode.mode_type().contains(ModeTypeFlags::PREFERRED);
                    DrmModeCandidate {
                        size_px: (u32::from(w), u32::from(h)),
                        refresh_mhz,
                        preferred,
                    }
                })
                .collect();

            if disabled_connectors.contains(&conn_name) {
                let modes: Vec<((u32, u32), u32, bool)> = candidates
                    .iter()
                    .map(|c| (c.size_px, c.refresh_mhz, c.preferred))
                    .collect();
                let current_mode = candidates
                    .iter()
                    .find(|c| c.preferred)
                    .or_else(|| candidates.first())
                    .map(|c| (c.size_px, c.refresh_mhz))
                    .unwrap_or(((1920, 1080), 60_000));
                disabled_heads.push(WlrOutputHeadDescriptor {
                    name: conn_name.clone(),
                    description: format!("Project-Tycho {conn_name}"),
                    make: "Project-Tycho".to_string(),
                    model: conn_name,
                    serial_number: String::new(),
                    physical_size_mm,
                    modes,
                    enabled: false,
                    current_mode,
                    position: (0, 0),
                    transform:
                        smithay::reexports::wayland_server::protocol::wl_output::Transform::Normal,
                    scale: 1.0,
                    adaptive_sync_enabled: false,
                    vrr_supported: false,
                });
                continue;
            }

            let mut busy_crtcs = assigned_crtcs.clone();
            for (other_handle, other_info) in &connector_infos {
                if *other_handle == *connector_handle
                    || other_info.state() != connector::State::Connected
                {
                    continue;
                }
                if let Some(crtc) = other_info
                    .current_encoder()
                    .and_then(|enc| drm.get_encoder(enc).ok())
                    .and_then(|enc_info| enc_info.crtc())
                {
                    if !busy_crtcs.contains(&crtc) {
                        busy_crtcs.push(crtc);
                    }
                }
            }

            let Some(crtc) =
                resolve_connector_crtc(drm, &res_handles, conn_info, &assigned_crtcs, &busy_crtcs)
            else {
                tracing::warn!(
                    connector = %conn_name,
                    "no free compatible CRTC available for connected DRM output; skipping"
                );
                continue;
            };
            assigned_crtcs.push(crtc);

            eligible.push(EligibleConnector {
                connector: *connector_handle,
                connector_name: conn_name,
                crtc,
                hw_modes,
                candidates,
                physical_size_mm,
            });
        }

        if eligible.is_empty() {
            return Ok(ConnectedDrmLayout {
                selected: Vec::new(),
                all_connected_heads: disabled_heads,
                connected_names,
            });
        }

        let connected_pairs: Vec<(String, Vec<DrmModeCandidate>)> = eligible
            .iter()
            .map(|entry| (entry.connector_name.clone(), entry.candidates.clone()))
            .collect();
        let planned = plan_drm_outputs_for_connectors_with_transforms(
            &connected_pairs,
            profiles,
            output_transforms,
        )
        .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;

        let mut selected = Vec::with_capacity(planned.len());
        let mut all_connected_heads = Vec::with_capacity(planned.len() + disabled_heads.len());
        for (entry, (resolved, chosen_candidate, transform)) in eligible.into_iter().zip(planned) {
            if let Some(mode_idx) = entry
                .candidates
                .iter()
                .position(|candidate| *candidate == chosen_candidate)
            {
                let modes: Vec<((u32, u32), u32, bool)> = entry
                    .candidates
                    .iter()
                    .map(|c| (c.size_px, c.refresh_mhz, c.preferred))
                    .collect();
                all_connected_heads.push(WlrOutputHeadDescriptor {
                    name: entry.connector_name.clone(),
                    description: format!("Project-Tycho {}", entry.connector_name),
                    make: "Project-Tycho".to_string(),
                    model: entry.connector_name.clone(),
                    serial_number: String::new(),
                    physical_size_mm: entry.physical_size_mm,
                    modes,
                    enabled: true,
                    current_mode: (resolved.physical_px, resolved.refresh_mhz),
                    position: (resolved.logical_rect.x, resolved.logical_rect.y),
                    transform: crate::wlr_output_management::smithay_transform_to_wl(transform),
                    scale: resolved.scale,
                    adaptive_sync_enabled: resolved.vrr != VrrMode::Off,
                    vrr_supported: false,
                });
                selected.push(SelectedDrmOutput {
                    connector: entry.connector,
                    connector_name: entry.connector_name,
                    crtc: entry.crtc,
                    drm_mode: entry.hw_modes[mode_idx],
                    resolved,
                    transform,
                });
            }
        }
        all_connected_heads.extend(disabled_heads);

        Ok(ConnectedDrmLayout {
            selected,
            all_connected_heads,
            connected_names,
        })
    }

    fn find_plane_property_handle(
        dev: &impl ControlDevice,
        plane_handle: plane::Handle,
        name: &str,
    ) -> Option<property::Handle> {
        let props = dev.get_properties(plane_handle).ok()?;
        let (ids, _) = props.as_props_and_values();
        for &id in ids {
            let Ok(info) = dev.get_property(id) else {
                continue;
            };
            if info.name().to_str() == Ok(name) {
                return Some(id);
            }
        }
        None
    }

    enum SubmitIoOrDrmError {
        AsyncIo(std::io::Error),
        SyncDrm(DrmError),
    }

    type FormatInitOk = (Slot<GbmBuffer>, Swapchain<GbmAllocator<DrmDeviceFd>>, bool);
    type FormatInitErr = (
        GbmAllocator<DrmDeviceFd>,
        GbmBufferedSurfaceError<std::io::Error>,
    );

    struct DrmFlipSubmitter<'a> {
        swapchain: &'a mut Swapchain<GbmAllocator<DrmDeviceFd>>,
        drm: &'a DrmSurface,
        primary_fb_id_prop: Option<property::Handle>,
        damage: Option<Vec<Rectangle<i32, Physical>>>,
        connector_name: &'a str,
        force_sync_commit: bool,
    }

    impl FlipSubmitter<Slot<GbmBuffer>> for DrmFlipSubmitter<'_> {
        type Error = SubmitIoOrDrmError;

        fn on_submitted(&mut self, slot: &Slot<GbmBuffer>) {
            self.swapchain.submitted(slot);
        }

        fn submit_async(&mut self, slot: &Slot<GbmBuffer>) -> Result<(), Self::Error> {
            let fb_handle = *slot
                .userdata()
                .get::<GbmFramebuffer>()
                .ok_or_else(|| {
                    SubmitIoOrDrmError::AsyncIo(std::io::Error::other(
                        "missing cached GbmFramebuffer on swapchain slot",
                    ))
                })?
                .as_ref();
            if self.drm.is_legacy() {
                ControlDevice::page_flip(
                    self.drm,
                    self.drm.crtc(),
                    fb_handle,
                    PageFlipFlags::EVENT | PageFlipFlags::ASYNC,
                    None,
                )
                .map_err(SubmitIoOrDrmError::AsyncIo)
            } else {
                let Some(fb_id_prop) = self.primary_fb_id_prop else {
                    return Err(SubmitIoOrDrmError::AsyncIo(std::io::Error::new(
                        std::io::ErrorKind::Unsupported,
                        "primary plane missing FB_ID property",
                    )));
                };
                // Linux atomic KMS rejects PAGE_FLIP_ASYNC if any property other than
                // the primary plane's FB_ID changes.
                let mut req = AtomicModeReq::new();
                req.add_property(
                    self.drm.plane(),
                    fb_id_prop,
                    property::Value::Framebuffer(Some(fb_handle)),
                );
                ControlDevice::atomic_commit(
                    self.drm,
                    AtomicCommitFlags::PAGE_FLIP_EVENT
                        | AtomicCommitFlags::PAGE_FLIP_ASYNC
                        | AtomicCommitFlags::NONBLOCK,
                    req,
                )
                .map_err(SubmitIoOrDrmError::AsyncIo)
            }
        }

        fn submit_sync(&mut self, slot: &Slot<GbmBuffer>) -> Result<(), Self::Error> {
            let fb_handle = *slot
                .userdata()
                .get::<GbmFramebuffer>()
                .ok_or(SubmitIoOrDrmError::SyncDrm(DrmError::DeviceInactive))?
                .as_ref();
            let mode = self.drm.pending_mode();
            let src =
                Rectangle::from_size((i32::from(mode.size().0), i32::from(mode.size().1)).into())
                    .to_f64();
            let dst =
                Rectangle::from_size((i32::from(mode.size().0), i32::from(mode.size().1)).into());
            let damage_clips = self.damage.as_ref().and_then(|rects| {
                PlaneDamageClips::from_damage(self.drm.device_fd(), src, dst, rects.clone())
                    .ok()
                    .flatten()
            });
            let plane_state = PlaneState {
                handle: self.drm.plane(),
                config: Some(PlaneConfig {
                    src,
                    dst,
                    transform: Transform::Normal,
                    alpha: 1.0,
                    damage_clips: damage_clips.as_ref().map(|d| d.blob()),
                    fb: fb_handle,
                    fence: None,
                }),
            };
            if self.drm.commit_pending() || self.force_sync_commit {
                self.drm
                    .commit([plane_state], true)
                    .map_err(SubmitIoOrDrmError::SyncDrm)
            } else {
                self.drm
                    .page_flip([plane_state], true)
                    .map_err(SubmitIoOrDrmError::SyncDrm)
            }
        }

        fn is_device_inactive(&self, err: &Self::Error) -> bool {
            match err {
                SubmitIoOrDrmError::SyncDrm(DrmError::DeviceInactive) => true,
                SubmitIoOrDrmError::AsyncIo(io_err) => io_error_is_device_inactive(io_err),
                SubmitIoOrDrmError::SyncDrm(_) => false,
            }
        }

        fn is_async_transient_busy(&self, err: &Self::Error) -> bool {
            match err {
                SubmitIoOrDrmError::AsyncIo(io_err) => io_error_is_async_transient_busy(io_err),
                SubmitIoOrDrmError::SyncDrm(_) => false,
            }
        }

        fn on_async_rejected(&mut self, err: &Self::Error) {
            if let SubmitIoOrDrmError::AsyncIo(io_err) = err {
                tracing::warn!(
                    connector = %self.connector_name,
                    error = %io_err,
                    "DRM driver rejected async page-flip; latching synchronous fallback for current scanout config"
                );
            }
        }
    }

    /// Direct `DrmSurface` + `Swapchain<GbmAllocator<DrmDeviceFd>>` scanout wrapper that
    /// caches a [`GbmFramebuffer`] per swapchain slot and supports both synchronous commits
    /// and real kernel `DRM_MODE_PAGE_FLIP_ASYNC` (legacy and atomic `FB_ID`-only) flips
    /// with automatic synchronous fallback on driver rejection (`EINVAL`).
    struct AsyncGbmScanoutSurface {
        lifecycle: AsyncFlipBufferLifecycle<Slot<GbmBuffer>>,
        swapchain: Swapchain<GbmAllocator<DrmDeviceFd>>,
        drm: DrmSurface,
        is_opaque: bool,
        primary_fb_id_prop: Option<property::Handle>,
    }

    impl AsyncGbmScanoutSurface {
        fn new(
            drm: DrmSurface,
            mut allocator: GbmAllocator<DrmDeviceFd>,
            color_formats: &[Fourcc],
            renderer_formats: impl IntoIterator<Item = Format>,
            hardware_async_flip_supported: bool,
        ) -> Result<Self, GbmBufferedSurfaceError<std::io::Error>> {
            let renderer_formats: Vec<Format> = renderer_formats.into_iter().collect();
            let mut last_err: Option<GbmBufferedSurfaceError<std::io::Error>> = None;

            for &code in color_formats {
                match Self::try_init_format(&drm, allocator, &renderer_formats, code) {
                    Ok((initial_slot, swapchain, is_opaque)) => {
                        let primary_fb_id_prop = if drm.is_legacy() {
                            None
                        } else {
                            find_plane_property_handle(&drm, drm.plane(), "FB_ID")
                        };
                        let effective_hw_async = hardware_async_flip_supported
                            && (drm.is_legacy() || primary_fb_id_prop.is_some());
                        return Ok(Self {
                            lifecycle: AsyncFlipBufferLifecycle::new(
                                initial_slot,
                                effective_hw_async,
                            ),
                            swapchain,
                            drm,
                            is_opaque,
                            primary_fb_id_prop,
                        });
                    }
                    Err((returned_alloc, err)) => {
                        allocator = returned_alloc;
                        last_err = Some(err);
                    }
                }
            }

            Err(last_err.unwrap_or(GbmBufferedSurfaceError::NoSupportedPlaneFormat))
        }

        fn try_init_format(
            drm: &DrmSurface,
            allocator: GbmAllocator<DrmDeviceFd>,
            renderer_formats: &[Format],
            code: Fourcc,
        ) -> Result<FormatInitOk, FormatInitErr> {
            let opaque_code = get_opaque(code).unwrap_or(code);
            let mut plane_formats: Vec<Format> = Vec::new();
            for &fmt in drm.plane_info().formats.iter() {
                if (fmt.code == code || fmt.code == opaque_code) && !plane_formats.contains(&fmt) {
                    plane_formats.push(fmt);
                }
            }
            if plane_formats.is_empty() {
                return Err((allocator, GbmBufferedSurfaceError::NoSupportedPlaneFormat));
            }

            let matching_renderer: Vec<Format> = renderer_formats
                .iter()
                .copied()
                .filter(|fmt| fmt.code == code)
                .collect();
            if matching_renderer.is_empty() {
                return Err((
                    allocator,
                    GbmBufferedSurfaceError::NoSupportedRendererFormat,
                ));
            }

            let modifiers: Vec<Modifier> = if (plane_formats.len() == 1
                && plane_formats[0].modifier == Modifier::Invalid
                && matching_renderer
                    .iter()
                    .all(|fmt| fmt.modifier != Modifier::Invalid)
                && matching_renderer
                    .iter()
                    .any(|fmt| fmt.modifier == Modifier::Linear))
                || (matching_renderer.len() == 1
                    && matching_renderer[0].modifier == Modifier::Invalid
                    && plane_formats
                        .iter()
                        .all(|fmt| fmt.modifier != Modifier::Invalid)
                    && plane_formats
                        .iter()
                        .any(|fmt| fmt.modifier == Modifier::Linear))
            {
                vec![Modifier::Invalid]
            } else {
                let mut intersected = Vec::new();
                for fmt in &plane_formats {
                    if matching_renderer
                        .iter()
                        .any(|rf| rf.modifier == fmt.modifier)
                        && !intersected.contains(&fmt.modifier)
                    {
                        intersected.push(fmt.modifier);
                    }
                }
                intersected
            };

            let mode = drm.pending_mode();
            let mut swapchain = Swapchain::new(
                allocator,
                u32::from(mode.size().0),
                u32::from(mode.size().1),
                code,
                modifiers,
            );

            let buffer = match swapchain.acquire() {
                Ok(Some(slot)) => slot,
                Ok(None) => {
                    return Err((
                        swapchain.allocator,
                        GbmBufferedSurfaceError::NoFreeSlotsError,
                    ));
                }
                Err(err) => {
                    return Err((swapchain.allocator, GbmBufferedSurfaceError::GbmError(err)));
                }
            };

            let use_opaque = !plane_formats.iter().any(|fmt| fmt.code == code);
            let fb = match framebuffer_from_bo(drm.device_fd(), &buffer, use_opaque) {
                Ok(fb) => fb,
                Err(err) => {
                    return Err((
                        swapchain.allocator,
                        GbmBufferedSurfaceError::DrmError(err.into()),
                    ));
                }
            };
            if let Err(err) = buffer.export() {
                return Err((swapchain.allocator, err.into()));
            }
            let fb_handle = *fb.as_ref();
            buffer.userdata().insert_if_missing(|| fb);

            let plane_state = PlaneState {
                handle: drm.plane(),
                config: Some(PlaneConfig {
                    src: Rectangle::from_size(
                        (i32::from(mode.size().0), i32::from(mode.size().1)).into(),
                    )
                    .to_f64(),
                    dst: Rectangle::from_size(
                        (i32::from(mode.size().0), i32::from(mode.size().1)).into(),
                    ),
                    alpha: 1.0,
                    transform: Transform::Normal,
                    damage_clips: None,
                    fb: fb_handle,
                    fence: None,
                }),
            };

            match drm.test_state([plane_state], true) {
                Ok(()) => Ok((buffer, swapchain, use_opaque)),
                Err(err) => Err((swapchain.allocator, err.into())),
            }
        }

        fn next_buffer(&mut self) -> Result<(Dmabuf, u8), GbmBufferedSurfaceError<std::io::Error>> {
            if !self.drm.is_active() {
                return Err(GbmBufferedSurfaceError::DrmError(DrmError::DeviceInactive));
            }
            let swapchain = &mut self.swapchain;
            let drm = &self.drm;
            let is_opaque = self.is_opaque;
            let slot = self.lifecycle.ensure_next_buffer(
                || -> Result<Slot<GbmBuffer>, GbmBufferedSurfaceError<std::io::Error>> {
                    let slot = swapchain
                        .acquire()
                        .map_err(GbmBufferedSurfaceError::GbmError)?
                        .ok_or(GbmBufferedSurfaceError::NoFreeSlotsError)?;
                    if slot.userdata().get::<GbmFramebuffer>().is_none() {
                        let fb = framebuffer_from_bo(drm.device_fd(), &slot, is_opaque)
                            .map_err(|err| GbmBufferedSurfaceError::DrmError(err.into()))?;
                        slot.userdata().insert_if_missing(|| fb);
                    }
                    Ok(slot)
                },
            )?;
            Ok((slot.export()?, slot.age()))
        }

        fn queue_buffer_with_tearing(
            &mut self,
            damage: Option<Vec<Rectangle<i32, Physical>>>,
            tearing_active: bool,
            force_sync_commit: bool,
            connector_name: &str,
        ) -> Result<FlipSubmissionOutcome, GbmBufferedSurfaceError<std::io::Error>> {
            if !self.drm.is_active() {
                return Err(GbmBufferedSurfaceError::DrmError(DrmError::DeviceInactive));
            }
            let commit_pending = self.drm.commit_pending() || force_sync_commit;
            let mut submitter = DrmFlipSubmitter {
                swapchain: &mut self.swapchain,
                drm: &self.drm,
                primary_fb_id_prop: self.primary_fb_id_prop,
                damage,
                connector_name,
                force_sync_commit,
            };

            let result =
                self.lifecycle
                    .submit_next_buffer(tearing_active, commit_pending, &mut submitter);

            match result {
                Ok(outcome) => Ok(outcome),
                Err(FlipSubmitError::NoBuffer) => Err(GbmBufferedSurfaceError::NoBuffer),
                Err(FlipSubmitError::FlipAlreadyPending) => {
                    Err(GbmBufferedSurfaceError::NoFreeSlotsError)
                }
                Err(FlipSubmitError::DeviceInactive) => {
                    Err(GbmBufferedSurfaceError::DrmError(DrmError::DeviceInactive))
                }
                Err(FlipSubmitError::Failed(SubmitIoOrDrmError::SyncDrm(err))) => {
                    Err(GbmBufferedSurfaceError::DrmError(err))
                }
                Err(FlipSubmitError::Failed(SubmitIoOrDrmError::AsyncIo(err))) => {
                    Err(GbmBufferedSurfaceError::GbmError(err))
                }
            }
        }

        fn frame_submitted(&mut self) -> Result<(), GbmBufferedSurfaceError<std::io::Error>> {
            let _ = self.lifecycle.on_vblank();
            Ok(())
        }

        fn reset_buffers(&mut self) {
            self.swapchain.reset_buffers();
        }

        fn surface(&self) -> &DrmSurface {
            &self.drm
        }

        fn vrr_supported(&self, conn: connector::Handle) -> Result<VrrSupport, DrmError> {
            self.drm.vrr_supported(conn)
        }

        fn vrr_enabled(&self) -> bool {
            self.drm.vrr_enabled()
        }

        fn use_vrr(&self, vrr: bool) -> Result<(), DrmError> {
            self.drm.use_vrr(vrr)
        }

        fn effective_tearing_supported(&self) -> bool {
            self.lifecycle.effective_tearing_supported()
        }

        fn reset_async_rejection(&mut self) {
            self.lifecycle.reset_async_rejection();
        }
    }

    struct ActiveScanout {
        gbm_surface: AsyncGbmScanoutSurface,
        buffer_state: ScanoutBufferState,
        tracker: DrmScanoutTracker,
        dirty: bool,
        connector: connector::Handle,
        connector_name: String,
        crtc: crtc::Handle,
        drm_mode: DrmControlMode,
        vrr_support: VrrSupportState,
        last_attempted_vrr: Option<bool>,
        applied_power_mode: OutputPowerMode,
        needs_dpms_restore_commit: bool,
        locked_frame_queued: bool,
        dpms_off_retry_pending: bool,
    }

    impl VtSwitchSurfaceReset for ActiveScanout {
        type StateError = DrmError;
        type FrameError = String;

        fn has_cached_next_buffer(&self) -> bool {
            self.buffer_state.has_cached_next_buffer()
        }

        fn reset_drm_surface_state(&self) -> Result<(), Self::StateError> {
            self.gbm_surface.surface().reset_state()
        }

        fn clear_pending_frame(&mut self) -> Result<(), Self::FrameError> {
            self.gbm_surface
                .frame_submitted()
                .map_err(|err| err.to_string())
        }

        fn reset_swapchain_buffers(&mut self) {
            self.gbm_surface.reset_buffers();
            self.gbm_surface.reset_async_rejection();
            self.buffer_state.reset();
            self.last_attempted_vrr = None;
        }
    }

    fn build_gbm_scanout_surface(
        drm: &mut DrmDevice,
        gbm_device: &GbmDevice<DrmDeviceFd>,
        renderer: &GlowRenderer,
        selected: &SelectedDrmOutput,
    ) -> Result<ActiveScanout, DrmBackendError> {
        let drm_surface = drm
            .create_surface(selected.crtc, selected.drm_mode, &[selected.connector])
            .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;
        let async_cap = if drm_surface.is_legacy() {
            DriverCapability::ASyncPageFlip
        } else {
            DriverCapability::AtomicASyncPageFlip
        };
        let hardware_async_flip_supported =
            matches!(DrmBasicDevice::get_driver_capability(drm, async_cap), Ok(v) if v != 0);
        let allocator = GbmAllocator::new(
            gbm_device.clone(),
            GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
        );
        let renderer_formats = Bind::<Dmabuf>::supported_formats(renderer).unwrap_or_default();
        let gbm_surface = AsyncGbmScanoutSurface::new(
            drm_surface,
            allocator,
            &[
                Fourcc::Abgr8888,
                Fourcc::Xbgr8888,
                Fourcc::Argb8888,
                Fourcc::Xrgb8888,
            ],
            renderer_formats,
            hardware_async_flip_supported,
        )
        .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;

        let vrr_support = match gbm_surface.vrr_supported(selected.connector) {
            Ok(VrrSupport::Supported) => VrrSupportState::Supported,
            Ok(VrrSupport::RequiresModeset) => VrrSupportState::RequiresModeset,
            Ok(VrrSupport::NotSupported) | Err(_) => VrrSupportState::NotSupported,
        };

        Ok(ActiveScanout {
            gbm_surface,
            buffer_state: ScanoutBufferState::new(),
            tracker: DrmScanoutTracker::new(selected.resolved.refresh_mhz, true),
            dirty: true,
            connector: selected.connector,
            connector_name: selected.connector_name.clone(),
            crtc: selected.crtc,
            drm_mode: selected.drm_mode,
            vrr_support,
            last_attempted_vrr: None,
            applied_power_mode: OutputPowerMode::On,
            needs_dpms_restore_commit: false,
            locked_frame_queued: false,
            dpms_off_retry_pending: false,
        })
    }

    let empty_disabled: HashSet<String> = HashSet::new();
    let empty_transforms: HashMap<String, Transform> = HashMap::new();
    let initial_layout = select_connected_drm_outputs(
        &drm_device,
        &config.output_profiles,
        &empty_disabled,
        &empty_transforms,
    )?;
    let initial_selected = initial_layout.selected;
    if initial_selected.is_empty() {
        return Err(DrmBackendError::NoConnectedOutput);
    }

    let mut initial_scanouts = Vec::with_capacity(initial_selected.len());
    let mut initial_resolved = Vec::with_capacity(initial_selected.len());
    let mut last_build_err: Option<DrmBackendError> = None;
    for selected in &initial_selected {
        match build_gbm_scanout_surface(&mut drm_device, &gbm_device, &renderer, selected) {
            Ok(scanout) => {
                initial_scanouts.push(scanout);
                initial_resolved.push(selected.resolved.clone());
            }
            Err(err) => {
                tracing::error!(
                    connector = %selected.connector_name,
                    error = %err,
                    "failed to initialize GBM scanout surface for connector"
                );
                last_build_err = Some(err);
            }
        }
    }
    if initial_scanouts.is_empty() {
        return Err(last_build_err.unwrap_or(DrmBackendError::NoConnectedOutput));
    }

    let primary_w = initial_resolved[0].logical_rect.width.max(1);
    let primary_h = initial_resolved[0].logical_rect.height.max(1);

    let mut libinput_context =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.into());
    libinput_context
        .udev_assign_seat(&seat_name)
        .map_err(|()| DrmBackendError::InputInit(format!("failed to assign seat `{seat_name}`")))?;
    let libinput_backend = LibinputInputBackend::new(libinput_context.clone());

    let ipc_socket_path = resolve_drm_ipc_socket_path(config.ipc_socket_path);
    let mut bootstrap = init_headless_compositor(primary_w, primary_h, ipc_socket_path)?;
    let dmabuf_formats = renderer.dmabuf_formats().into_iter().collect();
    let _ = bootstrap.state.init_dmabuf_global(dmabuf_formats);
    let renderer = Rc::new(RefCell::new(renderer));
    let renderer_for_dmabuf = Rc::clone(&renderer);
    bootstrap.state.set_dmabuf_validator(move |dmabuf| {
        renderer_for_dmabuf
            .try_borrow_mut()
            .is_ok_and(|mut r| r.import_dmabuf(dmabuf, None).is_ok())
    });

    bootstrap.state.apply_resolved_outputs(&initial_resolved);
    bootstrap
        .state
        .sync_wlr_output_heads(initial_layout.all_connected_heads);
    for scanout in &initial_scanouts {
        bootstrap.state.update_named_output_hardware_caps(
            &scanout.connector_name,
            scanout.vrr_support,
            scanout.gbm_surface.vrr_enabled(),
            scanout.gbm_surface.effective_tearing_supported(),
        );
    }

    if config.enable_xwayland {
        #[cfg(feature = "xwayland")]
        bootstrap
            .state
            .spawn_xwayland(bootstrap.event_loop.handle())
            .map_err(DrmBackendError::XWayland)?;
        #[cfg(not(feature = "xwayland"))]
        return Err(DrmBackendError::XWayland(
            "XWayland support is not compiled in (rebuild tycho-compositor with `--features xwayland`)"
                .to_string(),
        ));
    }

    let wayland_loop_fd = bootstrap
        .event_loop
        .as_fd()
        .try_clone_to_owned()
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    struct DrmRuntime {
        // Fields are ordered top-to-bottom in reverse initialization order so Rust's
        // top-to-bottom field drop tears down GBM/DRM surfaces and Wayland state before
        // `GlowRenderer` -> `EGLDisplay` -> `GbmDevice` -> `DrmDevice`.
        scanouts: Vec<ActiveScanout>,
        bootstrap: HeadlessBootstrap,
        renderer: Rc<RefCell<GlowRenderer>>,
        _egl_display: EGLDisplay,
        gbm_device: GbmDevice<DrmDeviceFd>,
        drm: DrmDevice,
        libinput_devices: Vec<LibinputDevice>,
        libinput: Libinput,
        output_profiles: Vec<OutputProfileConfig>,
        output_transforms: HashMap<String, Transform>,
        disabled_connectors: HashSet<String>,
        session_active: bool,
        pending_hotplug: bool,
    }

    impl DrmRuntime {
        fn drop_all_scanouts_and_drain_events(&mut self) {
            if !self.scanouts.is_empty() {
                self.scanouts.clear();
                drain_stale_drm_events(&self.drm);
            }
        }

        fn reset_existing_scanouts_after_vt_switch(&mut self) -> bool {
            let mut all_kept = !self.scanouts.is_empty();
            let existing = std::mem::take(&mut self.scanouts);
            let mut kept_scanouts = Vec::with_capacity(existing.len());
            for scanout in existing {
                let mut slot = Some(scanout);
                if try_reset_scanout_after_vt_switch(&mut slot) {
                    if let Some(mut active) = slot {
                        reset_dpms_state_after_vt_switch(DpmsOffState {
                            applied_power_mode: &mut active.applied_power_mode,
                            needs_dpms_restore_commit: &mut active.needs_dpms_restore_commit,
                            dirty: &mut active.dirty,
                            locked_frame_queued: &mut active.locked_frame_queued,
                            dpms_off_retry_pending: &mut active.dpms_off_retry_pending,
                        });
                        kept_scanouts.push(active);
                    }
                } else {
                    all_kept = false;
                }
            }
            self.scanouts = kept_scanouts;
            drain_stale_drm_events(&self.drm);
            all_kept
        }

        fn logical_output_bounds(&self) -> (i32, i32, i32, i32) {
            let mut min_x = i32::MAX;
            let mut min_y = i32::MAX;
            let mut max_x = i32::MIN;
            let mut max_y = i32::MIN;
            let mut found = false;
            for output in self.bootstrap.state.active_outputs() {
                if let Some(rect) = self.bootstrap.state.output_logical_rect(&output.name()) {
                    min_x = min_x.min(rect.x);
                    min_y = min_y.min(rect.y);
                    max_x = max_x.max(rect.x.saturating_add(rect.width as i32));
                    max_y = max_y.max(rect.y.saturating_add(rect.height as i32));
                    found = true;
                }
            }
            if found && max_x > min_x && max_y > min_y {
                (min_x, min_y, (max_x - min_x).max(1), (max_y - min_y).max(1))
            } else {
                let (w, h) = self.bootstrap.state.workspaces.output_dimensions();
                (0, 0, (w as i32).max(1), (h as i32).max(1))
            }
        }

        fn propagate_redraw_dirty(&mut self) {
            if self.bootstrap.state.take_needs_redraw() {
                for scanout in &mut self.scanouts {
                    scanout.dirty = true;
                }
            }
        }

        fn next_dispatch_timeout(&self, backoff_poll: Duration) -> Option<Duration> {
            let has_ipc = self.bootstrap.state.has_active_ipc_clients();
            let needs_redraw = self.bootstrap.state.needs_redraw();
            if self.scanouts.is_empty() {
                return if has_ipc { Some(backoff_poll) } else { None };
            }
            let mut timeout: Option<Duration> = None;
            for scanout in &self.scanouts {
                let target_power = self
                    .bootstrap
                    .state
                    .output_power_mode(&scanout.connector_name)
                    .unwrap_or(OutputPowerMode::On);
                match scanout.tracker.next_dispatch_timeout_for_power(
                    scanout.applied_power_mode,
                    target_power,
                    scanout.dirty || needs_redraw,
                    scanout.dpms_off_retry_pending,
                    has_ipc,
                    backoff_poll,
                ) {
                    Some(Duration::ZERO) => return Some(Duration::ZERO),
                    Some(d) => timeout = Some(timeout.map_or(d, |cur| cur.min(d))),
                    None => {}
                }
            }
            timeout
        }

        fn sync_output_power(&mut self) {
            if !self.session_active {
                return;
            }
            let mut any_restored = false;
            for scanout in &mut self.scanouts {
                let target_mode = self
                    .bootstrap
                    .state
                    .output_power_mode(&scanout.connector_name)
                    .unwrap_or(OutputPowerMode::On);
                match (scanout.applied_power_mode, target_mode) {
                    (OutputPowerMode::On, OutputPowerMode::Off) => {
                        let outcome = try_apply_dpms_off_clear(
                            DpmsOffState {
                                applied_power_mode: &mut scanout.applied_power_mode,
                                needs_dpms_restore_commit: &mut scanout.needs_dpms_restore_commit,
                                dirty: &mut scanout.dirty,
                                locked_frame_queued: &mut scanout.locked_frame_queued,
                                dpms_off_retry_pending: &mut scanout.dpms_off_retry_pending,
                            },
                            &mut scanout.tracker,
                            || scanout.gbm_surface.surface().clear(),
                        );
                        match outcome {
                            DpmsOffOutcome::DeferredPendingVBlank => {
                                tracing::debug!(
                                    connector = %scanout.connector_name,
                                    "deferring DPMS clear until in-flight page-flip VBlank settles"
                                );
                            }
                            DpmsOffOutcome::Applied => {}
                            DpmsOffOutcome::RetryPending(DrmError::DeviceInactive) => {
                                tracing::debug!(
                                    connector = %scanout.connector_name,
                                    "deferring DPMS clear while DRM device is inactive; will retry"
                                );
                            }
                            DpmsOffOutcome::RetryPending(err) => {
                                tracing::warn!(
                                    connector = %scanout.connector_name,
                                    error = %err,
                                    "failed to clear DRM surface for DPMS off; keeping power mode On and scheduling retry"
                                );
                            }
                        }
                    }
                    (OutputPowerMode::Off, OutputPowerMode::On) => {
                        scanout.applied_power_mode = OutputPowerMode::On;
                        scanout.needs_dpms_restore_commit = true;
                        scanout.dirty = true;
                        scanout.locked_frame_queued = false;
                        scanout.dpms_off_retry_pending = false;
                        scanout.tracker.clear_render_failure();
                        scanout.gbm_surface.reset_async_rejection();
                        any_restored = true;
                    }
                    (OutputPowerMode::On, OutputPowerMode::On) => {
                        scanout.dpms_off_retry_pending = false;
                    }
                    (OutputPowerMode::Off, OutputPowerMode::Off) => {}
                }
            }
            if any_restored {
                self.bootstrap.state.request_redraw();
            }
        }

        fn sync_vrr_and_tearing(&mut self) {
            let locked = self.bootstrap.state.is_session_locked();
            let has_fullscreen = self.bootstrap.state.has_fullscreen_window();
            let mut any_vrr_changed = false;

            for scanout in &mut self.scanouts {
                if scanout.applied_power_mode == OutputPowerMode::Off {
                    continue;
                }
                let vrr_mode = self
                    .bootstrap
                    .state
                    .output_display_state_for(&scanout.connector_name)
                    .map(|display| display.vrr_mode)
                    .unwrap_or(VrrMode::Off);

                let desired_vrr = resolve_target_vrr_enabled(
                    vrr_mode,
                    scanout.vrr_support,
                    locked,
                    has_fullscreen,
                );
                let actual_vrr = scanout.gbm_surface.vrr_enabled();
                if desired_vrr == actual_vrr {
                    scanout.last_attempted_vrr = None;
                } else if should_attempt_vrr_update(
                    desired_vrr,
                    actual_vrr,
                    scanout.last_attempted_vrr,
                ) {
                    scanout.last_attempted_vrr = Some(desired_vrr);
                    match scanout.gbm_surface.use_vrr(desired_vrr) {
                        Ok(()) => {
                            any_vrr_changed = true;
                            scanout.dirty = true;
                            scanout.last_attempted_vrr = None;
                            scanout.gbm_surface.reset_async_rejection();
                        }
                        Err(err) => {
                            tracing::warn!(
                                connector = %scanout.connector_name,
                                desired_vrr,
                                error = %err,
                                "failed to update DRM VRR state; keeping scanout intact"
                            );
                        }
                    }
                }
                let actual_vrr = scanout.gbm_surface.vrr_enabled();
                let connector_name = scanout.connector_name.clone();
                let vrr_support = scanout.vrr_support;
                let async_flip_supported = scanout.gbm_surface.effective_tearing_supported();

                self.bootstrap.state.update_named_output_hardware_caps(
                    &connector_name,
                    vrr_support,
                    actual_vrr,
                    async_flip_supported,
                );
            }

            if any_vrr_changed {
                self.bootstrap.state.request_redraw();
            }
        }

        fn apply_wlr_output_reconfigure(&mut self, reconfig: WlrOutputReconfigure) {
            for profile in reconfig.profiles {
                if let Some(existing) = self
                    .output_profiles
                    .iter_mut()
                    .find(|p| p.connector == profile.connector)
                {
                    *existing = profile;
                } else {
                    self.output_profiles.push(profile);
                }
            }
            for (connector, transform) in reconfig.transforms {
                self.output_transforms.insert(connector, transform);
            }
            self.disabled_connectors = reconfig.disabled_connectors.into_iter().collect();
            self.reconfigure_scanout(ReconfigureReason::ActiveHotplug);
        }

        fn reconfigure_scanout(&mut self, reason: ReconfigureReason) {
            let layout = match select_connected_drm_outputs(
                &self.drm,
                &self.output_profiles,
                &self.disabled_connectors,
                &self.output_transforms,
            ) {
                Ok(layout) => layout,
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "failed to enumerate DRM outputs after udev/session event; awaiting hotplug"
                    );
                    self.drop_all_scanouts_and_drain_events();
                    self.bootstrap.state.apply_resolved_outputs(&[]);
                    return;
                }
            };
            self.disabled_connectors
                .retain(|name| layout.connected_names.contains(name));
            let selected_list = layout.selected;
            let mut all_connected_heads = layout.all_connected_heads;

            if selected_list.is_empty() {
                tracing::warn!(
                    "no connected DRM output after udev/session event; awaiting hotplug"
                );
                self.drop_all_scanouts_and_drain_events();
                self.bootstrap.state.apply_resolved_outputs(&[]);
                self.bootstrap
                    .state
                    .sync_wlr_output_heads(all_connected_heads);
                return;
            }

            let mut existing_scanouts = std::mem::take(&mut self.scanouts);
            let mut planned_slots: Vec<Option<(ActiveScanout, ResolvedOutput, Transform)>> =
                std::iter::repeat_with(|| None)
                    .take(selected_list.len())
                    .collect();
            let mut to_build: Vec<(usize, SelectedDrmOutput)> = Vec::new();
            let mut dropped_any = false;

            for (idx, mut selected) in selected_list.into_iter().enumerate() {
                let existing_pos = existing_scanouts.iter().position(|active| {
                    active.connector == selected.connector
                        && active.crtc == selected.crtc
                        && active.drm_mode == selected.drm_mode
                });

                if let Some(pos) = existing_pos {
                    let mut active = existing_scanouts.swap_remove(pos);
                    // Preserve any live runtime IPC VRR/tearing overrides for unchanged connectors.
                    if let Some(live_display) = self
                        .bootstrap
                        .state
                        .output_display_state_for(&selected.connector_name)
                    {
                        selected.resolved.vrr = live_display.vrr_mode;
                        selected.resolved.allow_tearing = live_display.allow_tearing;
                    }

                    let kept = match unchanged_scanout_action(reason) {
                        UnchangedScanoutAction::PreserveInFlightFlip => {
                            active.tracker.on_active_scanout_unchanged();
                            active.dirty = true;
                            Some(active)
                        }
                        UnchangedScanoutAction::RefreshSurfaceState => {
                            match active.gbm_surface.surface().reset_state() {
                                Ok(()) => {
                                    active.last_attempted_vrr = None;
                                    active.gbm_surface.reset_async_rejection();
                                    active.tracker.on_active_scanout_unchanged();
                                    active.dirty = true;
                                    Some(active)
                                }
                                Err(err) => {
                                    tracing::warn!(
                                        connector = %selected.connector_name,
                                        error = %err,
                                        "failed to refresh DRM surface state after failed commit; rebuilding scanout"
                                    );
                                    dropped_any = true;
                                    None
                                }
                            }
                        }
                        UnchangedScanoutAction::ResetAfterVtSwitch => {
                            let mut slot = Some(active);
                            if try_reset_scanout_after_vt_switch(&mut slot) {
                                slot.map(|mut reset_active| {
                                    reset_active.tracker.on_scanout_reconfigured(Some(
                                        selected.resolved.refresh_mhz,
                                    ));
                                    reset_dpms_state_after_vt_switch(DpmsOffState {
                                        applied_power_mode: &mut reset_active.applied_power_mode,
                                        needs_dpms_restore_commit: &mut reset_active
                                            .needs_dpms_restore_commit,
                                        dirty: &mut reset_active.dirty,
                                        locked_frame_queued: &mut reset_active.locked_frame_queued,
                                        dpms_off_retry_pending: &mut reset_active
                                            .dpms_off_retry_pending,
                                    });
                                    reset_active
                                })
                            } else {
                                dropped_any = true;
                                None
                            }
                        }
                    };

                    if let Some(active) = kept {
                        planned_slots[idx] = Some((active, selected.resolved, selected.transform));
                    } else {
                        to_build.push((idx, selected));
                    }
                } else {
                    to_build.push((idx, selected));
                }
            }

            // Release any disconnected or replaced CRTC surfaces before allocating replacements.
            if !existing_scanouts.is_empty() {
                existing_scanouts.clear();
                dropped_any = true;
            }
            if dropped_any {
                drain_stale_drm_events(&self.drm);
            }

            for (idx, selected) in to_build {
                let build_result = {
                    let renderer = self.renderer.borrow();
                    build_gbm_scanout_surface(&mut self.drm, &self.gbm_device, &renderer, &selected)
                };
                match build_result {
                    Ok(mut new_scanout) => {
                        if !self.session_active {
                            new_scanout.tracker.on_pause_session();
                        }
                        planned_slots[idx] =
                            Some((new_scanout, selected.resolved, selected.transform));
                    }
                    Err(err) => {
                        tracing::error!(
                            connector = %selected.connector_name,
                            error = %err,
                            "failed to rebuild GBM scanout surface after DRM reconfigure"
                        );
                    }
                }
            }

            let mut next_scanouts = Vec::with_capacity(planned_slots.len());
            let mut next_resolved_with_transforms = Vec::with_capacity(planned_slots.len());
            for (scanout, resolved, transform) in planned_slots.into_iter().flatten() {
                next_scanouts.push(scanout);
                next_resolved_with_transforms.push((resolved, transform));
            }

            self.scanouts = next_scanouts;
            self.bootstrap
                .state
                .apply_resolved_outputs_with_transforms(&next_resolved_with_transforms, false);
            for head in &mut all_connected_heads {
                if let Some(scanout) = self.scanouts.iter().find(|s| s.connector_name == head.name)
                {
                    head.vrr_supported = scanout.vrr_support != VrrSupportState::NotSupported;
                    head.adaptive_sync_enabled = scanout.gbm_surface.vrr_enabled();
                }
                if let Some(out) = self
                    .bootstrap
                    .state
                    .active_outputs()
                    .into_iter()
                    .find(|o| o.name() == head.name)
                {
                    head.transform = crate::wlr_output_management::smithay_transform_to_wl(
                        out.current_transform(),
                    );
                }
            }
            self.bootstrap
                .state
                .sync_wlr_output_heads(all_connected_heads);
            self.sync_output_power();
            self.sync_vrr_and_tearing();
            self.bootstrap.state.request_redraw();
        }

        fn render_and_queue_flips(&mut self) -> bool {
            self.propagate_redraw_dirty();

            if !self.bootstrap.state.is_session_locked() {
                for scanout in &mut self.scanouts {
                    scanout.locked_frame_queued = false;
                }
            }

            let mut any_flip_damaged = false;
            let mut need_reconfigure = false;

            for idx in 0..self.scanouts.len() {
                let target_power = self
                    .bootstrap
                    .state
                    .output_power_mode(&self.scanouts[idx].connector_name)
                    .unwrap_or(OutputPowerMode::On);
                if self.scanouts[idx].applied_power_mode == OutputPowerMode::Off
                    || target_power == OutputPowerMode::Off
                {
                    continue;
                }

                if !self.scanouts[idx]
                    .tracker
                    .can_commit(self.scanouts[idx].dirty)
                {
                    continue;
                }

                let connector_name = self.scanouts[idx].connector_name.clone();
                let (mut dmabuf, age) = match self.scanouts[idx].gbm_surface.next_buffer() {
                    Ok(buf) => buf,
                    Err(err) => {
                        let fail_kind = if matches!(err, GbmBufferedSurfaceError::AsDmabufError(_))
                        {
                            NextBufferFailureKind::AfterSlotCached
                        } else {
                            NextBufferFailureKind::BeforeSlotCached
                        };
                        self.scanouts[idx]
                            .buffer_state
                            .on_next_buffer_failed(fail_kind);
                        tracing::error!(
                            connector = %connector_name,
                            error = %err,
                            "failed to acquire next GBM scanout buffer"
                        );
                        self.scanouts[idx].tracker.on_flip_failed();
                        continue;
                    }
                };
                let render_age = self.scanouts[idx].buffer_state.on_next_buffer_acquired(age);

                let render_damage = {
                    let mut renderer = self.renderer.borrow_mut();
                    let mut framebuffer = match renderer.bind(&mut dmabuf) {
                        Ok(fb) => fb,
                        Err(err) => {
                            tracing::error!(
                                connector = %connector_name,
                                error = %err,
                                "failed to bind GBM dmabuf on GlowRenderer"
                            );
                            self.scanouts[idx]
                                .buffer_state
                                .on_render_failed_before_queue();
                            self.scanouts[idx].tracker.on_flip_failed();
                            continue;
                        }
                    };

                    match crate::capture::render_named_output_or_lock_glow(
                        &mut self.bootstrap.state,
                        &connector_name,
                        &mut renderer,
                        &mut framebuffer,
                        render_age,
                        None,
                        true,
                    ) {
                        Ok(damage) => damage,
                        Err(err) => {
                            tracing::error!(
                                connector = %connector_name,
                                error = %err,
                                "DRM render_named_output_or_lock_glow failed"
                            );
                            self.scanouts[idx]
                                .buffer_state
                                .on_render_failed_before_queue();
                            self.scanouts[idx].tracker.on_flip_failed();
                            continue;
                        }
                    }
                };

                let flip_damaged = render_damage
                    .as_ref()
                    .is_some_and(|rects| !rects.is_empty());
                let force_sync_commit = self.scanouts[idx].needs_dpms_restore_commit;
                let was_modeset_commit =
                    self.scanouts[idx].gbm_surface.surface().commit_pending() || force_sync_commit;
                let allow_tearing = self
                    .bootstrap
                    .state
                    .output_display_state_for(&connector_name)
                    .is_some_and(|display| display.allow_tearing);
                let tearing_active = self.bootstrap.state.should_tear_next_frame(
                    allow_tearing,
                    self.scanouts[idx].gbm_surface.effective_tearing_supported(),
                );
                let vrr_support = self.scanouts[idx].vrr_support;
                let actual_vrr = self.scanouts[idx].gbm_surface.vrr_enabled();

                match self.scanouts[idx].gbm_surface.queue_buffer_with_tearing(
                    render_damage,
                    tearing_active,
                    force_sync_commit,
                    &connector_name,
                ) {
                    Ok(outcome) => {
                        self.scanouts[idx]
                            .buffer_state
                            .on_queue_buffer_result(QueueBufferOutcome::Queued);
                        self.scanouts[idx].dirty = false;
                        self.scanouts[idx].needs_dpms_restore_commit = false;
                        if outcome.fell_back_to_sync {
                            self.bootstrap.state.update_named_output_hardware_caps(
                                &connector_name,
                                vrr_support,
                                actual_vrr,
                                false,
                            );
                        }
                        let _ = self.scanouts[idx].tracker.on_flip_queued();
                        if self.bootstrap.state.is_session_locked() {
                            self.scanouts[idx].locked_frame_queued = true;
                        }

                        let elapsed = self.bootstrap.state.start_time.elapsed();
                        let used_async_flip = outcome.mode_used == FlipMode::Async;
                        let refresh_interval = Some(
                            self.scanouts[idx]
                                .tracker
                                .frame_callback_interval(used_async_flip),
                        );
                        if let Some(output) = self
                            .bootstrap
                            .state
                            .active_outputs()
                            .into_iter()
                            .find(|out| out.name() == connector_name)
                        {
                            if self.bootstrap.state.is_session_locked() {
                                if let Some(lock_surface) = self
                                    .bootstrap
                                    .state
                                    .lock_surface_for_output(&connector_name)
                                {
                                    send_frames_surface_tree(
                                        lock_surface.wl_surface(),
                                        &output,
                                        elapsed,
                                        refresh_interval,
                                        |_, _| Some(output.clone()),
                                    );
                                }
                            } else {
                                for window in self.bootstrap.state.space.elements() {
                                    window.send_frame(
                                        &output,
                                        elapsed,
                                        refresh_interval,
                                        |_, _| Some(output.clone()),
                                    );
                                }
                                let layer_map = layer_map_for_output(&output);
                                for layer in layer_map.layers() {
                                    layer.send_frame(&output, elapsed, refresh_interval, |_, _| {
                                        Some(output.clone())
                                    });
                                }
                            }
                            if let CursorImageStatus::Surface(cursor_surface) =
                                self.bootstrap.state.cursor_status()
                            {
                                send_frames_surface_tree(
                                    &cursor_surface,
                                    &output,
                                    elapsed,
                                    refresh_interval,
                                    |_, _| Some(output.clone()),
                                );
                            }
                        }
                        any_flip_damaged |= flip_damaged;
                    }
                    Err(err) => {
                        let outcome = if matches!(
                            err,
                            GbmBufferedSurfaceError::DrmError(DrmError::DeviceInactive)
                        ) {
                            QueueBufferOutcome::RejectedBeforeTake
                        } else {
                            QueueBufferOutcome::SubmitFailedAfterTake
                        };
                        self.scanouts[idx]
                            .buffer_state
                            .on_queue_buffer_result(outcome);
                        tracing::error!(
                            connector = %connector_name,
                            error = %err,
                            "failed to queue GBM buffer for KMS page-flip"
                        );

                        match flip_submit_failure_action(outcome, was_modeset_commit) {
                            FlipSubmitFailureAction::BackoffOnly => {}
                            FlipSubmitFailureAction::ResetSurfaceStateOrReconfigure => {
                                let reset_ok = self.scanouts[idx]
                                    .gbm_surface
                                    .surface()
                                    .reset_state()
                                    .is_ok();
                                if !reset_ok {
                                    need_reconfigure = true;
                                }
                            }
                            FlipSubmitFailureAction::ReconfigureScanout => {
                                need_reconfigure = true;
                            }
                        }
                        self.scanouts[idx].tracker.on_flip_failed();
                        if need_reconfigure {
                            break;
                        }
                    }
                }
            }

            if need_reconfigure {
                self.reconfigure_scanout(ReconfigureReason::FailedCommitRecovery);
            }

            if self.bootstrap.state.is_session_locked() {
                let scanout_states: Vec<(OutputPowerMode, bool)> = self
                    .scanouts
                    .iter()
                    .map(|scanout| (scanout.applied_power_mode, scanout.locked_frame_queued))
                    .collect();
                if drm_can_confirm_session_lock(self.session_active, &scanout_states) {
                    let _ = self.bootstrap.state.confirm_pending_session_lock();
                }
            }

            any_flip_damaged
        }
    }

    let mut drm_loop: EventLoop<'static, DrmRuntime> =
        EventLoop::try_new().map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    let handle = drm_loop.handle();
    handle
        .insert_source(
            Generic::new(wayland_loop_fd, Interest::READ, CalloopMode::Level),
            |_, _, _| Ok(PostAction::Continue),
        )
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    // Register `drm_notifier` before `session_notifier` and `udev_backend` so completed
    // VBlank events ready in the same `epoll_wait` batch settle before session/hotplug transitions.
    handle
        .insert_source(drm_notifier, |event, _meta, runtime| match event {
            DrmEvent::VBlank(vblank_crtc) => {
                if let Some(scanout) = runtime
                    .scanouts
                    .iter_mut()
                    .find(|scanout| scanout.crtc == vblank_crtc)
                {
                    if let Err(err) = scanout.gbm_surface.frame_submitted() {
                        tracing::warn!(
                            connector = %scanout.connector_name,
                            error = %err,
                            "GBM surface frame_submitted failed on VBlank"
                        );
                    }
                    scanout.tracker.on_vblank();
                }
            }
            DrmEvent::Error(err) => {
                tracing::error!(error = %err, "DRM device event error");
            }
        })
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    handle
        .insert_source(session_notifier, |event, _, runtime| match event {
            SessionEvent::PauseSession => {
                runtime.session_active = false;
                for scanout in &mut runtime.scanouts {
                    scanout.tracker.on_pause_session();
                }
                runtime.libinput.suspend();
                runtime.drm.pause();
            }
            SessionEvent::ActivateSession => {
                if let Err(()) = runtime.libinput.resume() {
                    tracing::error!("failed to resume libinput on session activation");
                }
                if let Err(err) = runtime.drm.activate(false) {
                    tracing::error!(error = %err, "failed to activate DRM device on session activation");
                }
                runtime.session_active = true;
                let mut decision = if runtime.pending_hotplug || runtime.scanouts.is_empty() {
                    ActivateDecision::ReconfigureScanout
                } else {
                    ActivateDecision::ResetExistingBuffers
                };
                runtime.pending_hotplug = false;
                for scanout in &mut runtime.scanouts {
                    if scanout.tracker.on_activate_session() == ActivateDecision::ReconfigureScanout
                    {
                        decision = ActivateDecision::ReconfigureScanout;
                    }
                }
                match decision {
                    ActivateDecision::ReconfigureScanout => {
                        runtime.reconfigure_scanout(ReconfigureReason::SessionActivate);
                    }
                    ActivateDecision::ResetExistingBuffers => {
                        if runtime.reset_existing_scanouts_after_vt_switch() {
                            runtime.sync_output_power();
                            runtime.sync_vrr_and_tearing();
                            runtime.bootstrap.state.request_redraw();
                        } else {
                            runtime.reconfigure_scanout(ReconfigureReason::SessionActivate);
                        }
                    }
                }
            }
        })
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    handle
        .insert_source(udev_backend, |event, _, runtime| {
            let has_scanout = !runtime.scanouts.is_empty();
            let action = match event {
                UdevEvent::Added { device_id, .. } => classify_udev_device_event(
                    UdevEventKind::Added,
                    device_id,
                    runtime.drm.device_id(),
                    has_scanout,
                ),
                UdevEvent::Changed { device_id } => classify_udev_device_event(
                    UdevEventKind::Changed,
                    device_id,
                    runtime.drm.device_id(),
                    has_scanout,
                ),
                UdevEvent::Removed { device_id } => classify_udev_device_event(
                    UdevEventKind::Removed,
                    device_id,
                    runtime.drm.device_id(),
                    has_scanout,
                ),
            };
            match action {
                UdevEventAction::Ignore => {}
                UdevEventAction::Hotplug => {
                    let decision = if runtime.scanouts.is_empty() {
                        if runtime.session_active {
                            runtime.pending_hotplug = false;
                            HotplugDecision::ReconfigureNow
                        } else {
                            runtime.pending_hotplug = true;
                            HotplugDecision::DeferUntilActivate
                        }
                    } else {
                        let mut d = HotplugDecision::ReconfigureNow;
                        for scanout in &mut runtime.scanouts {
                            d = scanout.tracker.on_udev_hotplug();
                        }
                        if d == HotplugDecision::DeferUntilActivate {
                            runtime.pending_hotplug = true;
                        }
                        d
                    };
                    if decision == HotplugDecision::ReconfigureNow {
                        runtime.reconfigure_scanout(ReconfigureReason::ActiveHotplug);
                    }
                }
                UdevEventAction::PrimaryDeviceRemoved => {
                    tracing::warn!("active DRM device removed via udev; pausing scanout");
                    runtime.drm.pause();
                    runtime.drop_all_scanouts_and_drain_events();
                    runtime.bootstrap.state.apply_resolved_outputs(&[]);
                }
            }
        })
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    handle
        .insert_source(libinput_backend, |event, _, runtime| match event {
            InputEvent::DeviceAdded { mut device } => {
                apply_libinput_device_config(&mut device, runtime.bootstrap.state.input_config());
                if !runtime.libinput_devices.contains(&device) {
                    runtime.libinput_devices.push(device);
                }
            }
            InputEvent::DeviceRemoved { device } => {
                runtime
                    .libinput_devices
                    .retain(|tracked| tracked != &device);
            }
            InputEvent::Keyboard { event } => {
                let _ = runtime.bootstrap.state.process_seat_key_input(
                    event.key_code(),
                    event.state(),
                    event.time_msec(),
                );
            }
            InputEvent::PointerMotion { event } => {
                runtime.bootstrap.state.handle_pointer_motion_delta(
                    (event.delta_x(), event.delta_y()),
                    event.time_msec(),
                );
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let (ox, oy, bw, bh) = runtime.logical_output_bounds();
                let size = Size::<i32, Logical>::from((bw, bh));
                let pos = event.position_transformed(size);
                runtime.bootstrap.state.handle_pointer_motion_logical(
                    (f64::from(ox) + pos.x, f64::from(oy) + pos.y),
                    event.time_msec(),
                );
            }
            InputEvent::PointerButton { event } => {
                runtime.bootstrap.state.handle_pointer_button(
                    event.button_code(),
                    event.state(),
                    event.time_msec(),
                );
            }
            InputEvent::PointerAxis { event } => {
                runtime
                    .bootstrap
                    .state
                    .handle_pointer_axis::<LibinputInputBackend>(&event);
            }
            InputEvent::TouchDown { event } => {
                let (ox, oy, bw, bh) = runtime.logical_output_bounds();
                let size = Size::<i32, Logical>::from((bw, bh));
                let pos = event.position_transformed(size);
                runtime.bootstrap.state.handle_touch_down(
                    event.slot(),
                    (f64::from(ox) + pos.x, f64::from(oy) + pos.y),
                    event.time_msec(),
                );
            }
            InputEvent::TouchMotion { event } => {
                let (ox, oy, bw, bh) = runtime.logical_output_bounds();
                let size = Size::<i32, Logical>::from((bw, bh));
                let pos = event.position_transformed(size);
                runtime.bootstrap.state.handle_touch_motion(
                    event.slot(),
                    (f64::from(ox) + pos.x, f64::from(oy) + pos.y),
                    event.time_msec(),
                );
            }
            InputEvent::TouchUp { event } => {
                runtime
                    .bootstrap
                    .state
                    .handle_touch_up(event.slot(), event.time_msec());
            }
            InputEvent::TouchFrame { .. } => {
                runtime.bootstrap.state.handle_touch_frame();
            }
            InputEvent::TouchCancel { .. } => {
                runtime.bootstrap.state.handle_touch_cancel();
            }
            _ => {}
        })
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    tracing::info!(
        WAYLAND_DISPLAY = %bootstrap.wayland_socket_name,
        TYCHO_COMPOSITOR_SOCK = %bootstrap.ipc_socket_path.display(),
        outputs = initial_scanouts.len(),
        primary_width = primary_w,
        primary_height = primary_h,
        "tycho-compositor DRM/KMS backend started"
    );

    let mut runtime = DrmRuntime {
        scanouts: initial_scanouts,
        bootstrap,
        renderer,
        _egl_display: egl_display,
        gbm_device,
        drm: drm_device,
        libinput_devices: Vec::new(),
        libinput: libinput_context,
        output_profiles: config.output_profiles,
        output_transforms: HashMap::new(),
        disabled_connectors: HashSet::new(),
        session_active: true,
        pending_hotplug: false,
    };
    runtime.sync_output_power();
    runtime.sync_vrr_and_tearing();

    while runtime.bootstrap.state.running {
        let drm_timeout = runtime.next_dispatch_timeout(BACKOFF_POLL_INTERVAL);
        drm_loop
            .dispatch(drm_timeout, &mut runtime)
            .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;
        runtime
            .bootstrap
            .event_loop
            .dispatch(Some(Duration::ZERO), &mut runtime.bootstrap.state)
            .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;
        runtime.bootstrap.state.poll_ipc();
        if runtime.bootstrap.state.take_pending_libinput_reapply() {
            let input_cfg = runtime.bootstrap.state.input_config().clone();
            for device in &mut runtime.libinput_devices {
                apply_libinput_device_config(device, &input_cfg);
            }
        }
        if let Some(reconfig) = runtime
            .bootstrap
            .state
            .take_pending_wlr_output_reconfigure()
        {
            runtime.apply_wlr_output_reconfigure(reconfig);
        }
        runtime.bootstrap.state.cleanup_dead_lock_surfaces();
        runtime.sync_output_power();
        runtime.sync_vrr_and_tearing();

        let flip_damaged = runtime.render_and_queue_flips();

        let screencopy_action = if let Some(primary) = runtime.scanouts.first() {
            primary.tracker.screencopy_dispatch(
                flip_damaged,
                runtime.bootstrap.state.has_immediate_screencopy(),
            )
        } else if runtime.session_active && runtime.bootstrap.state.has_immediate_screencopy() {
            Some(false)
        } else {
            None
        };
        if let Some(sc_damaged) = screencopy_action {
            runtime
                .bootstrap
                .state
                .fulfill_pending_screencopies_glow(&mut runtime.renderer.borrow_mut(), sc_damaged);
        }

        runtime.bootstrap.state.space.refresh();
        for output in runtime.bootstrap.state.active_outputs() {
            layer_map_for_output(&output).cleanup();
        }
        runtime.bootstrap.state.popups.cleanup();
        let _ = runtime.bootstrap.state.display_handle.flush_clients();
    }

    Ok(())
}

/// Stub entry point when compiled without `--features drm-kms`.
#[cfg(not(feature = "drm-kms"))]
pub fn run_drm_compositor(_config: DrmBackendConfig) -> Result<(), DrmBackendError> {
    Err(DrmBackendError::FeatureDisabled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::time::Duration;

    use crate::output_config::{CommitDecision, FramePacer};

    #[test]
    fn drm_mode_selection_prefers_requested_5120x1440_120hz() {
        let modes = vec![
            DrmModeCandidate {
                size_px: (5120, 1440),
                refresh_mhz: 60_000,
                preferred: true,
            },
            DrmModeCandidate {
                size_px: (5120, 1440),
                refresh_mhz: 120_000,
                preferred: false,
            },
            DrmModeCandidate {
                size_px: (3840, 1080),
                refresh_mhz: 120_000,
                preferred: false,
            },
        ];

        // Exact 5120x1440@120000mHz beats the 60000mHz preferred fallback.
        let selected = select_best_drm_mode(&modes, Some((5120, 1440)), Some(120_000))
            .expect("mode must be selected");
        assert_eq!(selected.size_px, (5120, 1440));
        assert_eq!(selected.refresh_mhz, 120_000);

        // Without any target, falls back to `preferred = true`.
        let fallback = select_best_drm_mode(&modes, None, None).expect("fallback must exist");
        assert!(fallback.preferred);
        assert_eq!(fallback.size_px, (5120, 1440));
        assert_eq!(fallback.refresh_mhz, 60_000);

        assert_eq!(select_best_drm_mode(&[], None, None), None);
    }

    #[test]
    fn drm_frame_pacer_and_mode_index_contracts() {
        let modes = vec![
            DrmModeCandidate {
                size_px: (5120, 1440),
                refresh_mhz: 60_000,
                preferred: true,
            },
            DrmModeCandidate {
                size_px: (5120, 1440),
                refresh_mhz: 120_000,
                preferred: false,
            },
            DrmModeCandidate {
                size_px: (3840, 1080),
                refresh_mhz: 120_000,
                preferred: false,
            },
        ];

        // 1. Mode index resolution: targeted, untargeted preferred, fallbacks, and empty slice.
        assert_eq!(
            select_drm_mode_index(&modes, Some((5120, 1440)), Some(120_000)),
            Some(1)
        );
        assert_eq!(select_drm_mode_index(&modes, None, None), Some(0));
        assert_eq!(
            select_drm_mode_index(&modes, Some((3840, 1080)), None),
            Some(2)
        );
        assert_eq!(select_drm_mode_index(&modes, None, Some(120_000)), Some(1));
        assert_eq!(
            select_drm_mode_index(&modes, Some((1920, 1080)), Some(60_000)),
            Some(0)
        );
        assert_eq!(select_drm_mode_index(&[], None, None), None);

        assert_eq!(
            DrmBackendError::NoConnectedOutput.to_string(),
            "no connected DRM connector with a compatible CRTC and mode found"
        );

        // 2. IPC socket path resolution: explicit override, XDG_RUNTIME_DIR, and temp fallback.
        let custom = PathBuf::from("/tmp/custom-tycho-drm.sock");
        assert_eq!(resolve_drm_ipc_socket_path(Some(custom.clone())), custom);
        assert_eq!(
            resolve_drm_ipc_socket_path_with_env(None, Some(OsStr::new("/run/user/1000")), 4242),
            PathBuf::from("/run/user/1000/tycho-compositor.sock")
        );
        assert_eq!(
            resolve_drm_ipc_socket_path_with_env(None, Some(OsStr::new("")), 4242),
            std::env::temp_dir().join("tycho-compositor-4242.sock")
        );
        assert_eq!(
            resolve_drm_ipc_socket_path_with_env(None, None, 4242),
            std::env::temp_dir().join("tycho-compositor-4242.sock")
        );

        let fallback_sock =
            std::env::temp_dir().join(format!("tycho-compositor-{}.sock", std::process::id()));
        let mut verified_live_env = false;
        for _ in 0..16 {
            let before_xdg = std::env::var_os("XDG_RUNTIME_DIR");
            let resolved_none = resolve_drm_ipc_socket_path(None);
            let after_xdg = std::env::var_os("XDG_RUNTIME_DIR");
            if before_xdg == after_xdg {
                let expected = match before_xdg.filter(|v| !v.is_empty()) {
                    Some(dir) => PathBuf::from(dir).join("tycho-compositor.sock"),
                    None => fallback_sock.clone(),
                };
                assert_eq!(resolved_none, expected);
                verified_live_env = true;
                break;
            }
            let candidates = [before_xdg, after_xdg];
            assert!(
                candidates.into_iter().any(|cand| {
                    let expected = match cand.filter(|v| !v.is_empty()) {
                        Some(dir) => PathBuf::from(dir).join("tycho-compositor.sock"),
                        None => fallback_sock.clone(),
                    };
                    resolved_none == expected
                }),
                "resolved_drm_ipc_socket_path(None) returned unexpected path: {}",
                resolved_none.display()
            );
            verified_live_env = true;
        }
        assert!(verified_live_env);

        // 3. FramePacer demand-driven VBlank latching contract.
        let mut pacer = FramePacer::new(120_000);
        for _idle_tick in 0..5 {
            assert_eq!(pacer.decide_commit(), CommitDecision::CommitNow);
            assert!(!pacer.pending_vblank());
            assert_eq!(pacer.frame_count(), 0);
        }

        // Only a queued KMS page-flip latches the pacer to WaitForVBlank.
        assert_eq!(pacer.mark_commit_scheduled(), 1);
        assert!(pacer.pending_vblank());
        assert_eq!(pacer.decide_commit(), CommitDecision::WaitForVBlank);

        // VBlank completion unlatches back to CommitNow.
        pacer.on_vblank();
        assert!(!pacer.pending_vblank());
        assert_eq!(pacer.decide_commit(), CommitDecision::CommitNow);
    }

    #[test]
    fn drm_scanout_tracker_vt_switch_hotplug_and_crtc_selection_contracts() {
        let idle = Duration::from_millis(16);
        let mut tracker = DrmScanoutTracker::new(120_000, true);
        assert_eq!(tracker.vblank_period(), Duration::from_nanos(8_333_333));

        // Ready redraw drains immediately (0ms); idle sleeps for `idle`.
        assert!(tracker.can_commit(true));
        assert_eq!(tracker.next_dispatch_timeout(true, idle), Duration::ZERO);
        assert!(!tracker.can_commit(false));
        assert_eq!(tracker.next_dispatch_timeout(false, idle), idle);

        // Queued flip latches VBlank; waiting redraw sleeps until VBlank arrives.
        assert_eq!(tracker.on_flip_queued(), 1);
        assert!(!tracker.can_commit(true));
        assert_eq!(tracker.next_dispatch_timeout(true, idle), idle);
        tracker.on_vblank();
        assert!(tracker.can_commit(true));
        assert_eq!(tracker.next_dispatch_timeout(true, idle), Duration::ZERO);

        // Transient flip/render failure backs off dispatch timeout without latching VBlank.
        tracker.on_flip_failed();
        assert!(tracker.can_commit(true));
        assert_eq!(tracker.next_dispatch_timeout(true, idle), idle);
        assert_eq!(tracker.on_flip_queued(), 2);

        // VT switch pause suppresses scanout and defers udev hotplug until ActivateSession.
        tracker.on_pause_session();
        assert!(!tracker.can_commit(true));
        assert_eq!(tracker.next_dispatch_timeout(true, idle), idle);
        assert_eq!(
            tracker.on_udev_hotplug(),
            HotplugDecision::DeferUntilActivate
        );
        assert_eq!(
            tracker.on_activate_session(),
            ActivateDecision::ReconfigureScanout
        );

        // Normal VT switch without hotplug resets existing buffers and resumes scanout.
        tracker.on_scanout_reconfigured(Some(120_000));
        tracker.on_pause_session();
        assert_eq!(
            tracker.on_activate_session(),
            ActivateDecision::ResetExistingBuffers
        );
        assert!(tracker.can_commit(true));

        // Unplug clears `has_scanout`; VT switch while unplugged triggers ReconfigureScanout on resume.
        assert_eq!(tracker.on_udev_hotplug(), HotplugDecision::ReconfigureNow);
        tracker.on_scanout_reconfigured(None);
        assert!(!tracker.can_commit(true));
        assert_eq!(tracker.next_dispatch_timeout(true, idle), idle);
        tracker.on_pause_session();
        assert_eq!(
            tracker.on_activate_session(),
            ActivateDecision::ReconfigureScanout
        );

        // Multi-connector CRTC resolver avoids CRTCs bound to other connectors when a free CRTC exists.
        assert_eq!(
            choose_crtc_avoiding_busy(None, false, &[vec![10_u32, 20_u32]], &[10_u32]),
            Some(20_u32)
        );
        assert_eq!(
            choose_crtc_avoiding_busy(Some(10_u32), true, &[vec![10_u32, 20_u32]], &[]),
            Some(10_u32)
        );
        assert_eq!(
            choose_crtc_avoiding_busy(None, false, &[vec![10_u32]], &[10_u32]),
            Some(10_u32)
        );
        assert_eq!(
            choose_crtc_avoiding_busy::<u32>(None, false, &[], &[]),
            None
        );
    }

    #[test]
    fn drm_vt_resume_surface_reset_unchanged_hotplug_and_cached_buffer_contracts() {
        use std::cell::RefCell;

        struct MockVtScanout<'a> {
            ops: &'a RefCell<Vec<&'static str>>,
            cached_next_buffer: bool,
            fail_reset_state: bool,
            fail_clear_pending: bool,
        }

        impl VtSwitchSurfaceReset for MockVtScanout<'_> {
            type StateError = &'static str;
            type FrameError = &'static str;

            fn has_cached_next_buffer(&self) -> bool {
                self.cached_next_buffer
            }

            fn reset_drm_surface_state(&self) -> Result<(), Self::StateError> {
                self.ops.borrow_mut().push("reset_state");
                if self.fail_reset_state {
                    Err("mock CRTC state reset failure")
                } else {
                    Ok(())
                }
            }

            fn clear_pending_frame(&mut self) -> Result<(), Self::FrameError> {
                self.ops.borrow_mut().push("frame_submitted");
                if self.fail_clear_pending {
                    Err("mock frame_submitted failure")
                } else {
                    Ok(())
                }
            }

            fn reset_swapchain_buffers(&mut self) {
                self.ops.borrow_mut().push("reset_buffers");
            }
        }

        // 1. Active-session `unchanged` hotplug preserves in-flight VBlank (`pending_fb`).
        let idle = Duration::from_millis(16);
        let mut tracker = DrmScanoutTracker::new(120_000, true);
        assert_eq!(tracker.on_flip_queued(), 1);
        assert!(!tracker.can_commit(true));
        assert_eq!(tracker.on_udev_hotplug(), HotplugDecision::ReconfigureNow);
        assert_eq!(
            unchanged_scanout_action(ReconfigureReason::ActiveHotplug),
            UnchangedScanoutAction::PreserveInFlightFlip
        );
        tracker.on_active_scanout_unchanged();
        assert!(
            !tracker.can_commit(true),
            "active-session unchanged hotplug must not clear in-flight pending_vblank"
        );
        assert_eq!(tracker.next_dispatch_timeout(true, idle), idle);
        tracker.on_vblank();
        assert!(tracker.can_commit(true));
        assert_eq!(tracker.next_dispatch_timeout(true, idle), Duration::ZERO);

        // When no flip is in flight after a transient failure, unchanged hotplug clears backoff.
        tracker.on_flip_failed();
        assert_eq!(tracker.next_dispatch_timeout(true, idle), idle);
        tracker.on_active_scanout_unchanged();
        assert_eq!(tracker.next_dispatch_timeout(true, idle), Duration::ZERO);

        // 2. VT-resume & failed-commit unchanged actions, plus 3-step VT reset fallback.
        assert_eq!(
            unchanged_scanout_action(ReconfigureReason::FailedCommitRecovery),
            UnchangedScanoutAction::RefreshSurfaceState
        );
        assert_eq!(
            unchanged_scanout_action(ReconfigureReason::SessionActivate),
            UnchangedScanoutAction::ResetAfterVtSwitch
        );

        let ops = RefCell::new(Vec::new());
        let mut ok_scanout = Some(MockVtScanout {
            ops: &ops,
            cached_next_buffer: false,
            fail_reset_state: false,
            fail_clear_pending: false,
        });
        assert!(try_reset_scanout_after_vt_switch(&mut ok_scanout));
        assert!(ok_scanout.is_some());
        assert_eq!(
            *ops.borrow(),
            vec!["reset_state", "frame_submitted", "reset_buffers"]
        );

        ops.borrow_mut().clear();
        let mut err_state_scanout = Some(MockVtScanout {
            ops: &ops,
            cached_next_buffer: false,
            fail_reset_state: true,
            fail_clear_pending: false,
        });
        assert!(!try_reset_scanout_after_vt_switch(&mut err_state_scanout));
        assert!(err_state_scanout.is_none());
        assert_eq!(*ops.borrow(), vec!["reset_state"]);

        ops.borrow_mut().clear();
        let mut err_frame_scanout = Some(MockVtScanout {
            ops: &ops,
            cached_next_buffer: false,
            fail_reset_state: false,
            fail_clear_pending: true,
        });
        assert!(!try_reset_scanout_after_vt_switch(&mut err_frame_scanout));
        assert!(err_frame_scanout.is_none());
        assert_eq!(*ops.borrow(), vec!["reset_state", "frame_submitted"]);

        ops.borrow_mut().clear();
        let mut cached_buf_scanout = Some(MockVtScanout {
            ops: &ops,
            cached_next_buffer: true,
            fail_reset_state: false,
            fail_clear_pending: false,
        });
        assert!(!try_reset_scanout_after_vt_switch(&mut cached_buf_scanout));
        assert!(cached_buf_scanout.is_none());
        assert!(ops.borrow().is_empty());

        let mut none_scanout: Option<MockVtScanout<'_>> = None;
        assert!(!try_reset_scanout_after_vt_switch(&mut none_scanout));
        assert!(none_scanout.is_none());

        // 3. Cached `next_fb` mid-frame error recovery avoids swapchain reset, tracks
        //    `AsDmabufError` / `DeviceInactive` non-consuming paths, and forces age=0 retry.
        let mut buf_state = ScanoutBufferState::new();
        assert!(!buf_state.has_cached_next_buffer());

        buf_state.on_next_buffer_failed(NextBufferFailureKind::BeforeSlotCached);
        assert!(!buf_state.has_cached_next_buffer());

        // `slot.export()` (`AsDmabufError`) caches `self.next_fb` inside Smithay before failing.
        buf_state.on_next_buffer_failed(NextBufferFailureKind::AfterSlotCached);
        assert!(buf_state.has_cached_next_buffer());
        assert_eq!(buf_state.on_next_buffer_acquired(2), 0);

        // `queue_buffer()` returning `DeviceInactive` bails before `self.next_fb.take()`.
        buf_state.on_queue_buffer_result(QueueBufferOutcome::RejectedBeforeTake);
        assert!(buf_state.has_cached_next_buffer());
        buf_state.on_next_buffer_failed(NextBufferFailureKind::BeforeSlotCached);
        assert!(buf_state.has_cached_next_buffer());
        assert_eq!(buf_state.on_next_buffer_acquired(2), 0);

        // Consumed `queue_buffer()` (`Queued` or `SubmitFailedAfterTake`) clears cached `next_fb`.
        buf_state.on_queue_buffer_result(QueueBufferOutcome::Queued);
        assert!(!buf_state.has_cached_next_buffer());
        assert_eq!(buf_state.on_next_buffer_acquired(2), 2);
        assert!(buf_state.has_cached_next_buffer());

        buf_state.on_render_failed_before_queue();
        assert!(buf_state.has_cached_next_buffer());
        assert_eq!(
            buf_state.on_next_buffer_acquired(2),
            0,
            "retrying a cached next_fb after a mid-frame failure must force damage age = 0"
        );

        buf_state.on_queue_buffer_result(QueueBufferOutcome::SubmitFailedAfterTake);
        assert!(!buf_state.has_cached_next_buffer());
        assert_eq!(buf_state.on_next_buffer_acquired(3), 3);
        buf_state.reset();
        assert!(!buf_state.has_cached_next_buffer());

        // 4. KMS submit failure recovery escalates failed page-flip -> reset_state and failed modeset -> reconfigure.
        assert_eq!(
            flip_submit_failure_action(QueueBufferOutcome::Queued, false),
            FlipSubmitFailureAction::BackoffOnly
        );
        assert_eq!(
            flip_submit_failure_action(QueueBufferOutcome::RejectedBeforeTake, true),
            FlipSubmitFailureAction::BackoffOnly
        );
        assert_eq!(
            flip_submit_failure_action(QueueBufferOutcome::SubmitFailedAfterTake, false),
            FlipSubmitFailureAction::ResetSurfaceStateOrReconfigure
        );
        assert_eq!(
            flip_submit_failure_action(QueueBufferOutcome::SubmitFailedAfterTake, true),
            FlipSubmitFailureAction::ReconfigureScanout
        );

        // 5. Udev device_id filtering ignores secondary GPU noise while handling primary hotplug & removal.
        assert_eq!(
            classify_udev_device_event(UdevEventKind::Changed, 226_u64, 226_u64, true),
            UdevEventAction::Hotplug
        );
        assert_eq!(
            classify_udev_device_event(UdevEventKind::Changed, 227_u64, 226_u64, true),
            UdevEventAction::Ignore
        );
        assert_eq!(
            classify_udev_device_event(UdevEventKind::Added, 227_u64, 226_u64, true),
            UdevEventAction::Ignore
        );
        assert_eq!(
            classify_udev_device_event(UdevEventKind::Added, 227_u64, 226_u64, false),
            UdevEventAction::Hotplug
        );
        assert_eq!(
            classify_udev_device_event(UdevEventKind::Removed, 227_u64, 226_u64, true),
            UdevEventAction::Ignore
        );
        assert_eq!(
            classify_udev_device_event(UdevEventKind::Removed, 226_u64, 226_u64, true),
            UdevEventAction::PrimaryDeviceRemoved
        );
    }

    #[test]
    fn drm_scanout_tracker_gates_screencopy_on_vt_pause_and_vblank() {
        let mut tracker = DrmScanoutTracker::new(60_000, true);

        // Simulate an in-flight VBlank while session is active.
        let _ = tracker.on_flip_queued();
        assert_eq!(tracker.screencopy_dispatch(false, false), None);
        assert_eq!(tracker.screencopy_dispatch(false, true), Some(false));
        assert_eq!(tracker.screencopy_dispatch(true, false), Some(true));

        // Pause VT session: never dispatch GlowRenderer screencopy on inactive VT.
        tracker.on_pause_session();
        assert_eq!(tracker.screencopy_dispatch(true, true), None);
        assert_eq!(tracker.screencopy_dispatch(false, true), None);

        // Reactivate VT session: screencopy dispatch resumes according to flip_damaged / has_immediate.
        let _ = tracker.on_activate_session();
        assert_eq!(tracker.screencopy_dispatch(true, false), Some(true));
        assert_eq!(tracker.screencopy_dispatch(false, true), Some(false));
    }

    #[cfg(feature = "drm-kms")]
    #[test]
    fn drm_backend_rejects_invalid_output_profile_before_session_init() {
        let bad_config = DrmBackendConfig {
            output_profiles: vec![OutputProfileConfig {
                connector: "DP-1".to_string(),
                physical_px: (5120, 1440),
                refresh_mhz: 120_000,
                scale: 0.0,
                position: None,
                vrr: crate::output_config::VrrMode::Off,
                allow_tearing: false,
            }],
            ipc_socket_path: None,
            enable_xwayland: false,
        };
        let err = run_drm_compositor(bad_config)
            .expect_err("invalid output profile scale must fail before libseat session init");
        assert!(matches!(err, DrmBackendError::DrmDevice(_)));
    }

    #[cfg(not(feature = "drm-kms"))]
    #[test]
    fn drm_backend_returns_feature_disabled_without_feature_flag() {
        let err = run_drm_compositor(DrmBackendConfig::default())
            .expect_err("default build must return FeatureDisabled");
        assert!(matches!(err, DrmBackendError::FeatureDisabled));
        assert!(err.to_string().contains("--features drm-kms"));
    }

    #[test]
    fn resolve_target_vrr_enabled_respects_mode_support_fullscreen_and_lock() {
        let modes = [VrrMode::Off, VrrMode::On, VrrMode::FullscreenOnly];
        let supports = [
            VrrSupportState::NotSupported,
            VrrSupportState::RequiresModeset,
            VrrSupportState::Supported,
        ];

        for mode in modes {
            for support in supports {
                for session_locked in [false, true] {
                    for has_fullscreen_window in [false, true] {
                        let expected =
                            if session_locked || matches!(support, VrrSupportState::NotSupported) {
                                false
                            } else {
                                match mode {
                                    VrrMode::Off => false,
                                    VrrMode::On => true,
                                    VrrMode::FullscreenOnly => has_fullscreen_window,
                                }
                            };
                        assert_eq!(
                            resolve_target_vrr_enabled(
                                mode,
                                support,
                                session_locked,
                                has_fullscreen_window
                            ),
                            expected,
                            "mismatch for mode={mode:?}, support={support:?}, locked={session_locked}, fullscreen={has_fullscreen_window}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn should_attempt_vrr_update_latches_failed_attempts_and_resets() {
        assert!(should_attempt_vrr_update(true, false, None));
        assert!(should_attempt_vrr_update(false, true, Some(true)));
        assert!(!should_attempt_vrr_update(true, false, Some(true)));
        assert!(!should_attempt_vrr_update(false, true, Some(false)));
        assert!(!should_attempt_vrr_update(true, true, None));
        assert!(!should_attempt_vrr_update(false, false, Some(true)));
    }

    #[test]
    fn select_drm_flip_mode_requires_tearing_no_modeset_and_unlatched_driver() {
        for tearing_active in [false, true] {
            for commit_pending in [false, true] {
                for async_flip_rejected_for_config in [false, true] {
                    let expected =
                        if tearing_active && !commit_pending && !async_flip_rejected_for_config {
                            FlipMode::Async
                        } else {
                            FlipMode::Sync
                        };
                    assert_eq!(
                        select_drm_flip_mode(
                            tearing_active,
                            commit_pending,
                            async_flip_rejected_for_config
                        ),
                        expected,
                        "mismatch for tearing_active={tearing_active}, commit_pending={commit_pending}, rejected={async_flip_rejected_for_config}"
                    );
                }
            }
        }

        // Verify driver EINVAL latch reverts selection to Sync until scanout reconfigure resets it.
        struct EinvalSubmitter;
        impl FlipSubmitter<u32> for EinvalSubmitter {
            type Error = &'static str;

            fn on_submitted(&mut self, _buffer: &u32) {}
            fn submit_async(&mut self, _buffer: &u32) -> Result<(), Self::Error> {
                Err("EINVAL")
            }
            fn submit_sync(&mut self, _buffer: &u32) -> Result<(), Self::Error> {
                Ok(())
            }
            fn is_device_inactive(&self, _err: &Self::Error) -> bool {
                false
            }
            fn on_async_rejected(&mut self, _err: &Self::Error) {}
        }

        let mut lifecycle = AsyncFlipBufferLifecycle::new(0_u32, true);
        assert_eq!(
            select_drm_flip_mode(true, false, lifecycle.async_flip_rejected()),
            FlipMode::Async
        );
        let _ = lifecycle.ensure_next_buffer(|| Ok::<_, ()>(1_u32));
        let outcome = lifecycle
            .submit_next_buffer(true, false, &mut EinvalSubmitter)
            .expect("EINVAL async flip must fall back to sync");
        assert_eq!(outcome.mode_used, FlipMode::Sync);
        assert!(outcome.fell_back_to_sync);
        assert!(lifecycle.async_flip_rejected());
        assert_eq!(
            select_drm_flip_mode(true, false, lifecycle.async_flip_rejected()),
            FlipMode::Sync
        );

        // Scanout reconfigure / modeset resets the latch so Async can be selected again.
        lifecycle.reset_async_rejection();
        assert!(!lifecycle.async_flip_rejected());
        assert_eq!(
            select_drm_flip_mode(true, false, lifecycle.async_flip_rejected()),
            FlipMode::Async
        );

        // FramePacer / DrmScanoutTracker imposes zero VBlank timer delay when ready and hints
        // Duration::ZERO on async-flipped frames vs vblank_period() on sync frames.
        let tracker = DrmScanoutTracker::new(120_000, true);
        assert_eq!(tracker.frame_callback_interval(true), Duration::ZERO);
        assert_eq!(
            tracker.frame_callback_interval(false),
            tracker.vblank_period()
        );
        assert_eq!(
            tracker.next_dispatch_timeout(true, Duration::from_millis(16)),
            Duration::ZERO
        );
    }

    #[test]
    fn async_flip_buffer_lifecycle_retains_in_flight_fb_until_vblank_and_falls_back_on_einval() {
        use std::cell::{Cell, RefCell};
        use std::rc::Rc;

        #[derive(Debug)]
        struct TrackedFb {
            id: u32,
            live_count: Rc<Cell<usize>>,
            dropped_ids: Rc<RefCell<Vec<u32>>>,
        }

        impl TrackedFb {
            fn new(
                id: u32,
                live_count: &Rc<Cell<usize>>,
                dropped_ids: &Rc<RefCell<Vec<u32>>>,
            ) -> Self {
                live_count.set(live_count.get() + 1);
                Self {
                    id,
                    live_count: Rc::clone(live_count),
                    dropped_ids: Rc::clone(dropped_ids),
                }
            }
        }

        impl Drop for TrackedFb {
            fn drop(&mut self) {
                self.live_count.set(self.live_count.get() - 1);
                self.dropped_ids.borrow_mut().push(self.id);
            }
        }

        #[derive(Default)]
        struct MockFlipSubmitter {
            fail_async_with: Option<&'static str>,
            panic_on_async: bool,
            panic_on_submit: bool,
            async_seen: Vec<u32>,
            sync_seen: Vec<u32>,
            submitted_seen: Vec<u32>,
            rejected_warnings: usize,
        }

        impl FlipSubmitter<TrackedFb> for MockFlipSubmitter {
            type Error = &'static str;

            fn on_submitted(&mut self, fb: &TrackedFb) {
                assert!(
                    !self.panic_on_submit,
                    "must not submit while flip is pending"
                );
                self.submitted_seen.push(fb.id);
            }

            fn submit_async(&mut self, fb: &TrackedFb) -> Result<(), Self::Error> {
                assert!(
                    !self.panic_on_async,
                    "latched fallback must not retry async flip before reconfigure"
                );
                self.async_seen.push(fb.id);
                if let Some(err) = self.fail_async_with {
                    Err(err)
                } else {
                    Ok(())
                }
            }

            fn submit_sync(&mut self, fb: &TrackedFb) -> Result<(), Self::Error> {
                self.sync_seen.push(fb.id);
                Ok(())
            }

            fn is_device_inactive(&self, _err: &Self::Error) -> bool {
                false
            }

            fn on_async_rejected(&mut self, _err: &Self::Error) {
                self.rejected_warnings += 1;
            }
        }

        let live_count = Rc::new(Cell::new(0_usize));
        let dropped_ids = Rc::new(RefCell::new(Vec::<u32>::new()));

        let mut lifecycle =
            AsyncFlipBufferLifecycle::new(TrackedFb::new(0, &live_count, &dropped_ids), true);
        assert!(lifecycle.effective_tearing_supported());
        assert_eq!(live_count.get(), 1);

        // 1. Async -> VBlank -> Sync -> VBlank: retain both current_fb and pending_fb until VBlank.
        let mut submitter = MockFlipSubmitter::default();

        let _ = lifecycle
            .ensure_next_buffer(|| Ok::<_, ()>(TrackedFb::new(1, &live_count, &dropped_ids)));
        assert_eq!(live_count.get(), 2);

        let async_res = lifecycle
            .submit_next_buffer(true, false, &mut submitter)
            .expect("async flip must succeed");
        assert_eq!(async_res.mode_used, FlipMode::Async);
        assert!(!async_res.fell_back_to_sync);
        assert_eq!(submitter.async_seen, vec![1]);
        assert!(submitter.sync_seen.is_empty());
        assert_eq!(submitter.submitted_seen, vec![1]);
        // Both initial fb(0) and in-flight async fb(1) remain alive until VBlank retires fb(0).
        assert_eq!(live_count.get(), 2);
        assert!(dropped_ids.borrow().is_empty());

        // Attempting a second flip while fb(1) is still in flight must fail without taking next_fb.
        let _ = lifecycle
            .ensure_next_buffer(|| Ok::<_, ()>(TrackedFb::new(2, &live_count, &dropped_ids)));
        submitter.panic_on_submit = true;
        let busy_err = lifecycle.submit_next_buffer(true, false, &mut submitter);
        submitter.panic_on_submit = false;
        assert_eq!(busy_err, Err(FlipSubmitError::FlipAlreadyPending));
        assert_eq!(live_count.get(), 3);

        // VBlank retires fb(0) and promotes fb(1) to current_fb.
        assert!(lifecycle.on_vblank());
        assert_eq!(*dropped_ids.borrow(), vec![0]);
        assert_eq!(live_count.get(), 2);

        // Next frame switches cleanly back to Sync using the already-cached fb(2) (zero double-take).
        let sync_res = lifecycle
            .submit_next_buffer(false, false, &mut submitter)
            .expect("sync flip after async VBlank must succeed");
        assert_eq!(sync_res.mode_used, FlipMode::Sync);
        assert!(!sync_res.fell_back_to_sync);
        assert_eq!(submitter.sync_seen, vec![2]);
        assert_eq!(submitter.submitted_seen, vec![1, 2]);
        assert_eq!(live_count.get(), 2);

        assert!(lifecycle.on_vblank());
        assert_eq!(*dropped_ids.borrow(), vec![0, 1]);
        assert_eq!(live_count.get(), 1);

        // 2. Async (EINVAL) -> immediate Sync retry on the exact same buffer -> VBlank.
        let _ = lifecycle
            .ensure_next_buffer(|| Ok::<_, ()>(TrackedFb::new(3, &live_count, &dropped_ids)));
        submitter.fail_async_with = Some("EINVAL");
        let fallback_res = lifecycle
            .submit_next_buffer(true, false, &mut submitter)
            .expect("EINVAL async flip must retry the same buffer synchronously");
        submitter.fail_async_with = None;
        assert_eq!(fallback_res.mode_used, FlipMode::Sync);
        assert!(fallback_res.fell_back_to_sync);
        assert_eq!(submitter.rejected_warnings, 1);
        assert_eq!(submitter.async_seen, vec![1, 3]);
        assert_eq!(submitter.sync_seen, vec![2, 3]);
        assert_eq!(submitter.submitted_seen, vec![1, 2, 3]);
        assert!(lifecycle.async_flip_rejected());
        assert!(
            !lifecycle.effective_tearing_supported(),
            "tearing_supported must become false after EINVAL fallback latch"
        );
        // Both fb(2) and retrying fb(3) stay alive until VBlank.
        assert_eq!(live_count.get(), 2);
        assert_eq!(*dropped_ids.borrow(), vec![0, 1]);

        assert!(lifecycle.on_vblank());
        assert_eq!(*dropped_ids.borrow(), vec![0, 1, 2]);
        assert_eq!(live_count.get(), 1);

        // Subsequent tearing_active frame skips async ioctl completely while latched.
        let _ = lifecycle
            .ensure_next_buffer(|| Ok::<_, ()>(TrackedFb::new(4, &live_count, &dropped_ids)));
        submitter.panic_on_async = true;
        let latched_res = lifecycle
            .submit_next_buffer(true, false, &mut submitter)
            .expect("latched sync flip must succeed");
        submitter.panic_on_async = false;
        assert_eq!(latched_res.mode_used, FlipMode::Sync);
        assert!(!latched_res.fell_back_to_sync);
        assert_eq!(submitter.sync_seen, vec![2, 3, 4]);
        assert_eq!(submitter.submitted_seen, vec![1, 2, 3, 4]);
        assert!(lifecycle.on_vblank());
        assert_eq!(*dropped_ids.borrow(), vec![0, 1, 2, 3]);

        // Dropping the lifecycle releases the final current_fb with zero buffer leaks.
        drop(lifecycle);
        assert_eq!(live_count.get(), 0);
        assert_eq!(*dropped_ids.borrow(), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn drm_scanout_tracker_sleeps_indefinitely_when_idle() {
        let mut tracker = DrmScanoutTracker::new(120_000, true);
        let backoff = Duration::from_millis(16);

        assert_eq!(
            tracker.next_dispatch_timeout_opt(false, false, backoff),
            None
        );
        assert_eq!(
            tracker.next_dispatch_timeout_opt(false, true, backoff),
            Some(backoff)
        );
        assert_eq!(
            tracker.next_dispatch_timeout_opt(true, false, backoff),
            Some(Duration::ZERO)
        );

        let _ = tracker.on_flip_queued();
        assert_eq!(
            tracker.next_dispatch_timeout_opt(true, false, backoff),
            None
        );

        tracker.on_vblank();
        tracker.on_flip_failed();
        assert_eq!(
            tracker.next_dispatch_timeout_opt(true, false, backoff),
            Some(backoff)
        );
    }

    #[test]
    fn async_flip_transient_ebusy_and_eacces_do_not_latch_tearing_off() {
        struct IoSubmitter {
            next_async_os_err: Option<i32>,
            rejected_count: usize,
            async_attempts: Vec<u32>,
            sync_attempts: Vec<u32>,
        }

        impl FlipSubmitter<u32> for IoSubmitter {
            type Error = std::io::Error;

            fn on_submitted(&mut self, _buffer: &u32) {}

            fn submit_async(&mut self, buffer: &u32) -> Result<(), Self::Error> {
                self.async_attempts.push(*buffer);
                if let Some(code) = self.next_async_os_err.take() {
                    Err(std::io::Error::from_raw_os_error(code))
                } else {
                    Ok(())
                }
            }

            fn submit_sync(&mut self, buffer: &u32) -> Result<(), Self::Error> {
                self.sync_attempts.push(*buffer);
                Ok(())
            }

            fn is_device_inactive(&self, err: &Self::Error) -> bool {
                io_error_is_device_inactive(err)
            }

            fn is_async_transient_busy(&self, err: &Self::Error) -> bool {
                io_error_is_async_transient_busy(err)
            }

            fn on_async_rejected(&mut self, _err: &Self::Error) {
                self.rejected_count += 1;
            }
        }

        let mut lifecycle = AsyncFlipBufferLifecycle::new(0_u32, true);
        let mut submitter = IoSubmitter {
            next_async_os_err: Some(16), // EBUSY
            rejected_count: 0,
            async_attempts: Vec::new(),
            sync_attempts: Vec::new(),
        };

        // 1. Transient EBUSY retries sync for that frame without latching async rejection.
        let _ = lifecycle.ensure_next_buffer(|| Ok::<_, ()>(1_u32));
        let ebusy_outcome = lifecycle
            .submit_next_buffer(true, false, &mut submitter)
            .expect("EBUSY async flip must fall back to sync for this frame");
        assert_eq!(ebusy_outcome.mode_used, FlipMode::Sync);
        assert!(!ebusy_outcome.fell_back_to_sync);
        assert_eq!(submitter.rejected_count, 0);
        assert!(!lifecycle.async_flip_rejected());
        assert!(lifecycle.effective_tearing_supported());
        assert!(lifecycle.on_vblank());

        // Next frame still succeeds with FlipMode::Async.
        let _ = lifecycle.ensure_next_buffer(|| Ok::<_, ()>(2_u32));
        let async_outcome = lifecycle
            .submit_next_buffer(true, false, &mut submitter)
            .expect("subsequent frame after EBUSY must use Async");
        assert_eq!(async_outcome.mode_used, FlipMode::Async);
        assert!(!async_outcome.fell_back_to_sync);
        assert!(lifecycle.on_vblank());

        // 2. EACCES (13) returns DeviceInactive, preserves next_fb, and leaves tearing enabled.
        let _ = lifecycle.ensure_next_buffer(|| Ok::<_, ()>(3_u32));
        submitter.next_async_os_err = Some(13); // EACCES
        let eacces_res = lifecycle.submit_next_buffer(true, false, &mut submitter);
        assert!(matches!(eacces_res, Err(FlipSubmitError::DeviceInactive)));
        assert_eq!(submitter.rejected_count, 0);
        assert!(!lifecycle.async_flip_rejected());
        assert!(lifecycle.effective_tearing_supported());

        // Preserved next_fb (3) is reused without acquiring a new slot.
        let cached = lifecycle
            .ensure_next_buffer(|| Ok::<_, ()>(99_u32))
            .expect("cached next_fb must be preserved");
        assert_eq!(*cached, 3_u32);

        // 3. EINVAL (22) latches async_flip_rejected_for_config == true and fell_back_to_sync == true.
        submitter.next_async_os_err = Some(22); // EINVAL
        let einval_outcome = lifecycle
            .submit_next_buffer(true, false, &mut submitter)
            .expect("EINVAL async flip must fall back to sync and latch");
        assert_eq!(einval_outcome.mode_used, FlipMode::Sync);
        assert!(einval_outcome.fell_back_to_sync);
        assert_eq!(submitter.rejected_count, 1);
        assert!(lifecycle.async_flip_rejected());
        assert!(!lifecycle.effective_tearing_supported());
    }

    #[test]
    fn plan_drm_outputs_matches_strictly_by_connector_and_defaults_unlisted_to_off() {
        let profiles = vec![OutputProfileConfig {
            connector: "DP-1".to_string(),
            physical_px: (5120, 1440),
            refresh_mhz: 120_000,
            scale: 1.0,
            position: Some((0, 0)),
            vrr: VrrMode::FullscreenOnly,
            allow_tearing: true,
        }];

        let dp1_modes = vec![
            DrmModeCandidate {
                size_px: (5120, 1440),
                refresh_mhz: 60_000,
                preferred: true,
            },
            DrmModeCandidate {
                size_px: (5120, 1440),
                refresh_mhz: 120_000,
                preferred: false,
            },
        ];
        let hdmi_modes = vec![DrmModeCandidate {
            size_px: (1920, 1080),
            refresh_mhz: 60_000,
            preferred: true,
        }];

        // 1. Unlisted connector HDMI-A-1 must never inherit DP-1's VRR/tearing profile.
        let unlisted_only = plan_drm_outputs_for_connectors(
            &[("HDMI-A-1".to_string(), hdmi_modes.clone())],
            &profiles,
        )
        .expect("unlisted connector must plan cleanly");
        assert_eq!(unlisted_only.len(), 1);
        let (hdmi_resolved, hdmi_mode) = &unlisted_only[0];
        assert_eq!(hdmi_resolved.connector, "HDMI-A-1");
        assert_eq!(hdmi_resolved.vrr, VrrMode::Off);
        assert!(!hdmi_resolved.allow_tearing);
        assert_eq!(hdmi_resolved.physical_px, (1920, 1080));
        assert_eq!(hdmi_resolved.refresh_mhz, 60_000);
        assert_eq!(hdmi_mode.size_px, (1920, 1080));

        // 2. Listed DP-1 + unlisted HDMI-A-1: DP-1 at (0, 0) gets FullscreenOnly/true;
        //    HDMI-A-1 auto-places non-overlapping at (5120, 0) with Off/false.
        let dual = plan_drm_outputs_for_connectors(
            &[
                ("DP-1".to_string(), dp1_modes),
                ("HDMI-A-1".to_string(), hdmi_modes),
            ],
            &profiles,
        )
        .expect("dual connected outputs must plan cleanly");
        assert_eq!(dual.len(), 2);

        let (dp1_res, dp1_chosen) = &dual[0];
        assert_eq!(dp1_res.connector, "DP-1");
        assert_eq!(dp1_res.logical_rect.x, 0);
        assert_eq!(dp1_res.logical_rect.y, 0);
        assert_eq!(dp1_res.logical_rect.width, 5120);
        assert_eq!(dp1_res.logical_rect.height, 1440);
        assert_eq!(dp1_res.vrr, VrrMode::FullscreenOnly);
        assert!(dp1_res.allow_tearing);
        assert_eq!(dp1_chosen.refresh_mhz, 120_000);

        let (hdmi_res, _) = &dual[1];
        assert_eq!(hdmi_res.connector, "HDMI-A-1");
        assert_eq!(hdmi_res.logical_rect.x, 5120);
        assert_eq!(hdmi_res.logical_rect.y, 0);
        assert_eq!(hdmi_res.logical_rect.width, 1920);
        assert_eq!(hdmi_res.logical_rect.height, 1080);
        assert_eq!(hdmi_res.vrr, VrrMode::Off);
        assert!(!hdmi_res.allow_tearing);

        // 3. Zero connected connectors -> empty resolved slice.
        let empty = plan_drm_outputs_for_connectors(&[], &profiles)
            .expect("empty connected list must return empty Vec");
        assert!(empty.is_empty());
    }

    #[test]
    fn drm_planning_preserves_rotated_logical_dimensions_and_flush_neighbor_position() {
        use smithay::utils::Transform;
        use tycho_tiler::{AspectProfile, PixelRect};

        let profiles = vec![
            OutputProfileConfig {
                connector: "DP-1".to_string(),
                physical_px: (1920, 1080),
                refresh_mhz: 60_000,
                scale: 1.0,
                position: Some((0, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
            OutputProfileConfig {
                connector: "HDMI-A-1".to_string(),
                physical_px: (1920, 1080),
                refresh_mhz: 60_000,
                scale: 1.0,
                position: Some((1080, 0)),
                vrr: VrrMode::Off,
                allow_tearing: false,
            },
        ];
        let mode_1080p = vec![DrmModeCandidate {
            size_px: (1920, 1080),
            refresh_mhz: 60_000,
            preferred: true,
        }];
        let mut transforms = HashMap::new();
        transforms.insert("DP-1".to_string(), Transform::_90);
        transforms.insert("HDMI-A-1".to_string(), Transform::Normal);

        let planned = plan_drm_outputs_for_connectors_with_transforms(
            &[
                ("DP-1".to_string(), mode_1080p.clone()),
                ("HDMI-A-1".to_string(), mode_1080p),
            ],
            &profiles,
            &transforms,
        )
        .expect("rotated DP-1 with flush neighbor HDMI-A-1 at (1080, 0) must plan cleanly");

        assert_eq!(planned.len(), 2);
        let (dp1, dp1_mode, dp1_transform) = &planned[0];
        assert_eq!(dp1.connector, "DP-1");
        assert_eq!(dp1.physical_px, (1920, 1080));
        assert_eq!(dp1_mode.size_px, (1920, 1080));
        assert_eq!(*dp1_transform, Transform::_90);
        assert_eq!(
            dp1.logical_rect,
            PixelRect {
                x: 0,
                y: 0,
                width: 1080,
                height: 1920,
            }
        );
        assert_eq!(
            dp1.aspect_profile,
            AspectProfile::from_dimensions(1080, 1920)
        );

        let (hdmi, hdmi_mode, hdmi_transform) = &planned[1];
        assert_eq!(hdmi.connector, "HDMI-A-1");
        assert_eq!(hdmi.physical_px, (1920, 1080));
        assert_eq!(hdmi_mode.size_px, (1920, 1080));
        assert_eq!(*hdmi_transform, Transform::Normal);
        assert_eq!(
            hdmi.logical_rect,
            PixelRect {
                x: 1080,
                y: 0,
                width: 1920,
                height: 1080,
            }
        );
    }

    #[test]
    fn drm_dpms_off_defers_while_flip_pending_retries_after_clear_error_and_reapplies_on_vt_reset()
    {
        let backoff = Duration::from_millis(16);
        let mut tracker = DrmScanoutTracker::new(120_000, true);
        let mut applied_power_mode = OutputPowerMode::On;
        let mut needs_dpms_restore_commit = false;
        let mut dirty = true;
        let mut locked_frame_queued = true;
        let mut dpms_off_retry_pending = false;

        // (a) In-flight page-flip (`pending_vblank == true`): defer `clear()` without calling it
        // and retain `OutputPowerMode::On` while waiting on kernel VBlank (no busy-spin).
        let _ = tracker.on_flip_queued();
        assert!(tracker.has_pending_vblank());
        let mut clear_calls = 0usize;
        let deferred = try_apply_dpms_off_clear(
            DpmsOffState {
                applied_power_mode: &mut applied_power_mode,
                needs_dpms_restore_commit: &mut needs_dpms_restore_commit,
                dirty: &mut dirty,
                locked_frame_queued: &mut locked_frame_queued,
                dpms_off_retry_pending: &mut dpms_off_retry_pending,
            },
            &mut tracker,
            || -> Result<(), &'static str> {
                clear_calls += 1;
                Ok(())
            },
        );
        assert_eq!(deferred, DpmsOffOutcome::DeferredPendingVBlank);
        assert_eq!(clear_calls, 0);
        assert_eq!(applied_power_mode, OutputPowerMode::On);
        assert!(!needs_dpms_restore_commit);
        assert!(!dpms_off_retry_pending);
        assert!(tracker.has_pending_vblank());
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                applied_power_mode,
                OutputPowerMode::Off,
                dirty,
                dpms_off_retry_pending,
                false,
                backoff,
            ),
            None
        );

        // (b) VBlank settles (`pending_vblank == false`), `clear()` returns `Err`:
        // retain `OutputPowerMode::On`, request `Some(backoff)` retry wakeup (not `None` or
        // `Duration::ZERO`), and do not fabricate VBlank completion.
        tracker.on_vblank();
        assert!(!tracker.has_pending_vblank());
        let err_outcome = try_apply_dpms_off_clear(
            DpmsOffState {
                applied_power_mode: &mut applied_power_mode,
                needs_dpms_restore_commit: &mut needs_dpms_restore_commit,
                dirty: &mut dirty,
                locked_frame_queued: &mut locked_frame_queued,
                dpms_off_retry_pending: &mut dpms_off_retry_pending,
            },
            &mut tracker,
            || -> Result<(), &'static str> {
                clear_calls += 1;
                Err("DeviceInactive")
            },
        );
        assert_eq!(err_outcome, DpmsOffOutcome::RetryPending("DeviceInactive"));
        assert_eq!(clear_calls, 1);
        assert_eq!(applied_power_mode, OutputPowerMode::On);
        assert!(!needs_dpms_restore_commit);
        assert!(dpms_off_retry_pending);
        assert!(!tracker.has_pending_vblank());
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                applied_power_mode,
                OutputPowerMode::Off,
                dirty,
                dpms_off_retry_pending,
                false,
                backoff,
            ),
            Some(backoff)
        );

        // (c) Subsequent retry with `clear()` returning `Ok(())`: transitions to
        // `OutputPowerMode::Off`, sets `needs_dpms_restore_commit = true`, clears `dirty`,
        // `locked_frame_queued`, and retry flag, and returns to idle `None` timeout.
        let ok_outcome = try_apply_dpms_off_clear(
            DpmsOffState {
                applied_power_mode: &mut applied_power_mode,
                needs_dpms_restore_commit: &mut needs_dpms_restore_commit,
                dirty: &mut dirty,
                locked_frame_queued: &mut locked_frame_queued,
                dpms_off_retry_pending: &mut dpms_off_retry_pending,
            },
            &mut tracker,
            || -> Result<(), &'static str> {
                clear_calls += 1;
                Ok(())
            },
        );
        assert_eq!(ok_outcome, DpmsOffOutcome::Applied);
        assert_eq!(clear_calls, 2);
        assert_eq!(applied_power_mode, OutputPowerMode::Off);
        assert!(needs_dpms_restore_commit);
        assert!(!dirty);
        assert!(!locked_frame_queued);
        assert!(!dpms_off_retry_pending);
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                applied_power_mode,
                OutputPowerMode::Off,
                dirty,
                dpms_off_retry_pending,
                false,
                backoff,
            ),
            None
        );

        // (d) VT-switch reset restores `applied_power_mode = OutputPowerMode::On` so a panel
        // whose target power mode remains `OutputPowerMode::Off` triggers a fresh `clear()`.
        reset_dpms_state_after_vt_switch(DpmsOffState {
            applied_power_mode: &mut applied_power_mode,
            needs_dpms_restore_commit: &mut needs_dpms_restore_commit,
            dirty: &mut dirty,
            locked_frame_queued: &mut locked_frame_queued,
            dpms_off_retry_pending: &mut dpms_off_retry_pending,
        });
        assert_eq!(applied_power_mode, OutputPowerMode::On);
        assert!(needs_dpms_restore_commit);
        assert!(dirty);
        assert!(!locked_frame_queued);
        assert!(!dpms_off_retry_pending);

        let reapply_outcome = try_apply_dpms_off_clear(
            DpmsOffState {
                applied_power_mode: &mut applied_power_mode,
                needs_dpms_restore_commit: &mut needs_dpms_restore_commit,
                dirty: &mut dirty,
                locked_frame_queued: &mut locked_frame_queued,
                dpms_off_retry_pending: &mut dpms_off_retry_pending,
            },
            &mut tracker,
            || -> Result<(), &'static str> {
                clear_calls += 1;
                Ok(())
            },
        );
        assert_eq!(reapply_outcome, DpmsOffOutcome::Applied);
        assert_eq!(clear_calls, 3);
        assert_eq!(applied_power_mode, OutputPowerMode::Off);
        assert!(needs_dpms_restore_commit);
        assert!(!dirty);
    }

    #[test]
    fn drm_session_lock_confirmation_handles_zero_outputs_all_dpms_off_and_multi_output() {
        // 0 connected outputs: active session confirms immediately; inactive session waits.
        assert!(drm_can_confirm_session_lock(true, &[]));
        assert!(!drm_can_confirm_session_lock(false, &[]));

        // All outputs DPMS-Off: active session confirms without waiting for a scanout flip.
        assert!(drm_can_confirm_session_lock(
            true,
            &[(OutputPowerMode::Off, false), (OutputPowerMode::Off, false)],
        ));
        assert!(!drm_can_confirm_session_lock(
            false,
            &[(OutputPowerMode::Off, false)],
        ));

        // Mixed DPMS-On + DPMS-Off: must wait until the DPMS-On output queues a locked frame.
        assert!(!drm_can_confirm_session_lock(
            true,
            &[(OutputPowerMode::On, false), (OutputPowerMode::Off, false)],
        ));
        assert!(drm_can_confirm_session_lock(
            true,
            &[(OutputPowerMode::On, true), (OutputPowerMode::Off, false)],
        ));

        // Multi-output all DPMS-On: must wait until every DPMS-On output queues a locked frame.
        assert!(!drm_can_confirm_session_lock(
            true,
            &[(OutputPowerMode::On, true), (OutputPowerMode::On, false)],
        ));
        assert!(drm_can_confirm_session_lock(
            true,
            &[(OutputPowerMode::On, true), (OutputPowerMode::On, true)],
        ));
        assert!(!drm_can_confirm_session_lock(
            false,
            &[(OutputPowerMode::On, true), (OutputPowerMode::On, true)],
        ));
    }

    #[test]
    fn drm_dpms_off_clears_stale_render_failure_and_sleeps_idle() {
        let backoff = Duration::from_millis(16);
        let mut tracker = DrmScanoutTracker::new(120_000, true);
        let mut applied_power_mode = OutputPowerMode::On;
        let mut needs_dpms_restore_commit = false;
        let mut dirty = true;
        let mut locked_frame_queued = false;
        let mut dpms_off_retry_pending = false;

        tracker.on_flip_failed();
        let outcome = try_apply_dpms_off_clear(
            DpmsOffState {
                applied_power_mode: &mut applied_power_mode,
                needs_dpms_restore_commit: &mut needs_dpms_restore_commit,
                dirty: &mut dirty,
                locked_frame_queued: &mut locked_frame_queued,
                dpms_off_retry_pending: &mut dpms_off_retry_pending,
            },
            &mut tracker,
            || Ok::<(), ()>(()),
        );
        assert_eq!(outcome, DpmsOffOutcome::Applied);
        assert!(!tracker.has_pending_vblank());
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                OutputPowerMode::Off,
                OutputPowerMode::Off,
                false,
                false,
                false,
                backoff,
            ),
            None
        );

        // Even if `last_render_failed` is set again while DPMS-Off, idle panels still sleep
        // indefinitely unless IPC clients (or DPMS retry) need polling.
        tracker.on_flip_failed();
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                OutputPowerMode::Off,
                OutputPowerMode::Off,
                false,
                false,
                false,
                backoff,
            ),
            None
        );
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                OutputPowerMode::Off,
                OutputPowerMode::Off,
                false,
                false,
                true,
                backoff,
            ),
            Some(backoff)
        );
        // Active DPMS-On still backs off while `last_render_failed` is set.
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                OutputPowerMode::On,
                OutputPowerMode::On,
                true,
                false,
                false,
                backoff,
            ),
            Some(backoff)
        );

        // `Off -> On` restore clears `last_render_failure` so the first wake frame commits immediately.
        tracker.clear_render_failure();
        assert_eq!(
            tracker.next_dispatch_timeout_for_power(
                OutputPowerMode::On,
                OutputPowerMode::On,
                true,
                false,
                false,
                backoff,
            ),
            Some(Duration::ZERO)
        );
    }
}
