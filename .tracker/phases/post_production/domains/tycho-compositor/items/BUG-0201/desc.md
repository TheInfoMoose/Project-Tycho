## Problem Description
DrmFlipSubmitter::is_device_inactive (components/tycho-compositor/src/drm_backend.rs:1273-1275) only matches SubmitIoOrDrmError::SyncDrm(DrmError::DeviceInactive), returning false for all AsyncIo errors. AsyncFlipBufferLifecycle::submit_next_buffer (components/tycho-compositor/src/drm_backend.rs:621-646) therefore permanently latches async_flip_rejected_for_config = true (tearing_supported = false) even on transient EBUSY or VT-pause race EACCES/EPERM. Fix: treat AsyncIo EACCES/EPERM as device-inactive and retry EBUSY synchronously for that frame without latching capability rejection; latch only on capability errors (EINVAL/EOPNOTSUPP/ENOSYS).

## Reproduction Steps
1. Inspect `components/tycho-compositor`.
2. Run tests to verify behavior.

## Fix Log & Agent Notes
- Target scope path: `components/tycho-compositor`
