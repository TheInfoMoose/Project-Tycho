use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::output_config::OutputProfileConfig;
use crate::state::CompositorInitError;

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

fn fallback_preferred_mode(modes: &[DrmModeCandidate]) -> Option<DrmModeCandidate> {
    modes
        .iter()
        .copied()
        .max_by_key(|m| (m.preferred, pixel_area(m.size_px), m.refresh_mhz))
}

const fn pixel_area(size_px: (u32, u32)) -> u64 {
    (size_px.0 as u64) * (size_px.1 as u64)
}

/// Runs the native TTY `DRM/KMS + GBM/EGL + libseat + libinput + udev` compositor backend.
#[cfg(feature = "drm-kms")]
pub fn run_drm_compositor(config: DrmBackendConfig) -> Result<(), DrmBackendError> {
    use std::time::Duration;

    use calloop::EventLoop;
    use smithay::backend::allocator::gbm::GbmDevice;
    use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEvent};
    use smithay::backend::egl::{EGLContext, EGLDisplay};
    use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
    use smithay::backend::renderer::glow::GlowRenderer;
    use smithay::backend::session::libseat::LibSeatSession;
    use smithay::backend::session::{Event as SessionEvent, Session};
    use smithay::backend::udev::{primary_gpu, UdevBackend};
    use smithay::reexports::input::Libinput;
    use smithay::reexports::rustix::fs::OFlags;
    use smithay::utils::DeviceFd;

    use crate::layout_bridge::{DEFAULT_OUTPUT_HEIGHT, DEFAULT_OUTPUT_WIDTH};
    use crate::output_config::{arrange_outputs, CommitDecision, FramePacer};
    use crate::state::{init_headless_compositor, DEFAULT_REFRESH_MHZ};

    let arranged = arrange_outputs(&config.output_profiles)
        .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;
    let (width, height, refresh_mhz) = arranged
        .first()
        .map(|o| (o.logical_rect.width, o.logical_rect.height, o.refresh_mhz))
        .unwrap_or((
            DEFAULT_OUTPUT_WIDTH,
            DEFAULT_OUTPUT_HEIGHT,
            DEFAULT_REFRESH_MHZ as u32,
        ));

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

    let (drm_device, drm_notifier) = DrmDevice::new(drm_fd.clone(), true)
        .map_err(|err| DrmBackendError::DrmDevice(err.to_string()))?;
    let gbm_device =
        GbmDevice::new(drm_fd).map_err(|err| DrmBackendError::GbmInit(err.to_string()))?;

    // SAFETY: `gbm_device` is a valid, live GBM device opened through `libseat` and kept alive
    // for the lifetime of the EGL display and Glow renderer.
    let egl_display = unsafe { EGLDisplay::new(gbm_device) }
        .map_err(|err| DrmBackendError::EglInit(err.to_string()))?;
    let egl_context =
        EGLContext::new(&egl_display).map_err(|err| DrmBackendError::EglInit(err.to_string()))?;
    // SAFETY: `egl_context` is freshly created from `egl_display` and exclusively owned here.
    let _renderer = unsafe { GlowRenderer::new(egl_context) }
        .map_err(|err| DrmBackendError::RendererInit(err.to_string()))?;

    let mut libinput_context =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.into());
    libinput_context
        .udev_assign_seat(&seat_name)
        .map_err(|()| DrmBackendError::InputInit(format!("failed to assign seat `{seat_name}`")))?;
    let libinput_backend = LibinputInputBackend::new(libinput_context.clone());

    let mut bootstrap = init_headless_compositor(width, height, config.ipc_socket_path)?;
    let mut drm_loop: EventLoop<DrmRuntime> =
        EventLoop::try_new().map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    let handle = drm_loop.handle();
    handle
        .insert_source(session_notifier, |event, _, runtime| match event {
            SessionEvent::PauseSession => {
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
            }
        })
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    handle
        .insert_source(udev_backend, |_event, _, _runtime| {})
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    handle
        .insert_source(libinput_backend, |_event, _, _runtime| {})
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    handle
        .insert_source(drm_notifier, |event, _meta, runtime| match event {
            DrmEvent::VBlank(_crtc) => {
                runtime.pacer.on_vblank();
            }
            DrmEvent::Error(err) => {
                tracing::error!(error = %err, "DRM device event error");
            }
        })
        .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;

    struct DrmRuntime {
        drm: DrmDevice,
        libinput: Libinput,
        pacer: FramePacer,
    }

    let mut runtime = DrmRuntime {
        drm: drm_device,
        libinput: libinput_context,
        pacer: FramePacer::new(refresh_mhz),
    };

    while bootstrap.state.running {
        drm_loop
            .dispatch(Some(Duration::from_millis(4)), &mut runtime)
            .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;
        bootstrap
            .event_loop
            .dispatch(Some(Duration::from_millis(4)), &mut bootstrap.state)
            .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;
        bootstrap
            .display
            .dispatch_clients(&mut bootstrap.state)
            .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;
        bootstrap
            .display
            .flush_clients()
            .map_err(|err| DrmBackendError::EventLoop(err.to_string()))?;
        if runtime.pacer.decide_commit() == CommitDecision::CommitNow {
            runtime.pacer.mark_commit_scheduled();
        }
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

    #[cfg(not(feature = "drm-kms"))]
    #[test]
    fn drm_backend_returns_feature_disabled_without_feature_flag() {
        let err = run_drm_compositor(DrmBackendConfig::default())
            .expect_err("default build must return FeatureDisabled");
        assert!(matches!(err, DrmBackendError::FeatureDisabled));
        assert!(err.to_string().contains("--features drm-kms"));
    }
}
