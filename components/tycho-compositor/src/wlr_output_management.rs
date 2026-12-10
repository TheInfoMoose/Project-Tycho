//! `wlr-output-management-unstable-v1` (`zwlr_output_manager_v1` v4) protocol support
//! for inspecting connected output heads/modes (including client-disabled heads and
//! VRR state) and atomically testing or applying output configurations live.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use smithay::reexports::wayland_server::backend::{ClientId, GlobalId, ObjectId};
use smithay::reexports::wayland_server::protocol::wl_output;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};
use smithay::utils::Transform;
use tycho_tiler::{AspectProfile, PixelRect};
use wayland_protocols_wlr::output_management::v1::server::zwlr_output_configuration_head_v1::{
    self, ZwlrOutputConfigurationHeadV1,
};
use wayland_protocols_wlr::output_management::v1::server::zwlr_output_configuration_v1::{
    self, ZwlrOutputConfigurationV1,
};
use wayland_protocols_wlr::output_management::v1::server::zwlr_output_head_v1::{
    self, AdaptiveSyncState, ZwlrOutputHeadV1,
};
use wayland_protocols_wlr::output_management::v1::server::zwlr_output_manager_v1::{
    self, ZwlrOutputManagerV1,
};
use wayland_protocols_wlr::output_management::v1::server::zwlr_output_mode_v1::{
    self, ZwlrOutputModeV1,
};

use crate::output_config::{OutputProfileConfig, ResolvedOutput, VrrMode};
use crate::state::{TychoCompositorState, DEFAULT_REFRESH_MHZ};

const WLR_OUTPUT_MANAGER_VERSION: u32 = 4;
const WLR_OUTPUT_MODE_MAX_VERSION: u32 = 3;

/// Descriptor of a connected output head advertised via `zwlr_output_manager_v1`.
#[derive(Debug, Clone, PartialEq)]
pub struct WlrOutputHeadDescriptor {
    pub name: String,
    pub description: String,
    pub make: String,
    pub model: String,
    pub serial_number: String,
    pub physical_size_mm: (i32, i32),
    /// Available hardware/custom modes as `((width_px, height_px), refresh_mhz, preferred)`.
    pub modes: Vec<((u32, u32), u32, bool)>,
    pub enabled: bool,
    /// Active mode as `((width_px, height_px), refresh_mhz)`.
    pub current_mode: ((u32, u32), u32),
    pub position: (i32, i32),
    pub transform: wl_output::Transform,
    pub scale: f64,
    pub adaptive_sync_enabled: bool,
    pub vrr_supported: bool,
}

/// Pending DRM/KMS reconfiguration queued when a `zwlr_output_configuration_v1.apply`
/// request changes physical mode, transform, enabled head set, or VRR policy.
#[derive(Debug, Clone, PartialEq)]
pub struct WlrOutputReconfigure {
    pub profiles: Vec<OutputProfileConfig>,
    pub transforms: HashMap<String, Transform>,
    pub disabled_connectors: Vec<String>,
}

pub(crate) fn wl_transform_to_smithay(transform: wl_output::Transform) -> Transform {
    match transform {
        wl_output::Transform::Normal => Transform::Normal,
        wl_output::Transform::_90 => Transform::_90,
        wl_output::Transform::_180 => Transform::_180,
        wl_output::Transform::_270 => Transform::_270,
        wl_output::Transform::Flipped => Transform::Flipped,
        wl_output::Transform::Flipped90 => Transform::Flipped90,
        wl_output::Transform::Flipped180 => Transform::Flipped180,
        wl_output::Transform::Flipped270 => Transform::Flipped270,
        _ => Transform::Normal,
    }
}

pub(crate) fn smithay_transform_to_wl(transform: Transform) -> wl_output::Transform {
    match transform {
        Transform::Normal => wl_output::Transform::Normal,
        Transform::_90 => wl_output::Transform::_90,
        Transform::_180 => wl_output::Transform::_180,
        Transform::_270 => wl_output::Transform::_270,
        Transform::Flipped => wl_output::Transform::Flipped,
        Transform::Flipped90 => wl_output::Transform::Flipped90,
        Transform::Flipped180 => wl_output::Transform::Flipped180,
        Transform::Flipped270 => wl_output::Transform::Flipped270,
    }
}

fn is_rotated_90_or_270(transform: wl_output::Transform) -> bool {
    matches!(
        transform,
        wl_output::Transform::_90
            | wl_output::Transform::_270
            | wl_output::Transform::Flipped90
            | wl_output::Transform::Flipped270
    )
}

fn logical_size_for_head(
    mode_px: (u32, u32),
    scale: f64,
    transform: wl_output::Transform,
) -> (u32, u32) {
    let (eff_w, eff_h) = if is_rotated_90_or_270(transform) {
        (mode_px.1.max(1), mode_px.0.max(1))
    } else {
        (mode_px.0.max(1), mode_px.1.max(1))
    };
    let safe_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let logical_w = ((eff_w as f64) / safe_scale).round().max(1.0) as u32;
    let logical_h = ((eff_h as f64) / safe_scale).round().max(1.0) as u32;
    (logical_w, logical_h)
}

fn rects_overlap(a: PixelRect, b: PixelRect) -> bool {
    let ax1 = i64::from(a.x);
    let ay1 = i64::from(a.y);
    let ax2 = ax1 + i64::from(a.width);
    let ay2 = ay1 + i64::from(a.height);

    let bx1 = i64::from(b.x);
    let by1 = i64::from(b.y);
    let bx2 = bx1 + i64::from(b.width);
    let by2 = by1 + i64::from(b.height);

    ax1 < bx2 && bx1 < ax2 && ay1 < by2 && by1 < ay2
}

fn adaptive_sync_to_protocol(enabled: bool) -> AdaptiveSyncState {
    if enabled {
        AdaptiveSyncState::Enabled
    } else {
        AdaptiveSyncState::Disabled
    }
}

/// Per-resource user data for a `zwlr_output_head_v1` object.
pub struct OutputHeadResourceData {
    head_name: String,
    finished: AtomicBool,
}

/// Per-resource user data for a `zwlr_output_mode_v1` object.
pub struct OutputModeResourceData {
    head_id: ObjectId,
    size: (u32, u32),
    refresh: u32,
    finished: AtomicBool,
}

#[derive(Default)]
struct ConfigHeadPending {
    mode: Option<((u32, u32), u32)>,
    mode_set: bool,
    position: Option<(i32, i32)>,
    transform: Option<wl_output::Transform>,
    scale: Option<f64>,
    adaptive_sync: Option<bool>,
}

enum HeadConfigChoice {
    Disabled,
    Enabled(Arc<Mutex<ConfigHeadPending>>),
}

struct ConfigInner {
    serial: u32,
    used: bool,
    destroyed: bool,
    configured_head_ids: HashSet<ObjectId>,
    configured_by_name: HashMap<String, HeadConfigChoice>,
}

/// Per-resource user data for a `zwlr_output_configuration_v1` object.
pub struct OutputConfigResourceData {
    inner: Arc<Mutex<ConfigInner>>,
}

/// Per-resource user data for a `zwlr_output_configuration_head_v1` object.
pub struct OutputConfigHeadResourceData {
    head_id: Option<ObjectId>,
    config: Option<Arc<Mutex<ConfigInner>>>,
    pending: Option<Arc<Mutex<ConfigHeadPending>>>,
}

impl OutputConfigHeadResourceData {
    fn inert() -> Self {
        Self {
            head_id: None,
            config: None,
            pending: None,
        }
    }
}

struct BoundMode {
    resource: ZwlrOutputModeV1,
    size: (u32, u32),
    refresh: u32,
    preferred: bool,
}

struct BoundHead {
    resource: ZwlrOutputHeadV1,
    modes: Vec<BoundMode>,
    last_sent: WlrOutputHeadDescriptor,
}

struct BoundManager {
    resource: ZwlrOutputManagerV1,
    client: Client,
    heads: HashMap<String, BoundHead>,
}

/// Owns the advertised `zwlr_output_manager_v1` (version 4) global, connected head
/// descriptors (including client-disabled heads), configuration serial, and active
/// client manager bindings.
pub struct WlrOutputManagerState {
    _global: GlobalId,
    serial: u32,
    heads: Vec<WlrOutputHeadDescriptor>,
    managers: Vec<BoundManager>,
}

