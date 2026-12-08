use std::path::PathBuf;
use std::sync::Arc;

use crate::bridge::{AudioStatusView, ControlBackend, ControlSnapshot, PowerProfileView};
use crate::ControlError;

/// Canonical GTK 4 application ID for the Tycho Control settings app.
pub const GUI_APP_ID: &str = "org.tycho.Control";

/// Minimum settings window width in logical pixels.
pub const MIN_WINDOW_WIDTH_PX: i32 = 720;

/// Minimum settings window height in logical pixels.
pub const MIN_WINDOW_HEIGHT_PX: i32 = 480;

/// Zero-animation GTK 4 stylesheet for the Tycho Control settings app (`sway-settings` port).
pub const SETTINGS_CSS: &str = r#"
window,
.tycho-sidebar,
.tycho-sidebar row,
stack,
button,
switch,
switch slider,
label {
    transition: none;
    animation: none;
}

window {
    background-color: #181a1f;
    color: #e6e9ef;
}

.tycho-sidebar {
    background-color: #14161a;
    border-right: 1px solid #2c313c;
}

.tycho-sidebar row {
    padding: 10px 14px;
    color: #cdd6f4;
}

.tycho-sidebar row:selected {
    background-color: #282d36;
    color: #89dceb;
}

.tycho-page {
    padding: 16px;
}

.tycho-page-title {
    font-size: 16px;
    font-weight: bold;
    margin-bottom: 8px;
}

.tycho-status-bar {
    padding: 6px 12px;
    background-color: #14161a;
    border-top: 1px solid #2c313c;
    color: #a6adc8;
}

button {
    background-color: #232730;
    color: #e6e9ef;
    border: 1px solid #353b45;
    border-radius: 4px;
    padding: 6px 12px;
}

button:hover,
button:focus {
    background-color: #2f3542;
}
"#;

/// Canonical page IDs shared by the GTK 4 GUI, `ratatui` TUI, and CLI `--dry-run` output.
pub const GUI_PAGE_IDS: [&str; 7] = [
    "display", "audio", "power", "input", "network", "sharing", "slots",
];

/// Headless summary model for a single settings page in the GTK 4 UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiPageSummary {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: String,
}

/// Formats a display output row label with resolution, VRR mode, and tearing state.
pub fn format_output_row_label(
    name: &str,
    width: i32,
    height: i32,
    vrr_mode: &str,
    allow_tearing: bool,
) -> String {
    format!(
        "{name} ({width}x{height}) — VRR: {vrr_mode}, Tearing: {}",
        if allow_tearing { "on" } else { "off" }
    )
}

/// Formats the Audio summary line preserving sink description/name fallback order.
pub fn format_audio_summary(audio: &AudioStatusView) -> String {
    let sink = audio
        .node_description
        .as_deref()
        .or(audio.node_name.as_deref())
        .unwrap_or("default-sink");
    format!(
        "{}% ({}) — {}",
        audio.volume_pct,
        if audio.muted { "muted" } else { "unmuted" },
        sink
    )
}

/// Formats the Power summary line preserving available profiles and backend.
pub fn format_power_summary(power: &PowerProfileView) -> String {
    let available = if power.available.is_empty() {
        "none".to_string()
    } else {
        power.available.join(", ")
    };
    format!(
        "Active: {} | Available: {} (backend: {})",
        power.active, available, power.backend
    )
}

/// Converts a GTK 4 application exit code into a `ControlError` when non-zero.
pub fn check_gtk_exit_code(code: i32) -> Result<(), ControlError> {
    if code == 0 {
        Ok(())
    } else {
        Err(ControlError::Ipc(format!(
            "GTK 4 application exited with status {code}"
        )))
    }
}