impl WlrOutputManagerState {
    /// Registers the `zwlr_output_manager_v1` (v4) global on `display_handle`.
    pub fn new(display_handle: &DisplayHandle) -> Self {
        let global = display_handle.create_global::<TychoCompositorState, ZwlrOutputManagerV1, ()>(
            WLR_OUTPUT_MANAGER_VERSION,
            (),
        );
        Self {
            _global: global,
            serial: 1,
            heads: Vec::new(),
            managers: Vec::new(),
        }
    }

    /// Returns the current monotonic configuration serial.
    pub fn serial(&self) -> u32 {
        self.serial
    }

    /// Returns all currently known connected heads (both enabled and client-disabled).
    pub fn heads(&self) -> &[WlrOutputHeadDescriptor] {
        &self.heads
    }

    /// Replaces the full list of known heads and broadcasts incremental changes + `Done`
    /// to all active managers when anything changed.
    pub fn set_heads(
        &mut self,
        dhandle: &DisplayHandle,
        mut next_heads: Vec<WlrOutputHeadDescriptor>,
    ) {
        for head in &mut next_heads {
            ensure_current_mode_in_modes(head);
        }
        if self.heads == next_heads {
            return;
        }
        self.heads = next_heads;
        self.serial = self.serial.wrapping_add(1);
        self.broadcast_updates(dhandle);
    }

    /// Reconciles heads against a slice of currently active [`ResolvedOutput`] entries
    /// (preserving existing mode lists, physical metadata, and VRR capabilities for
    /// unchanged connectors, removing heads absent from `resolved` unless
    /// `preserve_disabled` is true).
    pub(crate) fn sync_from_resolved_outputs(
        &mut self,
        dhandle: &DisplayHandle,
        resolved: &[(ResolvedOutput, Transform, bool, bool)],
        preserve_disabled: bool,
    ) {
        let mut prev_by_name: HashMap<String, WlrOutputHeadDescriptor> = self
            .heads
            .iter()
            .cloned()
            .map(|h| (h.name.clone(), h))
            .collect();
        let active_names: HashSet<&str> = resolved
            .iter()
            .map(|(item, _, _, _)| item.connector.as_str())
            .collect();

        let mut next_heads = Vec::with_capacity(self.heads.len().max(resolved.len()));

        for (item, transform, adaptive_sync_enabled, vrr_supported) in resolved {
            let current_mode = (
                (item.physical_px.0.max(1), item.physical_px.1.max(1)),
                item.refresh_mhz,
            );
            let wl_transform = smithay_transform_to_wl(*transform);
            let scale = if item.scale.is_finite() && item.scale > 0.0 {
                item.scale
            } else {
                1.0
            };

            let mut desc = if let Some(mut existing) = prev_by_name.remove(&item.connector) {
                existing.enabled = true;
                existing.current_mode = current_mode;
                existing.position = (item.logical_rect.x, item.logical_rect.y);
                existing.transform = wl_transform;
                existing.scale = scale;
                existing.adaptive_sync_enabled = *adaptive_sync_enabled;
                existing.vrr_supported = *vrr_supported;
                existing
            } else {
                WlrOutputHeadDescriptor {
                    name: item.connector.clone(),
                    description: format!("Project-Tycho {}", item.connector),
                    make: "Project-Tycho".to_string(),
                    model: item.connector.clone(),
                    serial_number: String::new(),
                    physical_size_mm: (0, 0),
                    modes: vec![(current_mode.0, current_mode.1, true)],
                    enabled: true,
                    current_mode,
                    position: (item.logical_rect.x, item.logical_rect.y),
                    transform: wl_transform,
                    scale,
                    adaptive_sync_enabled: *adaptive_sync_enabled,
                    vrr_supported: *vrr_supported,
                }
            };
            ensure_current_mode_in_modes(&mut desc);
            next_heads.push(desc);
        }

        if preserve_disabled {
            for old in &self.heads {
                if !active_names.contains(old.name.as_str()) && !old.enabled {
                    next_heads.push(old.clone());
                }
            }
        }

        self.set_heads(dhandle, next_heads);
    }

    /// Updates adaptive-sync / VRR capability flags for a single head by name and
    /// broadcasts an incremental update when changed.
    pub(crate) fn update_head_vrr(
        &mut self,
        dhandle: &DisplayHandle,
        name: &str,
        adaptive_sync_enabled: bool,
        vrr_supported: bool,
    ) {
        let Some(head) = self.heads.iter_mut().find(|h| h.name == name) else {
            return;
        };
        if head.adaptive_sync_enabled == adaptive_sync_enabled
            && head.vrr_supported == vrr_supported
        {
            return;
        }
        head.adaptive_sync_enabled = adaptive_sync_enabled;
        head.vrr_supported = vrr_supported;
        self.serial = self.serial.wrapping_add(1);
        self.broadcast_updates(dhandle);
    }

    /// Updates primary head mode and scale after a `resize_output` call.
    pub(crate) fn update_head_mode_and_scale(
        &mut self,
        dhandle: &DisplayHandle,
        name: &str,
        size_px: (u32, u32),
        refresh_mhz: u32,
        scale: f64,
    ) {
        let Some(head) = self.heads.iter_mut().find(|h| h.name == name) else {
            return;
        };
        let next_mode = ((size_px.0.max(1), size_px.1.max(1)), refresh_mhz);
        let safe_scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        if head.current_mode == next_mode && (head.scale - safe_scale).abs() <= f64::EPSILON {
            return;
        }
        head.current_mode = next_mode;
        head.scale = safe_scale;
        ensure_current_mode_in_modes(head);
        self.serial = self.serial.wrapping_add(1);
        self.broadcast_updates(dhandle);
    }

    fn add_manager(
        &mut self,
        dhandle: &DisplayHandle,
        client: &Client,
        resource: ZwlrOutputManagerV1,
    ) {
        let mut bound = BoundManager {
            resource,
            client: client.clone(),
            heads: HashMap::new(),
        };

        for desc in &self.heads {
            if let Some(bound_head) =
                advertise_new_head(dhandle, &bound.client, &bound.resource, desc)
            {
                bound.heads.insert(desc.name.clone(), bound_head);
            }
        }
        bound.resource.done(self.serial);
        self.managers.push(bound);
    }

    fn remove_manager(&mut self, resource: &ZwlrOutputManagerV1) {
        let target_id = resource.id();
        self.managers.retain(|m| m.resource.id() != target_id);
    }

    fn broadcast_updates(&mut self, dhandle: &DisplayHandle) {
        self.managers.retain(|m| m.resource.is_alive());
        let current_names: HashSet<&str> = self.heads.iter().map(|h| h.name.as_str()).collect();

        for bound in &mut self.managers {
            // 1. Finish any removed heads and their modes.
            let removed_names: Vec<String> = bound
                .heads
                .keys()
                .filter(|name| !current_names.contains(name.as_str()))
                .cloned()
                .collect();
            for name in removed_names {
                if let Some(removed_head) = bound.heads.remove(&name) {
                    for mode in removed_head.modes {
                        if let Some(data) = mode.resource.data::<OutputModeResourceData>() {
                            data.finished.store(true, Ordering::Relaxed);
                        }
                        if mode.resource.is_alive() {
                            mode.resource.finished();
                        }
                    }
                    if let Some(data) = removed_head.resource.data::<OutputHeadResourceData>() {
                        data.finished.store(true, Ordering::Relaxed);
                    }
                    if removed_head.resource.is_alive() {
                        removed_head.resource.finished();
                    }
                }
            }

            // 2. Update existing heads incrementally or introduce new heads.
            for desc in &self.heads {
                if let Some(existing) = bound.heads.get_mut(&desc.name) {
                    if !existing.resource.is_alive() {
                        continue;
                    }
                    update_bound_head(dhandle, &bound.client, existing, desc);
                } else if let Some(new_head) =
                    advertise_new_head(dhandle, &bound.client, &bound.resource, desc)
                {
                    bound.heads.insert(desc.name.clone(), new_head);
                }
            }

            bound.resource.done(self.serial);
        }
    }
}

fn ensure_current_mode_in_modes(desc: &mut WlrOutputHeadDescriptor) {
    let (cur_size, cur_refresh) = desc.current_mode;
    if cur_size.0 == 0 || cur_size.1 == 0 {
        return;
    }
    let exists = desc
        .modes
        .iter()
        .any(|(size, refresh, _)| *size == cur_size && *refresh == cur_refresh);
    if !exists {
        let preferred = desc.modes.is_empty();
        desc.modes.push((cur_size, cur_refresh, preferred));
    }
}

fn create_bound_mode(
    dhandle: &DisplayHandle,
    client: &Client,
    head: &ZwlrOutputHeadV1,
    size: (u32, u32),
    refresh: u32,
    preferred: bool,
) -> Option<BoundMode> {
    let version = head.version().min(WLR_OUTPUT_MODE_MAX_VERSION);
    let data = OutputModeResourceData {
        head_id: head.id(),
        size,
        refresh,
        finished: AtomicBool::new(false),
    };
    let mode_res = client
        .create_resource::<ZwlrOutputModeV1, OutputModeResourceData, TychoCompositorState>(
            dhandle, version, data,
        )
        .ok()?;
    head.mode(&mode_res);
    mode_res.size(size.0 as i32, size.1 as i32);
    if refresh > 0 {
        mode_res.refresh(refresh as i32);
    }
    if preferred {
        mode_res.preferred();
    }
    Some(BoundMode {
        resource: mode_res,
        size,
        refresh,
        preferred,
    })
}

fn advertise_new_head(
    dhandle: &DisplayHandle,
    client: &Client,
    manager: &ZwlrOutputManagerV1,
    desc: &WlrOutputHeadDescriptor,
) -> Option<BoundHead> {
    let head_data = OutputHeadResourceData {
        head_name: desc.name.clone(),
        finished: AtomicBool::new(false),
    };
    let head_res = client
        .create_resource::<ZwlrOutputHeadV1, OutputHeadResourceData, TychoCompositorState>(
            dhandle,
            manager.version(),
            head_data,
        )
        .ok()?;
    manager.head(&head_res);

    head_res.name(desc.name.clone());
    head_res.description(desc.description.clone());
    if desc.physical_size_mm.0 > 0 && desc.physical_size_mm.1 > 0 {
        head_res.physical_size(desc.physical_size_mm.0, desc.physical_size_mm.1);
    }
    if head_res.version() >= 2 {
        if !desc.make.is_empty() {
            head_res.make(desc.make.clone());
        }
        if !desc.model.is_empty() {
            head_res.model(desc.model.clone());
        }
        if !desc.serial_number.is_empty() {
            head_res.serial_number(desc.serial_number.clone());
        }
    }

    let mut bound_modes = Vec::with_capacity(desc.modes.len());
    for &(size, refresh, preferred) in &desc.modes {
        if let Some(bm) = create_bound_mode(dhandle, client, &head_res, size, refresh, preferred) {
            bound_modes.push(bm);
        }
    }

    head_res.enabled(if desc.enabled { 1 } else { 0 });
    if desc.enabled {
        if let Some(current) = bound_modes
            .iter()
            .find(|m| m.size == desc.current_mode.0 && m.refresh == desc.current_mode.1)
        {
            head_res.current_mode(&current.resource);
        }
        head_res.position(desc.position.0, desc.position.1);
        head_res.transform(desc.transform);
        head_res.scale(desc.scale);
        if head_res.version() >= 4 {
            head_res.adaptive_sync(adaptive_sync_to_protocol(desc.adaptive_sync_enabled));
        }
    }

    Some(BoundHead {
        resource: head_res,
        modes: bound_modes,
        last_sent: desc.clone(),
    })
}

fn update_bound_head(
    dhandle: &DisplayHandle,
    client: &Client,
    bound: &mut BoundHead,
    next: &WlrOutputHeadDescriptor,
) {
    // Reconcile mode list.
    bound.modes.retain(|existing_mode| {
        let still_present = next.modes.iter().any(|&(size, refresh, preferred)| {
            existing_mode.size == size
                && existing_mode.refresh == refresh
                && existing_mode.preferred == preferred
        });
        if !still_present {
            if let Some(data) = existing_mode.resource.data::<OutputModeResourceData>() {
                data.finished.store(true, Ordering::Relaxed);
            }
            if existing_mode.resource.is_alive() {
                existing_mode.resource.finished();
            }
        }
        still_present && existing_mode.resource.is_alive()
    });

    for &(size, refresh, preferred) in &next.modes {
        let already_bound = bound
            .modes
            .iter()
            .any(|m| m.size == size && m.refresh == refresh && m.preferred == preferred);
        if !already_bound {
            if let Some(bm) =
                create_bound_mode(dhandle, client, &bound.resource, size, refresh, preferred)
            {
                bound.modes.push(bm);
            }
        }
    }

    let prev = &bound.last_sent;
    if prev.enabled != next.enabled {
        bound.resource.enabled(if next.enabled { 1 } else { 0 });
    }

    if next.enabled {
        let became_enabled = !prev.enabled;
        if became_enabled || prev.current_mode != next.current_mode {
            if let Some(current) = bound
                .modes
                .iter()
                .find(|m| m.size == next.current_mode.0 && m.refresh == next.current_mode.1)
            {
                bound.resource.current_mode(&current.resource);
            }
        }
        if became_enabled || prev.position != next.position {
            bound.resource.position(next.position.0, next.position.1);
        }
        if became_enabled || prev.transform != next.transform {
            bound.resource.transform(next.transform);
        }
        if became_enabled || (prev.scale - next.scale).abs() > f64::EPSILON {
            bound.resource.scale(next.scale);
        }
        if bound.resource.version() >= 4
            && (became_enabled || prev.adaptive_sync_enabled != next.adaptive_sync_enabled)
        {
            bound
                .resource
                .adaptive_sync(adaptive_sync_to_protocol(next.adaptive_sync_enabled));
        }
    }

    bound.last_sent = next.clone();
}

impl GlobalDispatch<ZwlrOutputManagerV1, ()> for TychoCompositorState {
    fn bind(
        state: &mut Self,
        handle: &DisplayHandle,
        client: &Client,
        resource: New<ZwlrOutputManagerV1>,
        _global_data: &(),
        data_init: &mut DataInit<'_, Self>,
    ) {
        let manager = data_init.init(resource, ());
        state
            .wlr_output_manager_state
            .add_manager(handle, client, manager);
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwlrOutputManagerV1,
        request: zwlr_output_manager_v1::Request,
        _data: &(),
        _dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_output_manager_v1::Request::CreateConfiguration { id, serial } => {
                let inner = Arc::new(Mutex::new(ConfigInner {
                    serial,
                    used: false,
                    destroyed: false,
                    configured_head_ids: HashSet::new(),
                    configured_by_name: HashMap::new(),
                }));
                data_init.init(id, OutputConfigResourceData { inner });
            }
            zwlr_output_manager_v1::Request::Stop => {
                state.wlr_output_manager_state.remove_manager(resource);
                resource.finished();
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _client: ClientId, resource: &ZwlrOutputManagerV1, _data: &()) {
        state.wlr_output_manager_state.remove_manager(resource);
    }
}

impl Dispatch<ZwlrOutputHeadV1, OutputHeadResourceData> for TychoCompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ZwlrOutputHeadV1,
        request: zwlr_output_head_v1::Request,
        _data: &OutputHeadResourceData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_output_head_v1::Request::Release = request {
            // Destructor handled by wayland-server.
        }
    }
}

impl Dispatch<ZwlrOutputModeV1, OutputModeResourceData> for TychoCompositorState {
    fn request(
        _state: &mut Self,
        _client: &Client,
        _resource: &ZwlrOutputModeV1,
        request: zwlr_output_mode_v1::Request,
        _data: &OutputModeResourceData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        if let zwlr_output_mode_v1::Request::Release = request {
            // Destructor handled by wayland-server.
        }
    }
}