/// Builds headless summaries for all 7 settings pages with graceful `"Unavailable"` fallbacks.
pub fn build_gui_page_summaries(snapshot: &ControlSnapshot) -> Vec<GuiPageSummary> {
    let display_summary = if snapshot.outputs.is_empty() {
        "Unavailable (no display outputs detected)".to_string()
    } else {
        snapshot
            .outputs
            .iter()
            .map(|o| {
                format!(
                    "{} ({}x{}, VRR: {}, Tearing: {})",
                    o.name,
                    o.width,
                    o.height,
                    o.vrr_mode,
                    if o.allow_tearing { "on" } else { "off" }
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
    };

    let audio_summary = match &snapshot.audio {
        Some(audio) => format_audio_summary(audio),
        None => "Unavailable (audio subsystem offline)".to_string(),
    };

    let power_summary = match &snapshot.power_profile {
        Some(power) => format_power_summary(power),
        None => "Unavailable (power profile service offline)".to_string(),
    };

    let input_summary =
        "Declarative XKB keyboard and libinput pointer config (input.conf)".to_string();

    let network_summary = match (&snapshot.network, &snapshot.vpn_profiles) {
        (None, None) => "Unavailable (network and VPN services offline)".to_string(),
        (net_opt, vpn_opt) => {
            let net_part = match net_opt {
                Some(net) => format!(
                    "SSID: {}, Links: {}, BT: {} ({})",
                    net.active_ssid.as_deref().unwrap_or("disconnected"),
                    net.link_count,
                    if net.bluetooth_powered { "on" } else { "off" },
                    net.bluetooth_tui
                ),
                None => "Network: Unavailable".to_string(),
            };
            let vpn_part = match vpn_opt {
                Some(vpn) => format!(
                    "WG: [{}], OpenVPN: [{}]",
                    vpn.wireguard.join(", "),
                    vpn.openvpn.join(", ")
                ),
                None => "VPN: Unavailable".to_string(),
            };
            format!("{net_part} | {vpn_part}")
        }
    };

    let sharing_summary = match &snapshot.sharing {
        Some(sharing) => format!(
            "mDNS: {}, WSDD: {}, VNC ({}): {}, SSH: {}, SMB: {}",
            if sharing.mdns_active { "on" } else { "off" },
            if sharing.wsdd_active { "on" } else { "off" },
            sharing.remote_desktop_slot,
            if sharing.remote_desktop_active {
                "on"
            } else {
                "off"
            },
            if sharing.ssh_active { "on" } else { "off" },
            if sharing.smb_active { "on" } else { "off" }
        ),
        None => "Unavailable (sharing service offline)".to_string(),
    };

    let slots_summary = if snapshot.slots.slots.is_empty() {
        "Unavailable (no slots configured)".to_string()
    } else {
        let preview = snapshot
            .slots
            .slots
            .iter()
            .take(4)
            .map(|(id, spec)| format!("{id} -> {}", spec.command))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{} slots ({preview})", snapshot.slots.slots.len())
    };

    vec![
        GuiPageSummary {
            id: "display",
            title: "Display",
            summary: display_summary,
        },
        GuiPageSummary {
            id: "audio",
            title: "Audio",
            summary: audio_summary,
        },
        GuiPageSummary {
            id: "power",
            title: "Power",
            summary: power_summary,
        },
        GuiPageSummary {
            id: "input",
            title: "Input",
            summary: input_summary,
        },
        GuiPageSummary {
            id: "network",
            title: "Network",
            summary: network_summary,
        },
        GuiPageSummary {
            id: "sharing",
            title: "Sharing",
            summary: sharing_summary,
        },
        GuiPageSummary {
            id: "slots",
            title: "Slots",
            summary: slots_summary,
        },
    ]
}

#[cfg(feature = "gtk4-ui")]
fn next_vrr_mode(current: &str) -> &'static str {
    match current {
        "off" => "on",
        "on" => "fullscreen-only",
        _ => "off",
    }
}

#[cfg(feature = "gtk4-ui")]
fn spawn_backend_task<T, F, C>(work: F, on_done: C)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    C: FnOnce(T) + 'static,
{
    gtk4::glib::MainContext::default().spawn_local(async move {
        if let Ok(result) = gtk4::gio::spawn_blocking(work).await {
            on_done(result);
        }
    });
}

#[cfg(feature = "gtk4-ui")]
fn populate_settings_stack(
    stack: &gtk4::Stack,
    status_label: &gtk4::Label,
    backend: &Arc<dyn ControlBackend + Send + Sync>,
    config_dir: &std::path::Path,
    snapshot: &ControlSnapshot,
) {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use gtk4::glib;
    use gtk4::prelude::*;

    let summaries = build_gui_page_summaries(snapshot);

    // Helper to create a page container with title + summary
    let make_page_box = |title: &str, summary_text: &str| -> (gtk4::Box, gtk4::Label) {
        let page_box = gtk4::Box::new(gtk4::Orientation::Vertical, 10);
        page_box.add_css_class("tycho-page");
        let heading = gtk4::Label::new(Some(title));
        heading.set_xalign(0.0);
        heading.add_css_class("tycho-page-title");
        let summary = gtk4::Label::new(Some(summary_text));
        summary.set_xalign(0.0);
        summary.set_wrap(true);
        page_box.append(&heading);
        page_box.append(&summary);
        (page_box, summary)
    };

    // 1. Display page
    {
        let (page, _) = make_page_box("Display & VRR", &summaries[0].summary);
        if snapshot.outputs.is_empty() {
            let empty = gtk4::Label::new(Some("No active outputs reported by compositor."));
            empty.set_xalign(0.0);
            page.append(&empty);
        } else {
            for out in &snapshot.outputs {
                let row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
                let width = i32::try_from(out.width).unwrap_or(i32::MAX);
                let height = i32::try_from(out.height).unwrap_or(i32::MAX);
                let info = gtk4::Label::new(Some(&format_output_row_label(
                    &out.name,
                    width,
                    height,
                    &out.vrr_mode,
                    out.allow_tearing,
                )));
                info.set_xalign(0.0);
                info.set_hexpand(true);

                let vrr_btn = gtk4::Button::with_label("Cycle VRR");
                let vrr_state = Rc::new(RefCell::new(out.vrr_mode.clone()));
                let tearing_state = Rc::new(Cell::new(out.allow_tearing));
                let out_name_vrr = out.name.clone();
                let backend_vrr = Arc::clone(backend);
                let status_vrr = status_label.clone();
                let info_vrr = info.clone();
                let vrr_for_vrr = Rc::clone(&vrr_state);
                let tearing_for_vrr = Rc::clone(&tearing_state);
                vrr_btn.connect_clicked(move |btn| {
                    let next = next_vrr_mode(&vrr_for_vrr.borrow());
                    btn.set_sensitive(false);
                    let btn_done = btn.clone();
                    let backend_job = Arc::clone(&backend_vrr);
                    let out_job = out_name_vrr.clone();
                    let out_done = out_name_vrr.clone();
                    let vrr_done = Rc::clone(&vrr_for_vrr);
                    let tearing_done = Rc::clone(&tearing_for_vrr);
                    let info_done = info_vrr.clone();
                    let status_done = status_vrr.clone();
                    spawn_backend_task(
                        move || backend_job.set_output_vrr(Some(&out_job), next),
                        move |res| {
                            btn_done.set_sensitive(true);
                            match res {
                                Ok(()) => {
                                    *vrr_done.borrow_mut() = next.to_string();
                                    info_done.set_text(&format_output_row_label(
                                        &out_done,
                                        width,
                                        height,
                                        next,
                                        tearing_done.get(),
                                    ));
                                    status_done
                                        .set_text(&format!("Set VRR on {out_done} -> {next}"));
                                }
                                Err(err) => {
                                    status_done.set_text(&format!("VRR update failed: {err}"));
                                }
                            }
                        },
                    );
                });

                let tear_btn = gtk4::Button::with_label("Toggle Tearing");
                let out_name_tear = out.name.clone();
                let backend_tear = Arc::clone(backend);
                let status_tear = status_label.clone();
                let info_tear = info.clone();
                let vrr_for_tear = Rc::clone(&vrr_state);
                let tearing_for_btn = Rc::clone(&tearing_state);
                tear_btn.connect_clicked(move |btn| {
                    let next = !tearing_for_btn.get();
                    btn.set_sensitive(false);
                    let btn_done = btn.clone();
                    let backend_job = Arc::clone(&backend_tear);
                    let out_job = out_name_tear.clone();
                    let out_done = out_name_tear.clone();
                    let vrr_done = Rc::clone(&vrr_for_tear);
                    let tearing_done = Rc::clone(&tearing_for_btn);
                    let info_done = info_tear.clone();
                    let status_done = status_tear.clone();
                    spawn_backend_task(
                        move || backend_job.set_output_tearing(Some(&out_job), next),
                        move |res| {
                            btn_done.set_sensitive(true);
                            match res {
                                Ok(()) => {
                                    tearing_done.set(next);
                                    let current_vrr = vrr_done.borrow();
                                    info_done.set_text(&format_output_row_label(
                                        &out_done,
                                        width,
                                        height,
                                        &current_vrr,
                                        next,
                                    ));
                                    status_done.set_text(&format!(
                                        "Set tearing on {out_done} -> {}",
                                        if next { "on" } else { "off" }
                                    ));
                                }
                                Err(err) => {
                                    status_done.set_text(&format!("Tearing update failed: {err}"));
                                }
                            }
                        },
                    );
                });

                row.append(&info);
                row.append(&vrr_btn);
                row.append(&tear_btn);
                page.append(&row);
            }
        }
        stack.add_named(&page, Some("display"));
    }

    // 2. Audio page
    {
        let (page, audio_summary_label) = make_page_box("Audio", &summaries[1].summary);
        let controls = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let current_vol = Rc::new(Cell::new(
            snapshot.audio.as_ref().map(|a| a.volume_pct).unwrap_or(50),
        ));

        let vol_down = gtk4::Button::with_label("-5%");
        let backend_down = Arc::clone(backend);
        let status_down = status_label.clone();
        let vol_for_down = Rc::clone(&current_vol);
        let summary_down = audio_summary_label.clone();
        vol_down.connect_clicked(move |btn| {
            let target = vol_for_down.get().saturating_sub(5);
            btn.set_sensitive(false);
            let btn_done = btn.clone();
            let backend_job = Arc::clone(&backend_down);
            let vol_done = Rc::clone(&vol_for_down);
            let summary_done = summary_down.clone();
            let status_done = status_down.clone();
            spawn_backend_task(
                move || backend_job.set_audio_volume(target),
                move |res| {
                    btn_done.set_sensitive(true);
                    match res {
                        Ok(view) => {
                            vol_done.set(view.volume_pct);
                            summary_done.set_text(&format_audio_summary(&view));
                            status_done.set_text(&format!("Audio volume -> {}%", view.volume_pct));
                        }
                        Err(err) => status_done.set_text(&format!("Volume update failed: {err}")),
                    }
                },
            );
        });

        let vol_up = gtk4::Button::with_label("+5%");
        let backend_up = Arc::clone(backend);
        let status_up = status_label.clone();
        let vol_for_up = Rc::clone(&current_vol);
        let summary_up = audio_summary_label.clone();
        vol_up.connect_clicked(move |btn| {
            let target = vol_for_up.get().saturating_add(5).min(150);
            btn.set_sensitive(false);
            let btn_done = btn.clone();
            let backend_job = Arc::clone(&backend_up);
            let vol_done = Rc::clone(&vol_for_up);
            let summary_done = summary_up.clone();
            let status_done = status_up.clone();
            spawn_backend_task(
                move || backend_job.set_audio_volume(target),
                move |res| {
                    btn_done.set_sensitive(true);
                    match res {
                        Ok(view) => {
                            vol_done.set(view.volume_pct);
                            summary_done.set_text(&format_audio_summary(&view));
                            status_done.set_text(&format!("Audio volume -> {}%", view.volume_pct));
                        }
                        Err(err) => status_done.set_text(&format!("Volume update failed: {err}")),
                    }
                },
            );
        });

        let mute_btn = gtk4::Button::with_label("Toggle Mute");
        let backend_mute = Arc::clone(backend);
        let status_mute = status_label.clone();
        let vol_for_mute = Rc::clone(&current_vol);
        let summary_mute = audio_summary_label;
        mute_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let btn_done = btn.clone();
            let backend_job = Arc::clone(&backend_mute);
            let vol_done = Rc::clone(&vol_for_mute);
            let summary_done = summary_mute.clone();
            let status_done = status_mute.clone();
            spawn_backend_task(
                move || backend_job.toggle_audio_mute(),
                move |res| {
                    btn_done.set_sensitive(true);
                    match res {
                        Ok(view) => {
                            vol_done.set(view.volume_pct);
                            summary_done.set_text(&format_audio_summary(&view));
                            status_done.set_text(&format!(
                                "Audio {} ({}%)",
                                if view.muted { "muted" } else { "unmuted" },
                                view.volume_pct
                            ));
                        }
                        Err(err) => status_done.set_text(&format!("Audio mute failed: {err}")),
                    }
                },
            );
        });

        controls.append(&vol_down);
        controls.append(&vol_up);
        controls.append(&mute_btn);
        page.append(&controls);
        stack.add_named(&page, Some("audio"));
    }

    // 3. Power page
    {
        let (page, power_summary_label) = make_page_box("Power Profiles", &summaries[2].summary);
        let controls = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        for profile in ["performance", "balanced", "power-saver"] {
            let btn = gtk4::Button::with_label(profile);
            let backend_p = Arc::clone(backend);
            let status_p = status_label.clone();
            let summary_p = power_summary_label.clone();
            btn.connect_clicked(move |clicked_btn| {
                clicked_btn.set_sensitive(false);
                let btn_done = clicked_btn.clone();
                let backend_job = Arc::clone(&backend_p);
                let summary_done = summary_p.clone();
                let status_done = status_p.clone();
                spawn_backend_task(
                    move || backend_job.set_power_profile(profile),
                    move |res| {
                        btn_done.set_sensitive(true);
                        match res {
                            Ok(view) => {
                                summary_done.set_text(&format_power_summary(&view));
                                status_done.set_text(&format!("Power profile -> {}", view.active));
                            }
                            Err(err) => {
                                status_done.set_text(&format!("Power profile failed: {err}"))
                            }
                        }
                    },
                );
            });
            controls.append(&btn);
        }
        page.append(&controls);
        stack.add_named(&page, Some("power"));
    }

    // 4. Input page
    {
        let (page, _) = make_page_box("Input & Locale", &summaries[3].summary);
        let apply_btn = gtk4::Button::with_label("Apply input.conf");
        let backend_in = Arc::clone(backend);
        let status_in = status_label.clone();
        let input_path = config_dir.join("input.conf");
        apply_btn.connect_clicked(move |btn| {
            btn.set_sensitive(false);
            let btn_done = btn.clone();
            let backend_job = Arc::clone(&backend_in);
            let path_job = input_path.clone();
            let path_done = input_path.clone();
            let status_done = status_in.clone();
            spawn_backend_task(
                move || backend_job.apply_input_config(&path_job),
                move |res| {
                    btn_done.set_sensitive(true);
                    match res {
                        Ok(()) => status_done
                            .set_text(&format!("Applied input config ({})", path_done.display())),
                        Err(err) => status_done.set_text(&format!("Input apply failed: {err}")),
                    }
                },
            );
        });
        page.append(&apply_btn);
        stack.add_named(&page, Some("input"));
    }

    // 5. Network / VPN / Bluetooth page
    {
        let (page, _) = make_page_box("Network, VPN & Bluetooth", &summaries[4].summary);
        let bt_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let bt_label = gtk4::Label::new(Some("Bluetooth Power"));
        bt_label.set_xalign(0.0);
        let bt_switch = gtk4::Switch::new();
        bt_switch.set_active(
            snapshot
                .network
                .as_ref()
                .map(|n| n.bluetooth_powered)
                .unwrap_or(false),
        );
        let bt_guard = Rc::new(Cell::new(false));
        let backend_bt = Arc::clone(backend);
        let status_bt = status_label.clone();
        bt_switch.connect_state_set(move |switch, active| {
            if bt_guard.get() {
                return glib::Propagation::Stop;
            }
            switch.set_sensitive(false);
            let switch_done = switch.clone();
            let guard_done = Rc::clone(&bt_guard);
            let backend_job = Arc::clone(&backend_bt);
            let status_done = status_bt.clone();
            spawn_backend_task(
                move || backend_job.set_bluetooth_power(active),
                move |res| {
                    switch_done.set_sensitive(true);
                    match res {
                        Ok(()) => {
                            switch_done.set_state(active);
                            status_done.set_text(&format!(
                                "Bluetooth power -> {}",
                                if active { "on" } else { "off" }
                            ));
                        }
                        Err(err) => {
                            guard_done.set(true);
                            switch_done.set_active(!active);
                            switch_done.set_state(!active);
                            guard_done.set(false);
                            status_done.set_text(&format!("Bluetooth update failed: {err}"));
                        }
                    }
                },
            );
            glib::Propagation::Stop
        });
        bt_row.append(&bt_label);
        bt_row.append(&bt_switch);
        page.append(&bt_row);
        stack.add_named(&page, Some("network"));
    }

    // 6. Sharing / SMB / Firewall page (explicit confirmation required before apply)
    {
        let (page, _) = make_page_box("Sharing, SMB & Firewall", &summaries[5].summary);
        let mdns_row = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        let mdns_label = gtk4::Label::new(Some("mDNS Discovery (systemd-resolved)"));
        mdns_label.set_xalign(0.0);
        let mdns_switch = gtk4::Switch::new();
        mdns_switch.set_active(
            snapshot
                .sharing
                .as_ref()
                .map(|s| s.mdns_active)
                .unwrap_or(false),
        );
        let mdns_guard = Rc::new(Cell::new(false));
        let backend_mdns = Arc::clone(backend);
        let status_mdns = status_label.clone();
        mdns_switch.connect_state_set(move |switch, active| {
            if mdns_guard.get() {
                return glib::Propagation::Stop;
            }
            switch.set_sensitive(false);
            let switch_done = switch.clone();
            let guard_done = Rc::clone(&mdns_guard);
            let backend_job = Arc::clone(&backend_mdns);
            let status_done = status_mdns.clone();
            spawn_backend_task(
                move || backend_job.set_sharing_mdns(active),
                move |res| {
                    switch_done.set_sensitive(true);
                    match res {
                        Ok(()) => {
                            switch_done.set_state(active);
                            status_done.set_text(&format!(
                                "Sharing mDNS -> {}",
                                if active { "on" } else { "off" }
                            ));
                        }
                        Err(err) => {
                            guard_done.set(true);
                            switch_done.set_active(!active);
                            switch_done.set_state(!active);
                            guard_done.set(false);
                            status_done.set_text(&format!("mDNS update failed: {err}"));
                        }
                    }
                },
            );
            glib::Propagation::Stop
        });
        mdns_row.append(&mdns_label);
        mdns_row.append(&mdns_switch);
        page.append(&mdns_row);

        let confirm_check = gtk4::CheckButton::with_label(
            "Confirm applying sharing firewall rules (ufw via Polkit)",
        );
        let apply_fw_btn = gtk4::Button::with_label("Apply Firewall Rules");
        apply_fw_btn.set_sensitive(false);

        let btn_for_check = apply_fw_btn.clone();
        confirm_check.connect_toggled(move |check| {
            btn_for_check.set_sensitive(check.is_active());
        });

        let backend_fw = Arc::clone(backend);
        let status_fw = status_label.clone();
        let sharing_cfg = config_dir.join("sharing.toml");
        let check_for_apply = confirm_check.clone();
        apply_fw_btn.connect_clicked(move |btn| {
            if !check_for_apply.is_active() {
                status_fw.set_text("Firewall apply requires explicit confirmation");
                return;
            }
            btn.set_sensitive(false);
            let btn_done = btn.clone();
            let check_done = check_for_apply.clone();
            let backend_job = Arc::clone(&backend_fw);
            let cfg_job = sharing_cfg.clone();
            let status_done = status_fw.clone();
            spawn_backend_task(
                move || backend_job.apply_sharing_firewall(&cfg_job, true),
                move |res| match res {
                    Ok(()) => {
                        check_done.set_active(false);
                        btn_done.set_sensitive(false);
                        status_done.set_text("Applied sharing firewall rules");
                    }
                    Err(err) => {
                        btn_done.set_sensitive(check_done.is_active());
                        status_done.set_text(&format!("Firewall apply failed: {err}"));
                    }
                },
            );
        });

        page.append(&confirm_check);
        page.append(&apply_fw_btn);
        stack.add_named(&page, Some("sharing"));
    }

    // 7. Slots page
    {
        let (page, _) = make_page_box("Swappable Slots", &summaries[6].summary);
        let list_box = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
        for (id, spec) in &snapshot.slots.slots {
            let cmd = if spec.args.is_empty() {
                spec.command.clone()
            } else {
                format!("{} {}", spec.command, spec.args.join(" "))
            };
            let item = gtk4::Label::new(Some(&format!("{id} -> {cmd}")));
            item.set_xalign(0.0);
            list_box.append(&item);
        }
        let scroller = gtk4::ScrolledWindow::builder()
            .vexpand(true)
            .hexpand(true)
            .child(&list_box)
            .build();
        page.append(&scroller);
        stack.add_named(&page, Some("slots"));
    }
}