fn evaluate_configuration(
    state: &mut TychoCompositorState,
    resource: &ZwlrOutputConfigurationV1,
    data: &OutputConfigResourceData,
    dhandle: &DisplayHandle,
    apply: bool,
) {
    let (config_serial, snapshot_choices) = {
        let mut inner = data
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if inner.used {
            resource.post_error(
                zwlr_output_configuration_v1::Error::AlreadyUsed,
                "zwlr_output_configuration_v1 was already applied or tested",
            );
            return;
        }
        inner.used = true;
        let serial = inner.serial;

        let mut choices: HashMap<String, Option<ConfigHeadPending>> = HashMap::new();
        for (name, choice) in &inner.configured_by_name {
            match choice {
                HeadConfigChoice::Disabled => {
                    choices.insert(name.clone(), None);
                }
                HeadConfigChoice::Enabled(pending_arc) => {
                    let pending = pending_arc
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    choices.insert(
                        name.clone(),
                        Some(ConfigHeadPending {
                            mode: pending.mode,
                            mode_set: pending.mode_set,
                            position: pending.position,
                            transform: pending.transform,
                            scale: pending.scale,
                            adaptive_sync: pending.adaptive_sync,
                        }),
                    );
                }
            }
        }
        (serial, choices)
    };

    if config_serial != state.wlr_output_manager_state.serial {
        resource.cancelled();
        return;
    }

    // Every currently known connected head must be explicitly enabled or disabled.
    for head in &state.wlr_output_manager_state.heads {
        if !snapshot_choices.contains_key(&head.name) {
            resource.post_error(
                zwlr_output_configuration_v1::Error::UnconfiguredHead,
                format!("head `{}` was not configured", head.name),
            );
            return;
        }
    }

    if state.is_session_locked() {
        resource.failed();
        return;
    }

    let current_heads = state.wlr_output_manager_state.heads.clone();
    let mut proposed_heads = Vec::with_capacity(current_heads.len());
    let mut enabled_rects: Vec<PixelRect> = Vec::new();
    let mut enabled_vrr_overrides: HashMap<String, Option<bool>> = HashMap::new();

    for head in &current_heads {
        match snapshot_choices.get(&head.name) {
            Some(None) => {
                let mut disabled = head.clone();
                disabled.enabled = false;
                proposed_heads.push(disabled);
            }
            Some(Some(pending)) => {
                let mut next = head.clone();
                next.enabled = true;
                if let Some((size, refresh)) = pending.mode {
                    let eff_refresh = if refresh == 0 {
                        if head.current_mode.1 > 0 {
                            head.current_mode.1
                        } else {
                            DEFAULT_REFRESH_MHZ as u32
                        }
                    } else {
                        refresh
                    };
                    next.current_mode = (size, eff_refresh);
                }
                if let Some(pos) = pending.position {
                    next.position = pos;
                }
                if let Some(transform) = pending.transform {
                    next.transform = transform;
                }
                if let Some(scale) = pending.scale {
                    next.scale = scale;
                }
                if let Some(vrr_req) = pending.adaptive_sync {
                    if vrr_req && !head.vrr_supported {
                        resource.failed();
                        return;
                    }
                    next.adaptive_sync_enabled = vrr_req;
                }
                enabled_vrr_overrides.insert(head.name.clone(), pending.adaptive_sync);

                let (logical_w, logical_h) =
                    logical_size_for_head(next.current_mode.0, next.scale, next.transform);
                let rect = PixelRect {
                    x: next.position.0,
                    y: next.position.1,
                    width: logical_w,
                    height: logical_h,
                };
                if enabled_rects
                    .iter()
                    .any(|existing| rects_overlap(*existing, rect))
                {
                    resource.failed();
                    return;
                }
                enabled_rects.push(rect);
                ensure_current_mode_in_modes(&mut next);
                proposed_heads.push(next);
            }
            None => {
                resource.post_error(
                    zwlr_output_configuration_v1::Error::UnconfiguredHead,
                    format!("head `{}` was not configured", head.name),
                );
                return;
            }
        }
    }

    // Require at least one enabled head when at least one head is connected.
    if !current_heads.is_empty() && enabled_rects.is_empty() {
        resource.failed();
        return;
    }

    if !apply {
        resource.succeeded();
        return;
    }

    // Determine whether DRM scanout reconfiguration is needed (mode, transform, enabled set, or VRR changed).
    let needs_drm_reconfigure =
        current_heads
            .iter()
            .zip(proposed_heads.iter())
            .any(|(prev, next)| {
                prev.enabled != next.enabled
                    || prev.current_mode != next.current_mode
                    || prev.transform != next.transform
                    || prev.adaptive_sync_enabled != next.adaptive_sync_enabled
            });

    let mut resolved_with_transforms: Vec<(ResolvedOutput, Transform)> = Vec::new();
    let mut reconfig_profiles: Vec<OutputProfileConfig> = Vec::new();
    let mut reconfig_transforms: HashMap<String, Transform> = HashMap::new();
    let mut disabled_connectors: Vec<String> = Vec::new();

    for next in &proposed_heads {
        if !next.enabled {
            disabled_connectors.push(next.name.clone());
            continue;
        }
        let existing_display = state.output_display_state_for(&next.name).cloned();
        let vrr_mode = match enabled_vrr_overrides.get(&next.name).copied().flatten() {
            Some(true) => VrrMode::On,
            Some(false) => VrrMode::Off,
            None => existing_display.as_ref().map(|d| d.vrr_mode).unwrap_or(
                if next.adaptive_sync_enabled {
                    VrrMode::On
                } else {
                    VrrMode::Off
                },
            ),
        };
        let allow_tearing = existing_display.as_ref().is_some_and(|d| d.allow_tearing);

        let (logical_w, logical_h) =
            logical_size_for_head(next.current_mode.0, next.scale, next.transform);
        let logical_rect = PixelRect {
            x: next.position.0,
            y: next.position.1,
            width: logical_w,
            height: logical_h,
        };
        let resolved = ResolvedOutput {
            connector: next.name.clone(),
            physical_px: next.current_mode.0,
            refresh_mhz: next.current_mode.1,
            scale: next.scale,
            logical_rect,
            aspect_profile: AspectProfile::from_dimensions(logical_w, logical_h),
            vrr: vrr_mode,
            allow_tearing,
        };
        let smithay_transform = wl_transform_to_smithay(next.transform);
        resolved_with_transforms.push((resolved, smithay_transform));
        reconfig_transforms.insert(next.name.clone(), smithay_transform);
        reconfig_profiles.push(OutputProfileConfig {
            connector: next.name.clone(),
            physical_px: next.current_mode.0,
            refresh_mhz: next.current_mode.1,
            scale: next.scale,
            position: Some(next.position),
            vrr: vrr_mode,
            allow_tearing,
        });
    }

    state.apply_resolved_outputs_with_transforms(&resolved_with_transforms, false);
    if needs_drm_reconfigure {
        state.queue_wlr_output_reconfigure(WlrOutputReconfigure {
            profiles: reconfig_profiles,
            transforms: reconfig_transforms,
            disabled_connectors,
        });
    }
    state
        .wlr_output_manager_state
        .set_heads(dhandle, proposed_heads);
    resource.succeeded();
}

impl Dispatch<ZwlrOutputConfigurationV1, OutputConfigResourceData> for TychoCompositorState {
    fn request(
        state: &mut Self,
        _client: &Client,
        resource: &ZwlrOutputConfigurationV1,
        request: zwlr_output_configuration_v1::Request,
        data: &OutputConfigResourceData,
        dhandle: &DisplayHandle,
        data_init: &mut DataInit<'_, Self>,
    ) {
        match request {
            zwlr_output_configuration_v1::Request::EnableHead { id, head } => {
                let head_name = head
                    .data::<OutputHeadResourceData>()
                    .map(|d| d.head_name.clone());
                let head_id = head.id();

                let mut inner = data
                    .inner
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if inner.used {
                    data_init.init(id, OutputConfigHeadResourceData::inert());
                    resource.post_error(
                        zwlr_output_configuration_v1::Error::AlreadyUsed,
                        "zwlr_output_configuration_v1 was already applied or tested",
                    );
                    return;
                }
                let duplicate_id = !inner.configured_head_ids.insert(head_id.clone());
                let duplicate_name = head_name
                    .as_ref()
                    .is_some_and(|n| inner.configured_by_name.contains_key(n));
                if duplicate_id || duplicate_name {
                    data_init.init(id, OutputConfigHeadResourceData::inert());
                    resource.post_error(
                        zwlr_output_configuration_v1::Error::AlreadyConfiguredHead,
                        "head has already been configured in this zwlr_output_configuration_v1",
                    );
                    return;
                }

                let pending = Arc::new(Mutex::new(ConfigHeadPending::default()));
                if let Some(name) = head_name {
                    inner
                        .configured_by_name
                        .insert(name, HeadConfigChoice::Enabled(Arc::clone(&pending)));
                }
                data_init.init(
                    id,
                    OutputConfigHeadResourceData {
                        head_id: Some(head_id),
                        config: Some(Arc::clone(&data.inner)),
                        pending: Some(pending),
                    },
                );
            }
            zwlr_output_configuration_v1::Request::DisableHead { head } => {
                let head_name = head
                    .data::<OutputHeadResourceData>()
                    .map(|d| d.head_name.clone());
                let head_id = head.id();

                let mut inner = data
                    .inner
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if inner.used {
                    resource.post_error(
                        zwlr_output_configuration_v1::Error::AlreadyUsed,
                        "zwlr_output_configuration_v1 was already applied or tested",
                    );
                    return;
                }
                let duplicate_id = !inner.configured_head_ids.insert(head_id);
                let duplicate_name = head_name
                    .as_ref()
                    .is_some_and(|n| inner.configured_by_name.contains_key(n));
                if duplicate_id || duplicate_name {
                    resource.post_error(
                        zwlr_output_configuration_v1::Error::AlreadyConfiguredHead,
                        "head has already been configured in this zwlr_output_configuration_v1",
                    );
                    return;
                }
                if let Some(name) = head_name {
                    inner
                        .configured_by_name
                        .insert(name, HeadConfigChoice::Disabled);
                }
            }
            zwlr_output_configuration_v1::Request::Test => {
                evaluate_configuration(state, resource, data, dhandle, false);
            }
            zwlr_output_configuration_v1::Request::Apply => {
                evaluate_configuration(state, resource, data, dhandle, true);
            }
            zwlr_output_configuration_v1::Request::Destroy => {
                let mut inner = data
                    .inner
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                inner.destroyed = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, OutputConfigHeadResourceData>
    for TychoCompositorState
{
    fn request(
        _state: &mut Self,
        _client: &Client,
        resource: &ZwlrOutputConfigurationHeadV1,
        request: zwlr_output_configuration_head_v1::Request,
        data: &OutputConfigHeadResourceData,
        _dhandle: &DisplayHandle,
        _data_init: &mut DataInit<'_, Self>,
    ) {
        let (Some(expected_head_id), Some(config_arc), Some(pending_arc)) =
            (&data.head_id, &data.config, &data.pending)
        else {
            return;
        };

        {
            let config = config_arc
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if config.destroyed || config.used {
                return;
            }
        }

        let mut pending = pending_arc
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        match request {
            zwlr_output_configuration_head_v1::Request::SetMode { mode } => {
                if pending.mode_set {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::AlreadySet,
                        "mode or custom mode already set on configuration head",
                    );
                    return;
                }
                let Some(mode_data) = mode.data::<OutputModeResourceData>() else {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::InvalidMode,
                        "mode does not belong to this head",
                    );
                    return;
                };
                if mode_data.head_id != *expected_head_id
                    || mode_data.finished.load(Ordering::Relaxed)
                {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::InvalidMode,
                        "mode does not belong to this head",
                    );
                    return;
                }
                pending.mode_set = true;
                pending.mode = Some((mode_data.size, mode_data.refresh));
            }
            zwlr_output_configuration_head_v1::Request::SetCustomMode {
                width,
                height,
                refresh,
            } => {
                if pending.mode_set {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::AlreadySet,
                        "mode or custom mode already set on configuration head",
                    );
                    return;
                }
                if width <= 0 || height <= 0 || refresh < 0 {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::InvalidCustomMode,
                        "custom mode must have positive width/height and non-negative refresh",
                    );
                    return;
                }
                pending.mode_set = true;
                pending.mode = Some(((width as u32, height as u32), refresh as u32));
            }
            zwlr_output_configuration_head_v1::Request::SetPosition { x, y } => {
                if pending.position.is_some() {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::AlreadySet,
                        "position already set on configuration head",
                    );
                    return;
                }
                pending.position = Some((x, y));
            }
            zwlr_output_configuration_head_v1::Request::SetTransform { transform } => {
                if pending.transform.is_some() {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::AlreadySet,
                        "transform already set on configuration head",
                    );
                    return;
                }
                match transform {
                    WEnum::Value(val) => {
                        pending.transform = Some(val);
                    }
                    WEnum::Unknown(_) => {
                        resource.post_error(
                            zwlr_output_configuration_head_v1::Error::InvalidTransform,
                            "invalid wl_output::Transform value",
                        );
                    }
                }
            }
            zwlr_output_configuration_head_v1::Request::SetScale { scale } => {
                if pending.scale.is_some() {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::AlreadySet,
                        "scale already set on configuration head",
                    );
                    return;
                }
                if scale.is_nan() || !scale.is_finite() || scale <= 0.0 {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::InvalidScale,
                        "scale must be finite and greater than 0",
                    );
                    return;
                }
                pending.scale = Some(scale);
            }
            zwlr_output_configuration_head_v1::Request::SetAdaptiveSync { state } => {
                if pending.adaptive_sync.is_some() {
                    resource.post_error(
                        zwlr_output_configuration_head_v1::Error::AlreadySet,
                        "adaptive sync already set on configuration head",
                    );
                    return;
                }
                match state {
                    WEnum::Value(AdaptiveSyncState::Enabled) => {
                        pending.adaptive_sync = Some(true);
                    }
                    WEnum::Value(AdaptiveSyncState::Disabled) => {
                        pending.adaptive_sync = Some(false);
                    }
                    WEnum::Value(_) | WEnum::Unknown(_) => {
                        resource.post_error(
                            zwlr_output_configuration_head_v1::Error::InvalidAdaptiveSyncState,
                            "invalid adaptive sync state",
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    use smithay::reexports::wayland_server::Display;
    use tycho_tiler::{AspectProfile, PixelRect};
    use wayland_client::backend::WaylandError;
    use wayland_client::protocol::{wl_output, wl_registry};
    use wayland_client::{
        Connection, Dispatch, DispatchError, EventQueue, Proxy, QueueHandle, WEnum,
    };
    use wayland_protocols::ext::session_lock::v1::client::{
        ext_session_lock_manager_v1, ext_session_lock_v1,
    };
    use wayland_protocols_wlr::output_management::v1::client::{
        zwlr_output_configuration_head_v1, zwlr_output_configuration_v1, zwlr_output_head_v1,
        zwlr_output_manager_v1, zwlr_output_mode_v1,
    };

    use crate::ipc::{
        send_ipc_request, IpcCommand, IpcPayload, IpcRequest, IpcResponse, IpcServer,
        IPC_PROTOCOL_VERSION,
    };
    use crate::output_config::{ResolvedOutput, VrrMode};
    use crate::state::{ClientState, TychoCompositorState};

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum ConfigResult {
        Succeeded,
        Failed,
        Cancelled,
    }

    #[derive(Debug, Clone)]
    struct ClientModeState {
        proxy: zwlr_output_mode_v1::ZwlrOutputModeV1,
        width: i32,
        height: i32,
        refresh: i32,
        preferred: bool,
        finished: bool,
    }

    #[derive(Debug, Clone)]
    struct ClientHeadState {
        proxy: zwlr_output_head_v1::ZwlrOutputHeadV1,
        name: String,
        description: String,
        enabled: bool,
        position: (i32, i32),
        scale: f64,
        transform: Option<wl_output::Transform>,
        adaptive_sync: Option<zwlr_output_head_v1::AdaptiveSyncState>,
        current_mode_id: Option<wayland_client::backend::ObjectId>,
        mode_ids: Vec<wayland_client::backend::ObjectId>,
        finished: bool,
    }

    #[derive(Default)]
    struct OutputMgmtTestClient {
        manager: Option<zwlr_output_manager_v1::ZwlrOutputManagerV1>,
        lock_manager: Option<ext_session_lock_manager_v1::ExtSessionLockManagerV1>,
        heads: HashMap<wayland_client::backend::ObjectId, ClientHeadState>,
        modes: HashMap<wayland_client::backend::ObjectId, ClientModeState>,
        done_serials: Vec<u32>,
        config_results: HashMap<u32, ConfigResult>,
    }

    impl OutputMgmtTestClient {
        fn latest_serial(&self) -> u32 {
            *self
                .done_serials
                .last()
                .expect("expected at least one manager.done serial")
        }

        fn head_by_name(&self, name: &str) -> Option<&ClientHeadState> {
            self.heads.values().find(|h| h.name == name && !h.finished)
        }
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for OutputMgmtTestClient {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _data: &(),
            _conn: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            {
                match interface.as_str() {
                    "zwlr_output_manager_v1" => {
                        assert_eq!(
                            version, 4,
                            "zwlr_output_manager_v1 must advertise version 4"
                        );
                        state.manager = Some(
                            registry.bind::<zwlr_output_manager_v1::ZwlrOutputManagerV1, _, _>(
                                name,
                                version.min(4),
                                qh,
                                (),
                            ),
                        );
                    }
                    "ext_session_lock_manager_v1" => {
                        state.lock_manager = Some(
                            registry
                                .bind::<ext_session_lock_manager_v1::ExtSessionLockManagerV1, _, _>(
                                    name,
                                    version.min(1),
                                    qh,
                                    (),
                                ),
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<zwlr_output_manager_v1::ZwlrOutputManagerV1, ()> for OutputMgmtTestClient {
        fn event(
            state: &mut Self,
            _proxy: &zwlr_output_manager_v1::ZwlrOutputManagerV1,
            event: zwlr_output_manager_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            match event {
                zwlr_output_manager_v1::Event::Head { head } => {
                    let id = head.id();
                    state.heads.insert(
                        id,
                        ClientHeadState {
                            proxy: head,
                            name: String::new(),
                            description: String::new(),
                            enabled: false,
                            position: (0, 0),
                            scale: 1.0,
                            transform: None,
                            adaptive_sync: None,
                            current_mode_id: None,
                            mode_ids: Vec::new(),
                            finished: false,
                        },
                    );
                }
                zwlr_output_manager_v1::Event::Done { serial } => {
                    state.done_serials.push(serial);
                }
                _ => {}
            }
        }

        wayland_client::event_created_child!(
            OutputMgmtTestClient,
            zwlr_output_manager_v1::ZwlrOutputManagerV1,
            [
                zwlr_output_manager_v1::EVT_HEAD_OPCODE => (zwlr_output_head_v1::ZwlrOutputHeadV1, ()),
            ]
        );
    }

    impl Dispatch<zwlr_output_head_v1::ZwlrOutputHeadV1, ()> for OutputMgmtTestClient {
        fn event(
            state: &mut Self,
            proxy: &zwlr_output_head_v1::ZwlrOutputHeadV1,
            event: zwlr_output_head_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            let id = proxy.id();
            match event {
                zwlr_output_head_v1::Event::Name { name } => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.name = name;
                    }
                }
                zwlr_output_head_v1::Event::Description { description } => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.description = description;
                    }
                }
                zwlr_output_head_v1::Event::Mode { mode } => {
                    let mode_id = mode.id();
                    state.modes.insert(
                        mode_id.clone(),
                        ClientModeState {
                            proxy: mode,
                            width: 0,
                            height: 0,
                            refresh: 0,
                            preferred: false,
                            finished: false,
                        },
                    );
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.mode_ids.push(mode_id);
                    }
                }
                zwlr_output_head_v1::Event::Enabled { enabled } => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.enabled = enabled != 0;
                    }
                }
                zwlr_output_head_v1::Event::CurrentMode { mode } => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.current_mode_id = Some(mode.id());
                    }
                }
                zwlr_output_head_v1::Event::Position { x, y } => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.position = (x, y);
                    }
                }
                zwlr_output_head_v1::Event::Transform { transform } => {
                    if let (Some(head), WEnum::Value(val)) = (state.heads.get_mut(&id), transform) {
                        head.transform = Some(val);
                    }
                }
                zwlr_output_head_v1::Event::Scale { scale } => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.scale = scale;
                    }
                }
                zwlr_output_head_v1::Event::AdaptiveSync {
                    state: WEnum::Value(sync_state),
                } => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.adaptive_sync = Some(sync_state);
                    }
                }
                zwlr_output_head_v1::Event::Finished => {
                    if let Some(head) = state.heads.get_mut(&id) {
                        head.finished = true;
                    }
                }
                _ => {}
            }
        }

        wayland_client::event_created_child!(
            OutputMgmtTestClient,
            zwlr_output_head_v1::ZwlrOutputHeadV1,
            [
                zwlr_output_head_v1::EVT_MODE_OPCODE => (zwlr_output_mode_v1::ZwlrOutputModeV1, ()),
            ]
        );
    }

    impl Dispatch<zwlr_output_mode_v1::ZwlrOutputModeV1, ()> for OutputMgmtTestClient {
        fn event(
            state: &mut Self,
            proxy: &zwlr_output_mode_v1::ZwlrOutputModeV1,
            event: zwlr_output_mode_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            let id = proxy.id();
            if let Some(mode) = state.modes.get_mut(&id) {
                match event {
                    zwlr_output_mode_v1::Event::Size { width, height } => {
                        mode.width = width;
                        mode.height = height;
                    }
                    zwlr_output_mode_v1::Event::Refresh { refresh } => {
                        mode.refresh = refresh;
                    }
                    zwlr_output_mode_v1::Event::Preferred => {
                        mode.preferred = true;
                    }
                    zwlr_output_mode_v1::Event::Finished => {
                        mode.finished = true;
                    }
                    _ => {}
                }
            }
        }
    }

    impl Dispatch<zwlr_output_configuration_v1::ZwlrOutputConfigurationV1, u32>
        for OutputMgmtTestClient
    {
        fn event(
            state: &mut Self,
            _proxy: &zwlr_output_configuration_v1::ZwlrOutputConfigurationV1,
            event: zwlr_output_configuration_v1::Event,
            tag: &u32,
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
            let result = match event {
                zwlr_output_configuration_v1::Event::Succeeded => ConfigResult::Succeeded,
                zwlr_output_configuration_v1::Event::Failed => ConfigResult::Failed,
                zwlr_output_configuration_v1::Event::Cancelled => ConfigResult::Cancelled,
                _ => return,
            };
            state.config_results.insert(*tag, result);
        }
    }

    impl Dispatch<zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1, ()>
        for OutputMgmtTestClient
    {
        fn event(
            _state: &mut Self,
            _proxy: &zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1,
            _event: zwlr_output_configuration_head_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<ext_session_lock_manager_v1::ExtSessionLockManagerV1, ()> for OutputMgmtTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &ext_session_lock_manager_v1::ExtSessionLockManagerV1,
            _event: ext_session_lock_manager_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    impl Dispatch<ext_session_lock_v1::ExtSessionLockV1, ()> for OutputMgmtTestClient {
        fn event(
            _state: &mut Self,
            _proxy: &ext_session_lock_v1::ExtSessionLockV1,
            _event: ext_session_lock_v1::Event,
            _data: &(),
            _conn: &Connection,
            _qh: &QueueHandle<Self>,
        ) {
        }
    }

    struct ConnectedClient {
        conn: Connection,
        queue: EventQueue<OutputMgmtTestClient>,
        state: OutputMgmtTestClient,
    }

    impl ConnectedClient {
        fn connect(display: &mut Display<TychoCompositorState>) -> Self {
            let (server_stream, client_stream) = UnixStream::pair().expect("unix stream pair");
            display
                .handle()
                .insert_client(server_stream, Arc::new(ClientState::default()))
                .expect("insert wayland client");
            let conn = Connection::from_socket(client_stream).expect("client connection");
            let queue = conn.new_event_queue::<OutputMgmtTestClient>();
            let qh = queue.handle();
            let _registry = conn.display().get_registry(&qh, ());
            Self {
                conn,
                queue,
                state: OutputMgmtTestClient::default(),
            }
        }
    }

    fn pump_result(
        display: &mut Display<TychoCompositorState>,
        comp_state: &mut TychoCompositorState,
        client: &mut ConnectedClient,
    ) -> Result<(), DispatchError> {
        for _ in 0..4 {
            let _ = client.conn.flush();
            display
                .dispatch_clients(comp_state)
                .expect("dispatch server clients");
            display.flush_clients().expect("flush server clients");
            if let Some(guard) = client.conn.prepare_read() {
                match guard.read() {
                    Ok(_) => {}
                    Err(WaylandError::Io(err)) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(err) => return Err(DispatchError::Backend(err)),
                }
            }
            client.queue.dispatch_pending(&mut client.state)?;
        }
        Ok(())
    }

    fn pump(
        display: &mut Display<TychoCompositorState>,
        comp_state: &mut TychoCompositorState,
        client: &mut ConnectedClient,
    ) {
        pump_result(display, comp_state, client).expect("wayland roundtrip");
    }

    fn unique_temp_ipc_path(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "tycho-wlr-output-mgmt-{tag}-{}-{id}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp ipc dir");
        dir.join("tycho-compositor.sock")
    }

    fn ipc_call(
        state: &mut TychoCompositorState,
        ipc_path: &Path,
        command: IpcCommand,
    ) -> IpcResponse {
        let path = ipc_path.to_path_buf();
        let handle = thread::spawn(move || {
            send_ipc_request(
                &path,
                &IpcRequest {
                    version: IPC_PROTOCOL_VERSION,
                    command,
                },
            )
            .expect("IPC request failed")
        });
        for _ in 0..100 {
            state.poll_ipc();
            if handle.is_finished() {
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
        handle.join().expect("IPC thread panicked")
    }

    fn two_head_setup(
        ipc_server: Option<IpcServer>,
    ) -> (Display<TychoCompositorState>, TychoCompositorState) {
        let display: Display<TychoCompositorState> = Display::new().expect("wayland display");
        let mut comp_state = TychoCompositorState::new(display.handle(), 1920, 1080, ipc_server);
        let dp1 = ResolvedOutput {
            connector: "DP-1".to_string(),
            physical_px: (2560, 1440),
            refresh_mhz: 120_000,
            scale: 1.0,
            logical_rect: PixelRect {
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
            },
            aspect_profile: AspectProfile::from_dimensions(2560, 1440),
            vrr: VrrMode::Off,
            allow_tearing: false,
        };
        let hdmi1 = ResolvedOutput {
            connector: "HDMI-A-1".to_string(),
            physical_px: (1920, 1080),
            refresh_mhz: 60_000,
            scale: 1.0,
            logical_rect: PixelRect {
                x: 2560,
                y: 0,
                width: 1920,
                height: 1080,
            },
            aspect_profile: AspectProfile::from_dimensions(1920, 1080),
            vrr: VrrMode::Off,
            allow_tearing: false,
        };
        comp_state.apply_resolved_outputs(&[dp1, hdmi1]);
        (display, comp_state)
    }

    #[test]
    fn wlr_output_manager_advertises_heads_validates_test_and_applies_multi_head_config() {
        let ipc_path = unique_temp_ipc_path("multi-head");
        let ipc_server = IpcServer::bind(&ipc_path).expect("bind IPC server");
        let (mut display, mut comp_state) = two_head_setup(Some(ipc_server));
        let mut client = ConnectedClient::connect(&mut display);
        pump(&mut display, &mut comp_state, &mut client);

        assert!(client.state.manager.is_some());
        let initial_serial = client.state.latest_serial();
        let dp1 = client
            .state
            .head_by_name("DP-1")
            .expect("DP-1 advertised")
            .clone();
        let hdmi1 = client
            .state
            .head_by_name("HDMI-A-1")
            .expect("HDMI-A-1 advertised")
            .clone();

        assert!(dp1.enabled);
        assert_eq!(dp1.position, (0, 0));
        assert!((dp1.scale - 1.0).abs() < f64::EPSILON);
        let dp1_mode_id = dp1.current_mode_id.clone().expect("DP-1 current mode");
        let dp1_mode = client.state.modes.get(&dp1_mode_id).expect("DP-1 mode");
        assert_eq!(
            (dp1_mode.width, dp1_mode.height, dp1_mode.refresh),
            (2560, 1440, 120_000)
        );
        assert!(dp1_mode.preferred);

        assert!(hdmi1.enabled);
        assert_eq!(hdmi1.position, (2560, 0));
        assert!((hdmi1.scale - 1.0).abs() < f64::EPSILON);
        let hdmi1_mode_id = hdmi1
            .current_mode_id
            .clone()
            .expect("HDMI-A-1 current mode");
        let hdmi1_mode = client
            .state
            .modes
            .get(&hdmi1_mode_id)
            .expect("HDMI-A-1 mode");
        assert_eq!(
            (hdmi1_mode.width, hdmi1_mode.height, hdmi1_mode.refresh),
            (1920, 1080, 60_000)
        );
        assert!(hdmi1_mode.proxy.is_alive());

        let manager = client.state.manager.clone().expect("manager");
        let qh = client.queue.handle();

        // 1. Overlapping Test -> Failed, state unchanged, serial unchanged.
        let cfg_overlap = manager.create_configuration(initial_serial, &qh, 1);
        let h1 = cfg_overlap.enable_head(&dp1.proxy, &qh, ());
        h1.set_position(0, 0);
        let h2 = cfg_overlap.enable_head(&hdmi1.proxy, &qh, ());
        h2.set_position(100, 0);
        cfg_overlap.test();
        pump(&mut display, &mut comp_state, &mut client);
        assert_eq!(
            client.state.config_results.get(&1),
            Some(&ConfigResult::Failed)
        );
        assert_eq!(client.state.latest_serial(), initial_serial);
        assert_eq!(comp_state.active_outputs().len(), 2);
        cfg_overlap.destroy();

        // 2. Stale serial Apply -> Cancelled.
        let cfg_stale = manager.create_configuration(initial_serial.wrapping_sub(1), &qh, 2);
        let _ = cfg_stale.enable_head(&dp1.proxy, &qh, ());
        let _ = cfg_stale.enable_head(&hdmi1.proxy, &qh, ());
        cfg_stale.apply();
        pump(&mut display, &mut comp_state, &mut client);
        assert_eq!(
            client.state.config_results.get(&2),
            Some(&ConfigResult::Cancelled)
        );
        cfg_stale.destroy();

        // 3. Valid Apply: scale DP-1 to 2.0 (1280x720 logical at (0, 0)) and disable HDMI-A-1.
        let cfg_apply = manager.create_configuration(initial_serial, &qh, 3);
        let h1 = cfg_apply.enable_head(&dp1.proxy, &qh, ());
        h1.set_position(0, 0);
        h1.set_scale(2.0);
        cfg_apply.disable_head(&hdmi1.proxy);
        cfg_apply.apply();
        pump(&mut display, &mut comp_state, &mut client);

        assert_eq!(
            client.state.config_results.get(&3),
            Some(&ConfigResult::Succeeded)
        );
        let post_apply_serial = client.state.latest_serial();
        assert_ne!(post_apply_serial, initial_serial);
        cfg_apply.destroy();

        // GetOutputs reports only DP-1 at 1280x720.
        match ipc_call(&mut comp_state, &ipc_path, IpcCommand::GetOutputs) {
            IpcResponse::Ok {
                payload: IpcPayload::Outputs(outputs),
                ..
            } => {
                assert_eq!(outputs.len(), 1);
                assert_eq!(outputs[0].name, "DP-1");
                assert_eq!((outputs[0].width, outputs[0].height), (1280, 720));
            }
            other => panic!("expected Ok(Outputs) payload, got {other:?}"),
        }

        // HDMI-A-1 remains advertised as an enabled == false head (not finished).
        let hdmi1_disabled = client
            .state
            .head_by_name("HDMI-A-1")
            .expect("HDMI-A-1 still advertised while disabled")
            .clone();
        assert!(!hdmi1_disabled.enabled);
        assert!(!hdmi1_disabled.finished);

        // 4. Subsequent Apply re-enables HDMI-A-1 next to DP-1 at (1280, 0).
        let cfg_reenable = manager.create_configuration(post_apply_serial, &qh, 4);
        let h1 = cfg_reenable.enable_head(&dp1.proxy, &qh, ());
        h1.set_position(0, 0);
        h1.set_scale(2.0);
        let h2 = cfg_reenable.enable_head(&hdmi1_disabled.proxy, &qh, ());
        h2.set_position(1280, 0);
        cfg_reenable.apply();
        pump(&mut display, &mut comp_state, &mut client);

        assert_eq!(
            client.state.config_results.get(&4),
            Some(&ConfigResult::Succeeded)
        );
        let hdmi1_reenabled = client
            .state
            .head_by_name("HDMI-A-1")
            .expect("HDMI-A-1 re-enabled");
        assert!(hdmi1_reenabled.enabled);
        assert_eq!(hdmi1_reenabled.position, (1280, 0));

        match ipc_call(&mut comp_state, &ipc_path, IpcCommand::GetOutputs) {
            IpcResponse::Ok {
                payload: IpcPayload::Outputs(outputs),
                ..
            } => {
                assert_eq!(outputs.len(), 2);
                assert_eq!(outputs[0].name, "DP-1");
                assert_eq!(outputs[1].name, "HDMI-A-1");
            }
            other => panic!("expected 2 outputs after re-enable, got {other:?}"),
        }
        cfg_reenable.destroy();
    }

    #[test]
    fn wlr_output_manager_enforces_protocol_errors_and_session_lock_gate() {
        let (mut display, mut comp_state) = two_head_setup(None);

        // 1. Configuring only 1 of 2 heads on Test posts UnconfiguredHead (error code 2).
        {
            let mut client = ConnectedClient::connect(&mut display);
            pump(&mut display, &mut comp_state, &mut client);
            let serial = client.state.latest_serial();
            let manager = client.state.manager.clone().expect("manager");
            let dp1 = client.state.head_by_name("DP-1").expect("DP-1").clone();
            let qh = client.queue.handle();

            let cfg = manager.create_configuration(serial, &qh, 10);
            let _ = cfg.enable_head(&dp1.proxy, &qh, ());
            cfg.test();

            let err = pump_result(&mut display, &mut comp_state, &mut client)
                .expect_err("expected UnconfiguredHead protocol error");
            match err {
                DispatchError::Backend(WaylandError::Protocol(proto)) => {
                    assert_eq!(
                        proto.code,
                        zwlr_output_configuration_v1::Error::UnconfiguredHead as u32
                    );
                }
                other => panic!("expected protocol error UnconfiguredHead, got {other:?}"),
            }
        }

        // 2. Setting scale <= 0 posts InvalidScale (error code 5).
        {
            let mut client = ConnectedClient::connect(&mut display);
            pump(&mut display, &mut comp_state, &mut client);
            let serial = client.state.latest_serial();
            let manager = client.state.manager.clone().expect("manager");
            let dp1 = client.state.head_by_name("DP-1").expect("DP-1").clone();
            let qh = client.queue.handle();

            let cfg = manager.create_configuration(serial, &qh, 11);
            let head_cfg = cfg.enable_head(&dp1.proxy, &qh, ());
            head_cfg.set_scale(0.0);

            let err = pump_result(&mut display, &mut comp_state, &mut client)
                .expect_err("expected InvalidScale protocol error");
            match err {
                DispatchError::Backend(WaylandError::Protocol(proto)) => {
                    assert_eq!(
                        proto.code,
                        zwlr_output_configuration_head_v1::Error::InvalidScale as u32
                    );
                }
                other => panic!("expected protocol error InvalidScale, got {other:?}"),
            }
        }

        // 3. Calling Apply while ext-session-lock-v1 is locked replies Event::Failed
        //    without modifying active outputs.
        {
            let mut client = ConnectedClient::connect(&mut display);
            pump(&mut display, &mut comp_state, &mut client);
            let lock_mgr = client
                .state
                .lock_manager
                .clone()
                .expect("ext_session_lock_manager_v1");
            let qh = client.queue.handle();
            let _lock = lock_mgr.lock(&qh, ());
            pump(&mut display, &mut comp_state, &mut client);
            assert!(comp_state.is_session_locked());

            let serial = client.state.latest_serial();
            let manager = client.state.manager.clone().expect("manager");
            let dp1 = client.state.head_by_name("DP-1").expect("DP-1").clone();
            let hdmi1 = client
                .state
                .head_by_name("HDMI-A-1")
                .expect("HDMI-A-1")
                .clone();

            let cfg = manager.create_configuration(serial, &qh, 12);
            let h1 = cfg.enable_head(&dp1.proxy, &qh, ());
            h1.set_scale(2.0);
            cfg.disable_head(&hdmi1.proxy);
            cfg.apply();
            pump(&mut display, &mut comp_state, &mut client);

            assert_eq!(
                client.state.config_results.get(&12),
                Some(&ConfigResult::Failed)
            );
            assert_eq!(comp_state.active_outputs().len(), 2);
            assert_eq!(
                comp_state.output_logical_rect("DP-1"),
                Some(PixelRect {
                    x: 0,
                    y: 0,
                    width: 2560,
                    height: 1440,
                })
            );
            cfg.destroy();
        }
    }

    #[test]
    fn wlr_output_reconfigure_carries_rotated_transforms() {
        use smithay::utils::Transform;

        let mut display: Display<TychoCompositorState> = Display::new().expect("wayland display");
        let mut comp_state = TychoCompositorState::new(display.handle(), 1920, 1080, None);
        let dp1_init = ResolvedOutput {
            connector: "DP-1".to_string(),
            physical_px: (1920, 1080),
            refresh_mhz: 60_000,
            scale: 1.0,
            logical_rect: PixelRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            aspect_profile: AspectProfile::from_dimensions(1920, 1080),
            vrr: VrrMode::Off,
            allow_tearing: false,
        };
        let hdmi1_init = ResolvedOutput {
            connector: "HDMI-A-1".to_string(),
            physical_px: (1920, 1080),
            refresh_mhz: 60_000,
            scale: 1.0,
            logical_rect: PixelRect {
                x: 1920,
                y: 0,
                width: 1920,
                height: 1080,
            },
            aspect_profile: AspectProfile::from_dimensions(1920, 1080),
            vrr: VrrMode::Off,
            allow_tearing: false,
        };
        comp_state.apply_resolved_outputs(&[dp1_init, hdmi1_init]);

        let mut client = ConnectedClient::connect(&mut display);
        pump(&mut display, &mut comp_state, &mut client);

        let serial = client.state.latest_serial();
        let manager = client.state.manager.clone().expect("manager");
        let dp1 = client.state.head_by_name("DP-1").expect("DP-1").clone();
        let hdmi1 = client
            .state
            .head_by_name("HDMI-A-1")
            .expect("HDMI-A-1")
            .clone();
        let qh = client.queue.handle();

        let cfg = manager.create_configuration(serial, &qh, 20);
        let h1 = cfg.enable_head(&dp1.proxy, &qh, ());
        h1.set_position(0, 0);
        h1.set_scale(1.0);
        h1.set_transform(wayland_client::protocol::wl_output::Transform::_90);
        let h2 = cfg.enable_head(&hdmi1.proxy, &qh, ());
        h2.set_position(1080, 0);
        h2.set_scale(1.0);
        h2.set_transform(wayland_client::protocol::wl_output::Transform::Normal);
        cfg.apply();
        pump(&mut display, &mut comp_state, &mut client);

        assert_eq!(
            client.state.config_results.get(&20),
            Some(&ConfigResult::Succeeded)
        );
        let reconfig = comp_state
            .take_pending_wlr_output_reconfigure()
            .expect("rotating DP-1 must queue WlrOutputReconfigure");
        assert_eq!(reconfig.transforms.get("DP-1"), Some(&Transform::_90));
        assert_eq!(
            reconfig.transforms.get("HDMI-A-1"),
            Some(&Transform::Normal)
        );
        assert_eq!(
            comp_state.output_logical_rect("DP-1"),
            Some(PixelRect {
                x: 0,
                y: 0,
                width: 1080,
                height: 1920,
            })
        );
        assert_eq!(
            comp_state.output_logical_rect("HDMI-A-1"),
            Some(PixelRect {
                x: 1080,
                y: 0,
                width: 1920,
                height: 1080,
            })
        );
        cfg.destroy();
    }
}