/// Launches the zero-animation GTK 4 settings application (`sway-settings` port).
#[cfg(feature = "gtk4-ui")]
pub fn run_gui(
    backend: Arc<dyn ControlBackend + Send + Sync>,
    config_dir: PathBuf,
) -> Result<(), ControlError> {
    use gtk4::gdk;
    use gtk4::glib;
    use gtk4::prelude::*;

    const SIDEBAR_PAGES: [(&str, &str); 7] = [
        ("display", "Display"),
        ("audio", "Audio"),
        ("power", "Power"),
        ("input", "Input"),
        ("network", "Network"),
        ("sharing", "Sharing"),
        ("slots", "Slots"),
    ];

    let app = gtk4::Application::builder()
        .application_id(GUI_APP_ID)
        .build();

    app.connect_activate(move |app| {
        if let Some(settings) = gtk4::Settings::default() {
            settings.set_gtk_enable_animations(false);
        }

        let provider = gtk4::CssProvider::new();
        provider.load_from_data(SETTINGS_CSS);
        if let Some(display) = gdk::Display::default() {
            gtk4::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let window = gtk4::ApplicationWindow::builder()
            .application(app)
            .title("Tycho Control")
            .default_width(MIN_WINDOW_WIDTH_PX)
            .default_height(MIN_WINDOW_HEIGHT_PX)
            .build();
        window.set_size_request(MIN_WINDOW_WIDTH_PX, MIN_WINDOW_HEIGHT_PX);

        let outer = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
        let main_split = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
        main_split.set_vexpand(true);

        let sidebar = gtk4::ListBox::new();
        sidebar.add_css_class("tycho-sidebar");
        sidebar.set_selection_mode(gtk4::SelectionMode::Single);
        sidebar.set_size_request(180, -1);

        let stack = gtk4::Stack::new();
        stack.set_transition_type(gtk4::StackTransitionType::None);
        stack.set_transition_duration(0);
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        let status_label = gtk4::Label::new(Some("Loading settings..."));
        status_label.set_xalign(0.0);
        status_label.add_css_class("tycho-status-bar");

        // Build sidebar rows immediately so navigation chrome renders without blocking
        for (page_id, page_title) in SIDEBAR_PAGES {
            let row_label = gtk4::Label::new(Some(page_title));
            row_label.set_xalign(0.0);
            let row = gtk4::ListBoxRow::new();
            row.set_widget_name(page_id);
            row.set_child(Some(&row_label));
            sidebar.append(&row);
        }

        // Wire sidebar selection to stack page
        let stack_for_sidebar = stack.clone();
        sidebar.connect_row_selected(move |_, row| {
            if let Some(row) = row {
                let page_id = row.widget_name();
                if stack_for_sidebar.child_by_name(page_id.as_str()).is_some() {
                    stack_for_sidebar.set_visible_child_name(page_id.as_str());
                }
            }
        });
        if let Some(first_row) = sidebar.row_at_index(0) {
            sidebar.select_row(Some(&first_row));
        }

        main_split.append(&sidebar);
        main_split.append(&gtk4::Separator::new(gtk4::Orientation::Vertical));
        main_split.append(&stack);

        outer.append(&main_split);
        outer.append(&status_label);
        window.set_child(Some(&outer));

        // Escape closes window cleanly
        let key_controller = gtk4::EventControllerKey::new();
        let win_weak = window.downgrade();
        key_controller.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(win) = win_weak.upgrade() {
                    win.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key_controller);

        window.present();

        // Load initial snapshot off the GTK 4 main thread and populate pages on completion
        let backend_init = Arc::clone(&backend);
        let backend_pages = Arc::clone(&backend);
        let config_dir_init = config_dir.clone();
        let config_dir_pages = config_dir.clone();
        let stack_init = stack.clone();
        let sidebar_init = sidebar.clone();
        let status_init = status_label.clone();
        spawn_backend_task(
            move || backend_init.snapshot(&config_dir_init),
            move |snapshot| {
                populate_settings_stack(
                    &stack_init,
                    &status_init,
                    &backend_pages,
                    &config_dir_pages,
                    &snapshot,
                );
                if let Some(row) = sidebar_init.selected_row() {
                    let page_id = row.widget_name();
                    stack_init.set_visible_child_name(page_id.as_str());
                } else {
                    stack_init.set_visible_child_name("display");
                }
                status_init.set_text("Ready");
            },
        );
    });

    let exit = app.run_with_args::<&str>(&[]);
    check_gtk_exit_code(exit.value())
}

/// Fallback when compiled without the `gtk4-ui` feature.
#[cfg(not(feature = "gtk4-ui"))]
pub fn run_gui(
    _backend: Arc<dyn ControlBackend + Send + Sync>,
    _config_dir: PathBuf,
) -> Result<(), ControlError> {
    Err(ControlError::Validation(
        "gtk4-ui feature is not enabled in this build".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{
        AudioStatusView, DisplayOutputView, NetworkSummaryView, PowerProfileView,
        SharingSummaryView, VpnProfilesView,
    };
    use crate::slots::SlotRegistry;
    use crate::CONTROL_CONTRACT_VERSION;

    #[test]
    fn gui_page_summaries_and_zero_animation_css() {
        // Verify zero-animation CSS directives
        assert!(SETTINGS_CSS.contains("transition: none;"));
        assert!(SETTINGS_CSS.contains("animation: none;"));
        assert_eq!(GUI_APP_ID, "org.tycho.Control");
        const { assert!(MIN_WINDOW_WIDTH_PX >= 720) };
        const { assert!(MIN_WINDOW_HEIGHT_PX >= 480) };

        // Populated snapshot
        let populated = ControlSnapshot {
            version: CONTROL_CONTRACT_VERSION,
            outputs: vec![DisplayOutputView {
                name: "DP-1".to_string(),
                width: 2560,
                height: 1440,
                vrr_mode: "fullscreen-only".to_string(),
                vrr_support: "supported".to_string(),
                vrr_enabled: true,
                allow_tearing: true,
                tearing_supported: true,
                tearing_active: false,
            }],
            audio: Some(AudioStatusView {
                volume_pct: 75,
                muted: false,
                node_name: Some("alsa_output.main".to_string()),
                node_description: Some("Speakers".to_string()),
            }),
            power_profile: Some(PowerProfileView {
                active: "performance".to_string(),
                available: vec![
                    "performance".to_string(),
                    "balanced".to_string(),
                    "power-saver".to_string(),
                ],
                backend: "sysfs".to_string(),
            }),
            network: Some(NetworkSummaryView {
                active_ssid: Some("TychoLAN".to_string()),
                link_count: 2,
                bluetooth_powered: true,
                bluetooth_tui: "bluetui".to_string(),
            }),
            vpn_profiles: Some(VpnProfilesView {
                wireguard: vec!["wg0".to_string()],
                openvpn: vec!["office".to_string()],
            }),
            sharing: Some(SharingSummaryView {
                mdns_active: true,
                wsdd_active: true,
                remote_desktop_slot: "wayvnc".to_string(),
                remote_desktop_active: false,
                ssh_active: true,
                smb_active: false,
            }),
            slots: SlotRegistry::default(),
            warnings: Vec::new(),
        };

        let pages = build_gui_page_summaries(&populated);
        let ids: Vec<&str> = pages.iter().map(|p| p.id).collect();
        assert_eq!(ids, GUI_PAGE_IDS);
        assert!(pages[0].summary.contains("DP-1"));
        assert!(pages[0].summary.contains("fullscreen-only"));
        assert!(pages[1].summary.contains("75%"));
        assert!(pages[1].summary.contains("Speakers"));
        assert!(pages[2].summary.contains("performance"));
        assert!(pages[3].summary.contains("input.conf"));
        assert!(pages[4].summary.contains("TychoLAN"));
        assert!(pages[4].summary.contains("wg0"));
        assert!(pages[5].summary.contains("wayvnc"));
        assert!(pages[6].summary.contains("slots"));

        // Degraded snapshot (all optional subsystems offline)
        let degraded = ControlSnapshot {
            version: CONTROL_CONTRACT_VERSION,
            outputs: Vec::new(),
            audio: None,
            power_profile: None,
            network: None,
            vpn_profiles: None,
            sharing: None,
            slots: SlotRegistry {
                version: CONTROL_CONTRACT_VERSION,
                slots: std::collections::BTreeMap::new(),
            },
            warnings: vec!["all offline".to_string()],
        };

        let degraded_pages = build_gui_page_summaries(&degraded);
        let degraded_ids: Vec<&str> = degraded_pages.iter().map(|p| p.id).collect();
        assert_eq!(degraded_ids, GUI_PAGE_IDS);
        assert!(degraded_pages[0].summary.contains("Unavailable"));
        assert!(degraded_pages[1].summary.contains("Unavailable"));
        assert!(degraded_pages[2].summary.contains("Unavailable"));
        assert!(degraded_pages[3].summary.contains("input.conf"));
        assert!(degraded_pages[4].summary.contains("Unavailable"));
        assert!(degraded_pages[5].summary.contains("Unavailable"));
        assert!(degraded_pages[6].summary.contains("Unavailable"));
    }

    #[test]
    fn gui_formatters_and_exit_code_propagation() {
        // Output row label updates VRR mode and Tearing state together
        assert_eq!(
            format_output_row_label("DP-1", 2560, 1440, "fullscreen-only", true),
            "DP-1 (2560x1440) — VRR: fullscreen-only, Tearing: on"
        );
        assert_eq!(
            format_output_row_label("DP-1", 2560, 1440, "off", false),
            "DP-1 (2560x1440) — VRR: off, Tearing: off"
        );

        // Audio summary preserves sink description -> node_name -> default-sink
        let audio_desc = AudioStatusView {
            volume_pct: 65,
            muted: false,
            node_name: Some("alsa_output.main".to_string()),
            node_description: Some("Headset DAC".to_string()),
        };
        assert_eq!(
            format_audio_summary(&audio_desc),
            "65% (unmuted) — Headset DAC"
        );

        let audio_node = AudioStatusView {
            volume_pct: 30,
            muted: true,
            node_name: Some("alsa_output.main".to_string()),
            node_description: None,
        };
        assert_eq!(
            format_audio_summary(&audio_node),
            "30% (muted) — alsa_output.main"
        );

        let audio_default = AudioStatusView {
            volume_pct: 50,
            muted: false,
            node_name: None,
            node_description: None,
        };
        assert_eq!(
            format_audio_summary(&audio_default),
            "50% (unmuted) — default-sink"
        );

        // Power summary preserves Available profiles list and "none" fallback
        let power_full = PowerProfileView {
            active: "performance".to_string(),
            available: vec![
                "performance".to_string(),
                "balanced".to_string(),
                "power-saver".to_string(),
            ],
            backend: "sysfs".to_string(),
        };
        assert_eq!(
            format_power_summary(&power_full),
            "Active: performance | Available: performance, balanced, power-saver (backend: sysfs)"
        );

        let power_empty = PowerProfileView {
            active: "balanced".to_string(),
            available: Vec::new(),
            backend: "mock".to_string(),
        };
        assert_eq!(
            format_power_summary(&power_empty),
            "Active: balanced | Available: none (backend: mock)"
        );

        // GTK exit code propagation
        assert!(check_gtk_exit_code(0).is_ok());
        let err = check_gtk_exit_code(1).expect_err("non-zero GTK exit code must return Err");
        match err {
            ControlError::Ipc(msg) => {
                assert!(
                    msg.contains("1"),
                    "expected exit code in IPC error message, got: {msg}"
                );
            }
            other => panic!("expected ControlError::Ipc, got: {other:?}"),
        }
    }
}
