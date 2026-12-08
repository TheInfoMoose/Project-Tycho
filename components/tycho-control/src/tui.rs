use std::io::{self, Stdout};
use std::path::Path;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Tabs};
use ratatui::{Frame, Terminal};

use crate::bridge::{ControlBackend, ControlSnapshot};
use crate::ControlError;

/// Canonical settings pages exposed by the `ratatui` Control Deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Display,
    Audio,
    Power,
    Input,
    Network,
    Sharing,
    Slots,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 7] = [
        Self::Display,
        Self::Audio,
        Self::Power,
        Self::Input,
        Self::Network,
        Self::Sharing,
        Self::Slots,
    ];

    pub fn title(&self) -> &'static str {
        match self {
            Self::Display => "Display",
            Self::Audio => "Audio",
            Self::Power => "Power",
            Self::Input => "Input",
            Self::Network => "Network",
            Self::Sharing => "Sharing",
            Self::Slots => "Slots",
        }
    }

    fn compact_title(&self) -> &'static str {
        match self {
            Self::Display => "Dsp",
            Self::Audio => "Aud",
            Self::Power => "Pwr",
            Self::Input => "Inp",
            Self::Network => "Net",
            Self::Sharing => "Shr",
            Self::Slots => "Slt",
        }
    }

    pub fn index(&self) -> usize {
        match self {
            Self::Display => 0,
            Self::Audio => 1,
            Self::Power => 2,
            Self::Input => 3,
            Self::Network => 4,
            Self::Sharing => 5,
            Self::Slots => 6,
        }
    }

    pub fn next(&self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(&self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

/// Interactive state for the `ratatui` Control Deck.
#[derive(Debug, Clone)]
pub struct ControlDeckApp {
    pub active_tab: SettingsTab,
    pub selected_row: usize,
    pub snapshot: ControlSnapshot,
    pub status_message: String,
    pub pending_firewall_confirm: bool,
    pub should_quit: bool,
}

impl ControlDeckApp {
    pub fn new(snapshot: ControlSnapshot) -> Self {
        Self {
            active_tab: SettingsTab::Display,
            selected_row: 0,
            snapshot,
            status_message: "Ready".to_string(),
            pending_firewall_confirm: false,
            should_quit: false,
        }
    }

    fn switch_tab(&mut self, tab: SettingsTab) {
        self.active_tab = tab;
        self.selected_row = 0;
        if self.pending_firewall_confirm {
            self.pending_firewall_confirm = false;
            self.status_message = "Firewall apply cancelled".to_string();
        }
    }

    fn item_count(&self) -> usize {
        match self.active_tab {
            SettingsTab::Display => {
                if self.snapshot.outputs.is_empty() {
                    1
                } else {
                    self.snapshot.outputs.len() * 2
                }
            }
            SettingsTab::Audio => 2,
            SettingsTab::Power => {
                if self.snapshot.power_profile.is_none() {
                    1
                } else {
                    self.available_power_profiles().len().max(1)
                }
            }
            SettingsTab::Input => 2,
            SettingsTab::Network => 4,
            SettingsTab::Sharing => 4,
            SettingsTab::Slots => self.snapshot.slots.slots.len().max(1),
        }
    }

    fn clamp_selected_row(&mut self) {
        let count = self.item_count();
        if count == 0 {
            self.selected_row = 0;
        } else if self.selected_row >= count {
            self.selected_row = count - 1;
        }
    }

    fn available_power_profiles(&self) -> Vec<String> {
        if let Some(power) = &self.snapshot.power_profile {
            if !power.available.is_empty() {
                return power.available.clone();
            }
        }
        vec![
            "performance".to_string(),
            "balanced".to_string(),
            "power-saver".to_string(),
        ]
    }

    fn next_vrr_mode(current: &str) -> &'static str {
        match current {
            "off" => "on",
            "on" => "fullscreen-only",
            _ => "off",
        }
    }

    fn next_power_profile(&self) -> String {
        let profiles = self.available_power_profiles();
        let current = self
            .snapshot
            .power_profile
            .as_ref()
            .map(|p| p.active.as_str())
            .unwrap_or("balanced");
        let idx = profiles.iter().position(|p| p == current).unwrap_or(0);
        profiles[(idx + 1) % profiles.len()].clone()
    }

    fn execute_selected_action(&mut self, backend: &dyn ControlBackend, config_dir: &Path) {
        match self.active_tab {
            SettingsTab::Display => {
                if self.snapshot.outputs.is_empty() {
                    self.status_message = "No display outputs available".to_string();
                    return;
                }
                let output_idx = self.selected_row / 2;
                let is_tearing = self.selected_row % 2 == 1;
                let Some(output) = self.snapshot.outputs.get(output_idx).cloned() else {
                    self.status_message = "Selected display output unavailable".to_string();
                    return;
                };
                if !is_tearing {
                    let next_mode = Self::next_vrr_mode(&output.vrr_mode);
                    match backend.set_output_vrr(Some(&output.name), next_mode) {
                        Ok(()) => {
                            if let Some(out) = self.snapshot.outputs.get_mut(output_idx) {
                                out.vrr_mode = next_mode.to_string();
                                out.vrr_enabled = next_mode != "off";
                            }
                            self.status_message =
                                format!("Set VRR on {} -> {}", output.name, next_mode);
                        }
                        Err(err) => {
                            self.status_message = format!("VRR update failed: {err}");
                        }
                    }
                } else {
                    let next_tearing = !output.allow_tearing;
                    match backend.set_output_tearing(Some(&output.name), next_tearing) {
                        Ok(()) => {
                            if let Some(out) = self.snapshot.outputs.get_mut(output_idx) {
                                out.allow_tearing = next_tearing;
                            }
                            self.status_message = format!(
                                "Set tearing on {} -> {}",
                                output.name,
                                if next_tearing { "on" } else { "off" }
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("Tearing update failed: {err}");
                        }
                    }
                }
            }
            SettingsTab::Audio => {
                if self.selected_row == 0 {
                    match backend.toggle_audio_mute() {
                        Ok(view) => {
                            let state = if view.muted { "muted" } else { "unmuted" };
                            self.status_message = format!("Audio {} ({}%)", state, view.volume_pct);
                            self.snapshot.audio = Some(view);
                        }
                        Err(err) => {
                            self.status_message = format!("Audio mute toggle failed: {err}");
                        }
                    }
                } else {
                    self.status_message =
                        "Select row 0 (Volume) to toggle mute, or use +/- to adjust volume"
                            .to_string();
                }
            }
            SettingsTab::Power => {
                let target = if self.snapshot.power_profile.is_some() {
                    self.available_power_profiles()
                        .get(self.selected_row)
                        .cloned()
                        .unwrap_or_else(|| self.next_power_profile())
                } else {
                    self.next_power_profile()
                };
                match backend.set_power_profile(&target) {
                    Ok(view) => {
                        self.status_message = format!("Power profile -> {}", view.active);
                        self.snapshot.power_profile = Some(view);
                        self.clamp_selected_row();
                    }
                    Err(err) => {
                        self.status_message = format!("Power profile update failed: {err}");
                    }
                }
            }
            SettingsTab::Input => {
                if self.selected_row == 0 {
                    let input_path = config_dir.join("input.conf");
                    match backend.apply_input_config(&input_path) {
                        Ok(()) => {
                            self.status_message =
                                format!("Applied input config {}", input_path.display());
                        }
                        Err(err) => {
                            self.status_message = format!("Input apply failed: {err}");
                        }
                    }
                } else {
                    self.status_message =
                        "Select row 0 to apply declarative input.conf".to_string();
                }
            }
            SettingsTab::Network => {
                if self.selected_row == 0 {
                    let next_powered = self
                        .snapshot
                        .network
                        .as_ref()
                        .map(|n| !n.bluetooth_powered)
                        .unwrap_or(true);
                    match backend.set_bluetooth_power(next_powered) {
                        Ok(()) => {
                            if let Some(net) = self.snapshot.network.as_mut() {
                                net.bluetooth_powered = next_powered;
                            }
                            self.status_message = format!(
                                "Bluetooth power -> {}",
                                if next_powered { "on" } else { "off" }
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("Bluetooth toggle failed: {err}");
                        }
                    }
                } else {
                    self.status_message =
                        "Select row 0 (Bluetooth) to toggle Bluetooth power".to_string();
                }
            }
            SettingsTab::Sharing => match self.selected_row {
                0 => {
                    let next_mdns = self
                        .snapshot
                        .sharing
                        .as_ref()
                        .map(|s| !s.mdns_active)
                        .unwrap_or(true);
                    match backend.set_sharing_mdns(next_mdns) {
                        Ok(()) => {
                            if let Some(sharing) = self.snapshot.sharing.as_mut() {
                                sharing.mdns_active = next_mdns;
                            }
                            self.status_message =
                                format!("Sharing mDNS -> {}", if next_mdns { "on" } else { "off" });
                        }
                        Err(err) => {
                            self.status_message = format!("Sharing mDNS toggle failed: {err}");
                        }
                    }
                }
                1 => {
                    self.pending_firewall_confirm = true;
                    self.status_message =
                        "Confirm firewall apply? Press 'y' to apply or 'n'/Esc to cancel"
                            .to_string();
                }
                _ => {
                    self.status_message =
                        "Select row 0 (mDNS) or row 1 (Firewall apply) to act".to_string();
                }
            },
            SettingsTab::Slots => {
                if let Some((id, spec)) = self.snapshot.slots.slots.iter().nth(self.selected_row) {
                    self.status_message = format!("Slot {} -> {}", id, spec.command);
                } else {
                    self.status_message = "No slots configured".to_string();
                }
            }
        }
    }

    fn adjust_audio_volume(&mut self, delta: i16, backend: &dyn ControlBackend) {
        let current = self
            .snapshot
            .audio
            .as_ref()
            .map(|a| a.volume_pct)
            .unwrap_or(50);
        let next = if delta >= 0 {
            current.saturating_add(delta as u16).min(150)
        } else {
            current.saturating_sub(delta.unsigned_abs())
        };
        match backend.set_audio_volume(next) {
            Ok(view) => {
                self.status_message = format!("Audio volume -> {}%", view.volume_pct);
                self.snapshot.audio = Some(view);
            }
            Err(err) => {
                self.status_message = format!("Volume update failed: {err}");
            }
        }
    }

    /// Processes a single keyboard event and dispatches backend mutations.
    pub fn handle_key(&mut self, key: KeyEvent, backend: &dyn ControlBackend, config_dir: &Path) {
        if key.kind == KeyEventKind::Release {
            return;
        }

        if self.pending_firewall_confirm {
            match key.code {
                KeyCode::Char('y' | 'Y') => {
                    self.pending_firewall_confirm = false;
                    let sharing_cfg = config_dir.join("sharing.toml");
                    match backend.apply_sharing_firewall(&sharing_cfg, true) {
                        Ok(()) => {
                            self.status_message = format!(
                                "Applied sharing firewall rules ({})",
                                sharing_cfg.display()
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("Firewall apply failed: {err}");
                        }
                    }
                    return;
                }
                KeyCode::Char('n' | 'N') | KeyCode::Esc => {
                    self.pending_firewall_confirm = false;
                    self.status_message = "Firewall apply cancelled".to_string();
                    return;
                }
                KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                    self.switch_tab(self.active_tab.next());
                    return;
                }
                KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                    self.switch_tab(self.active_tab.prev());
                    return;
                }
                KeyCode::Char(c @ '1'..='7') => {
                    let idx = (c as u8 - b'1') as usize;
                    self.switch_tab(SettingsTab::ALL[idx]);
                    return;
                }
                _ => {
                    self.status_message =
                        "Firewall confirmation armed: press 'y' to confirm or 'n'/Esc to cancel"
                            .to_string();
                    return;
                }
            }
        }

        match key.code {
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                self.switch_tab(self.active_tab.next());
            }
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                self.switch_tab(self.active_tab.prev());
            }
            KeyCode::Char(c @ '1'..='7') => {
                let idx = (c as u8 - b'1') as usize;
                self.switch_tab(SettingsTab::ALL[idx]);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let max_row = self.item_count().saturating_sub(1);
                if self.selected_row < max_row {
                    self.selected_row += 1;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected_row = self.selected_row.saturating_sub(1);
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                self.execute_selected_action(backend, config_dir);
            }
            KeyCode::Char('+' | '=') if self.active_tab == SettingsTab::Audio => {
                self.adjust_audio_volume(5, backend);
            }
            KeyCode::Char('-') if self.active_tab == SettingsTab::Audio => {
                self.adjust_audio_volume(-5, backend);
            }
            KeyCode::Char('r') => {
                self.snapshot = backend.snapshot(config_dir);
                self.clamp_selected_row();
                self.status_message = "Refreshed snapshot".to_string();
            }
            KeyCode::Char('q') | KeyCode::Esc => {
                self.should_quit = true;
            }
            _ => {}
        }
    }
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let char_count = text.chars().count();
    if char_count <= max_chars {
        return text.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut out: String = text.chars().take(max_chars - 1).collect();
    out.push('…');
    out
}

fn active_page_rows(app: &ControlDeckApp, max_width: usize) -> Vec<String> {
    let mut rows = Vec::new();
    match app.active_tab {
        SettingsTab::Display => {
            if app.snapshot.outputs.is_empty() {
                rows.push("No display outputs detected (compositor offline)".to_string());
            } else {
                for out in &app.snapshot.outputs {
                    rows.push(format!(
                        "[VRR] {} {}x{} mode={} ({}) [Enter:cycle]",
                        out.name, out.width, out.height, out.vrr_mode, out.vrr_support
                    ));
                    rows.push(format!(
                        "[Tearing] {} allow={} active={} [Enter:toggle]",
                        out.name,
                        if out.allow_tearing { "on" } else { "off" },
                        if out.tearing_active { "yes" } else { "no" }
                    ));
                }
            }
        }
        SettingsTab::Audio => {
            if let Some(audio) = &app.snapshot.audio {
                let sink = audio
                    .node_description
                    .as_deref()
                    .or(audio.node_name.as_deref())
                    .unwrap_or("default-sink");
                rows.push(format!(
                    "Volume: {}% | Muted: {} [Enter:mute +/-:vol]",
                    audio.volume_pct,
                    if audio.muted { "yes" } else { "no" }
                ));
                rows.push(format!("Sink: {sink}"));
            } else {
                rows.push("Audio subsystem unavailable (tycho-audio-ctl offline)".to_string());
                rows.push("Press Enter to retry mute or +/- to set volume".to_string());
            }
        }
        SettingsTab::Power => {
            if let Some(power) = &app.snapshot.power_profile {
                let profiles = app.available_power_profiles();
                for profile in profiles {
                    let marker = if profile == power.active { "*" } else { " " };
                    rows.push(format!(
                        "[{marker}] {profile} (backend: {}) [Enter:select]",
                        power.backend
                    ));
                }
            } else {
                rows.push("Power profile service unavailable [Enter:cycle]".to_string());
            }
        }
        SettingsTab::Input => {
            rows.push("Apply declarative input.conf via tycho-input-apply [Enter]".to_string());
            rows.push(
                "Keyboard XKB layout, repeat rate, and libinput pointer settings".to_string(),
            );
        }
        SettingsTab::Network => {
            if let Some(net) = &app.snapshot.network {
                let ssid = net.active_ssid.as_deref().unwrap_or("disconnected");
                rows.push(format!(
                    "Bluetooth: {} (TUI: {}) [Enter:toggle]",
                    if net.bluetooth_powered { "on" } else { "off" },
                    net.bluetooth_tui
                ));
                rows.push(format!("Active SSID: {ssid} | Links: {}", net.link_count));
            } else {
                rows.push("Bluetooth: unavailable [Enter:toggle]".to_string());
                rows.push("Network summary unavailable (tycho-network-ctl offline)".to_string());
            }
            if let Some(vpn) = &app.snapshot.vpn_profiles {
                let wg = if vpn.wireguard.is_empty() {
                    "none".to_string()
                } else {
                    vpn.wireguard.join(", ")
                };
                let ovpn = if vpn.openvpn.is_empty() {
                    "none".to_string()
                } else {
                    vpn.openvpn.join(", ")
                };
                rows.push(format!("WireGuard: {wg}"));
                rows.push(format!("OpenVPN: {ovpn}"));
            } else {
                rows.push("WireGuard: unavailable".to_string());
                rows.push("OpenVPN: unavailable".to_string());
            }
        }
        SettingsTab::Sharing => {
            if let Some(sharing) = &app.snapshot.sharing {
                rows.push(format!(
                    "mDNS (systemd-resolved): {} [Enter:toggle]",
                    if sharing.mdns_active { "on" } else { "off" }
                ));
                if app.pending_firewall_confirm {
                    rows.push(
                        "CONFIRM FIREWALL APPLY? Press 'y' to apply or 'n'/Esc to cancel"
                            .to_string(),
                    );
                } else {
                    rows.push(
                        "Firewall (ufw): apply sharing rules [Enter:arm confirm]".to_string(),
                    );
                }
                rows.push(format!(
                    "WSDD: {} | SSH: {} | SMB: {}",
                    if sharing.wsdd_active { "on" } else { "off" },
                    if sharing.ssh_active { "on" } else { "off" },
                    if sharing.smb_active { "on" } else { "off" }
                ));
                rows.push(format!(
                    "Remote Desktop ({}): {}",
                    sharing.remote_desktop_slot,
                    if sharing.remote_desktop_active {
                        "on"
                    } else {
                        "off"
                    }
                ));
            } else {
                rows.push("mDNS: unavailable [Enter:toggle]".to_string());
                if app.pending_firewall_confirm {
                    rows.push(
                        "CONFIRM FIREWALL APPLY? Press 'y' to apply or 'n'/Esc to cancel"
                            .to_string(),
                    );
                } else {
                    rows.push(
                        "Firewall (ufw): apply sharing rules [Enter:arm confirm]".to_string(),
                    );
                }
                rows.push("WSDD / SSH / SMB: unavailable".to_string());
                rows.push("Remote Desktop: unavailable".to_string());
            }
        }
        SettingsTab::Slots => {
            if app.snapshot.slots.slots.is_empty() {
                rows.push("No slots configured".to_string());
            } else {
                for (id, spec) in &app.snapshot.slots.slots {
                    let cmd = if spec.args.is_empty() {
                        spec.command.clone()
                    } else {
                        format!("{} {}", spec.command, spec.args.join(" "))
                    };
                    rows.push(format!("{id} -> {cmd}"));
                }
            }
        }
    }

    rows.into_iter()
        .map(|row| truncate_text(&row, max_width))
        .collect()
}

fn render_tabs_bar(frame: &mut Frame, area: Rect, app: &ControlDeckApp) {
    let use_compact = area.width < 49;
    let titles: Vec<Line> = SettingsTab::ALL
        .iter()
        .map(|tab| {
            let label = if use_compact {
                tab.compact_title()
            } else {
                tab.title()
            };
            Line::from(Span::raw(label))
        })
        .collect();
    let mut tabs = Tabs::new(titles)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .title("Tycho Control Deck"),
        )
        .select(app.active_tab.index())
        .divider("|")
        .style(Style::default().fg(Color::Gray))
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        );
    if area.width < 63 {
        tabs = tabs.padding("", "");
    }
    frame.render_widget(tabs, area);
}

fn render_page_body(frame: &mut Frame, area: Rect, app: &ControlDeckApp) {
    let inner_width = usize::from(area.width.saturating_sub(4));
    let rows = active_page_rows(app, inner_width);
    let items: Vec<ListItem> = rows.into_iter().map(ListItem::new).collect();
    let mut list_state = ListState::default();
    if !items.is_empty() {
        list_state.select(Some(app.selected_row.min(items.len() - 1)));
    }

    let title = format!(" {} ", app.active_tab.title());
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title))
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    frame.render_stateful_widget(list, area, &mut list_state);
}

fn render_footer(frame: &mut Frame, area: Rect, app: &ControlDeckApp) {
    let inner_width = usize::from(area.width.saturating_sub(2));
    let footer_text = if app.pending_firewall_confirm {
        truncate_text(&app.status_message, inner_width)
    } else {
        let combined = format!(
            "{} | Tab/1-7:tabs j/k:nav Enter:act +/-:vol r:refresh q:quit",
            app.status_message
        );
        truncate_text(&combined, inner_width)
    };
    let footer = Paragraph::new(footer_text).block(Block::default().borders(Borders::ALL));
    frame.render_widget(footer, area);
}

/// Top-down container renderer for the `ratatui` Control Deck.
pub fn render_control_deck(frame: &mut Frame, app: &ControlDeckApp) {
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(0),
        Constraint::Length(3),
    ])
    .split(frame.area());

    render_tabs_bar(frame, chunks[0], app);
    render_page_body(frame, chunks[1], app);
    render_footer(frame, chunks[2], app);
}

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self, ControlError> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        if let Err(err) = execute!(stdout, EnterAlternateScreen) {
            let _ = disable_raw_mode();
            return Err(ControlError::Io(err));
        }
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let mut stdout = io::stdout();
        let _ = execute!(stdout, LeaveAlternateScreen);
    }
}

/// Launches the interactive `ratatui` Control Deck and restores terminal state unconditionally.
pub fn run_tui(backend: &dyn ControlBackend, config_dir: &Path) -> Result<(), ControlError> {
    let _guard = TerminalGuard::enter()?;
    let mut terminal: Terminal<CrosstermBackend<Stdout>> =
        Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut app = ControlDeckApp::new(backend.snapshot(config_dir));

    while !app.should_quit {
        terminal.draw(|frame| render_control_deck(frame, &app))?;
        if event::poll(Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                app.handle_key(key, backend, config_dir);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use crossterm::event::KeyModifiers;
    use ratatui::backend::TestBackend;

    use crate::bridge::{
        AudioStatusView, DisplayOutputView, NetworkSummaryView, PowerProfileView,
        SharingSummaryView, VpnProfilesView,
    };
    use crate::slots::{SlotCategory, SlotRegistry, SlotSpec};
    use crate::CONTROL_CONTRACT_VERSION;

    struct MockControlBackend {
        snapshot: RefCell<ControlSnapshot>,
        vrr_calls: RefCell<Vec<(Option<String>, String)>>,
        tearing_calls: RefCell<Vec<(Option<String>, bool)>>,
        volume_calls: RefCell<Vec<u16>>,
        mute_calls: RefCell<usize>,
        power_calls: RefCell<Vec<String>>,
        input_calls: RefCell<usize>,
        bt_calls: RefCell<Vec<bool>>,
        mdns_calls: RefCell<Vec<bool>>,
        firewall_calls: RefCell<Vec<bool>>,
        snapshot_calls: RefCell<usize>,
    }

    impl MockControlBackend {
        fn new(snapshot: ControlSnapshot) -> Self {
            Self {
                snapshot: RefCell::new(snapshot),
                vrr_calls: RefCell::new(Vec::new()),
                tearing_calls: RefCell::new(Vec::new()),
                volume_calls: RefCell::new(Vec::new()),
                mute_calls: RefCell::new(0),
                power_calls: RefCell::new(Vec::new()),
                input_calls: RefCell::new(0),
                bt_calls: RefCell::new(Vec::new()),
                mdns_calls: RefCell::new(Vec::new()),
                firewall_calls: RefCell::new(Vec::new()),
                snapshot_calls: RefCell::new(0),
            }
        }
    }

    impl ControlBackend for MockControlBackend {
        fn snapshot(&self, _config_dir: &Path) -> ControlSnapshot {
            *self.snapshot_calls.borrow_mut() += 1;
            self.snapshot.borrow().clone()
        }

        fn set_output_vrr(&self, output: Option<&str>, mode: &str) -> Result<(), ControlError> {
            self.vrr_calls
                .borrow_mut()
                .push((output.map(str::to_string), mode.to_string()));
            Ok(())
        }

        fn set_output_tearing(
            &self,
            output: Option<&str>,
            allow_tearing: bool,
        ) -> Result<(), ControlError> {
            self.tearing_calls
                .borrow_mut()
                .push((output.map(str::to_string), allow_tearing));
            Ok(())
        }

        fn set_audio_volume(&self, pct: u16) -> Result<AudioStatusView, ControlError> {
            self.volume_calls.borrow_mut().push(pct);
            let mut snap = self.snapshot.borrow_mut();
            let view = AudioStatusView {
                volume_pct: pct,
                muted: snap.audio.as_ref().map(|a| a.muted).unwrap_or(false),
                node_name: Some("alsa_output.test".to_string()),
                node_description: Some("Test Sink".to_string()),
            };
            snap.audio = Some(view.clone());
            Ok(view)
        }

        fn toggle_audio_mute(&self) -> Result<AudioStatusView, ControlError> {
            *self.mute_calls.borrow_mut() += 1;
            let mut snap = self.snapshot.borrow_mut();
            let current = snap.audio.clone().unwrap_or(AudioStatusView {
                volume_pct: 50,
                muted: false,
                node_name: None,
                node_description: None,
            });
            let next = AudioStatusView {
                muted: !current.muted,
                ..current
            };
            snap.audio = Some(next.clone());
            Ok(next)
        }

        fn set_power_profile(&self, profile: &str) -> Result<PowerProfileView, ControlError> {
            self.power_calls.borrow_mut().push(profile.to_string());
            let mut snap = self.snapshot.borrow_mut();
            let next = PowerProfileView {
                active: profile.to_string(),
                available: vec![
                    "performance".to_string(),
                    "balanced".to_string(),
                    "power-saver".to_string(),
                ],
                backend: "mock".to_string(),
            };
            snap.power_profile = Some(next.clone());
            Ok(next)
        }

        fn apply_input_config(&self, _config_path: &Path) -> Result<(), ControlError> {
            *self.input_calls.borrow_mut() += 1;
            Ok(())
        }

        fn set_bluetooth_power(&self, powered: bool) -> Result<(), ControlError> {
            self.bt_calls.borrow_mut().push(powered);
            Ok(())
        }

        fn import_vpn_file(
            &self,
            _kind: &str,
            _profile: &str,
            _path: &Path,
        ) -> Result<(), ControlError> {
            Ok(())
        }

        fn set_sharing_mdns(&self, enabled: bool) -> Result<(), ControlError> {
            self.mdns_calls.borrow_mut().push(enabled);
            Ok(())
        }

        fn set_sharing_service(&self, _unit: &str, _enable: bool) -> Result<(), ControlError> {
            Ok(())
        }

        fn plan_sharing_firewall(&self, _sharing_config: &Path) -> Result<String, ControlError> {
            Ok("ufw allow 5353/udp".to_string())
        }

        fn apply_sharing_firewall(
            &self,
            _sharing_config: &Path,
            confirmed: bool,
        ) -> Result<(), ControlError> {
            if !confirmed {
                return Err(ControlError::Validation(
                    "confirmation required".to_string(),
                ));
            }
            self.firewall_calls.borrow_mut().push(confirmed);
            Ok(())
        }
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn row_text(terminal: &Terminal<TestBackend>, y: u16) -> String {
        let buf = terminal.backend().buffer();
        let mut out = String::new();
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out
    }

    #[test]
    fn tui_renders_all_tabs_at_narrow_size_and_handles_long_text_and_keys() {
        let long_connector = format!("DP-1-{}", "X".repeat(90));
        let long_ssid = format!("TestOfficeWiFi-{}", "S".repeat(90));
        let long_cmd = format!("/usr/local/bin/custom-terminal-{}", "C".repeat(90));

        let mut slots = SlotRegistry::default();
        slots
            .set(SlotSpec {
                id: "terminal".to_string(),
                category: SlotCategory::App,
                command: long_cmd,
                args: vec!["--flag".to_string()],
                env: BTreeMap::new(),
                description: "Long command slot".to_string(),
            })
            .expect("set long slot");

        let snapshot = ControlSnapshot {
            version: CONTROL_CONTRACT_VERSION,
            outputs: vec![DisplayOutputView {
                name: long_connector.clone(),
                width: 3440,
                height: 1440,
                vrr_mode: "off".to_string(),
                vrr_support: "supported".to_string(),
                vrr_enabled: false,
                allow_tearing: false,
                tearing_supported: true,
                tearing_active: false,
            }],
            audio: Some(AudioStatusView {
                volume_pct: 60,
                muted: false,
                node_name: Some("alsa_output.gaming".to_string()),
                node_description: Some("Headset Output".to_string()),
            }),
            power_profile: Some(PowerProfileView {
                active: "balanced".to_string(),
                available: vec![
                    "performance".to_string(),
                    "balanced".to_string(),
                    "power-saver".to_string(),
                ],
                backend: "sysfs".to_string(),
            }),
            network: Some(NetworkSummaryView {
                active_ssid: Some(long_ssid),
                link_count: 2,
                bluetooth_powered: true,
                bluetooth_tui: "bluetui".to_string(),
            }),
            vpn_profiles: Some(VpnProfilesView {
                wireguard: vec!["wg-home".to_string()],
                openvpn: vec!["corp-ovpn".to_string()],
            }),
            sharing: Some(SharingSummaryView {
                mdns_active: true,
                wsdd_active: false,
                remote_desktop_slot: "wayvnc".to_string(),
                remote_desktop_active: false,
                ssh_active: true,
                smb_active: false,
            }),
            slots,
            warnings: Vec::new(),
        };

        let backend = MockControlBackend::new(snapshot.clone());
        let mut app = ControlDeckApp::new(snapshot);
        app.status_message = format!("Status: {}", "M".repeat(120));

        // Render every tab at narrow (60x18) and standard (80x24) terminal sizes
        for (width, height) in [(60, 18), (80, 24)] {
            for tab in SettingsTab::ALL {
                app.active_tab = tab;
                app.selected_row = 0;
                let mut terminal =
                    Terminal::new(TestBackend::new(width, height)).expect("create test terminal");
                terminal
                    .draw(|frame| render_control_deck(frame, &app))
                    .expect("render control deck");
                let rendered = buffer_text(&terminal);
                assert!(
                    rendered.contains("Tycho Control Deck"),
                    "missing header at {width}x{height} on {:?}",
                    tab
                );
                // Strictly inspect header row y = 1 inside chunks[0]
                let header_row = row_text(&terminal, 1);
                for expected_tab in SettingsTab::ALL {
                    assert!(
                        header_row.contains(expected_tab.title()),
                        "header row y=1 missing tab '{}' at {width}x{height}: {header_row:?}",
                        expected_tab.title()
                    );
                }
            }
        }

        // Render ultra-narrow (40x18): header row y = 1 must contain all 7 compact labels
        app.active_tab = SettingsTab::Display;
        app.selected_row = 0;
        let mut ultra_narrow =
            Terminal::new(TestBackend::new(40, 18)).expect("create ultra-narrow test terminal");
        ultra_narrow
            .draw(|frame| render_control_deck(frame, &app))
            .expect("render ultra-narrow control deck");
        let compact_header_row = row_text(&ultra_narrow, 1);
        for compact_label in ["Dsp", "Aud", "Pwr", "Inp", "Net", "Shr", "Slt"] {
            assert!(
                compact_header_row.contains(compact_label),
                "header row y=1 missing compact label '{compact_label}' at 40x18: {compact_header_row:?}"
            );
        }

        let cfg_dir = Path::new("/tmp/tycho-tui-test");
        app.active_tab = SettingsTab::Display;
        app.selected_row = 0;

        // Display tab: Enter cycles VRR from off -> on
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(
            backend.vrr_calls.borrow().as_slice(),
            &[(Some(long_connector.clone()), "on".to_string())]
        );

        // Display tab: Down selects tearing row, Enter toggles tearing
        app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(
            backend.tearing_calls.borrow().as_slice(),
            &[(Some(long_connector), true)]
        );

        // Tab -> Audio: Enter toggles mute, '+' increases volume by 5%
        app.handle_key(key(KeyCode::Tab), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Audio);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(*backend.mute_calls.borrow(), 1);
        app.handle_key(key(KeyCode::Char('+')), &backend, cfg_dir);
        assert_eq!(backend.volume_calls.borrow().as_slice(), &[65]);

        // Tab -> Power: Enter selects highlighted row 0 ("performance")
        app.handle_key(key(KeyCode::Tab), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Power);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(
            backend.power_calls.borrow().as_slice(),
            &["performance".to_string()]
        );

        // Direct jump '6' -> Sharing: test firewall confirmation guard ('n' cancels, 'y' confirms)
        app.handle_key(key(KeyCode::Char('6')), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Sharing);
        app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert!(app.pending_firewall_confirm);
        assert!(backend.firewall_calls.borrow().is_empty());

        app.handle_key(key(KeyCode::Char('n')), &backend, cfg_dir);
        assert!(!app.pending_firewall_confirm);
        assert!(backend.firewall_calls.borrow().is_empty());

        // Re-arm and confirm with 'y'
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert!(app.pending_firewall_confirm);
        app.handle_key(key(KeyCode::Char('y')), &backend, cfg_dir);
        assert!(!app.pending_firewall_confirm);
        assert_eq!(backend.firewall_calls.borrow().as_slice(), &[true]);

        // Refresh with 'r' and quit with 'q'
        app.handle_key(key(KeyCode::Char('r')), &backend, cfg_dir);
        assert_eq!(*backend.snapshot_calls.borrow(), 1);
        app.handle_key(key(KeyCode::Char('q')), &backend, cfg_dir);
        assert!(app.should_quit);
    }

    #[test]
    fn tui_row_scoped_dispatch_degraded_power_and_firewall_cancel_on_tab_switch() {
        let snapshot = ControlSnapshot {
            version: CONTROL_CONTRACT_VERSION,
            outputs: Vec::new(),
            audio: Some(AudioStatusView {
                volume_pct: 55,
                muted: false,
                node_name: Some("alsa_output.main".to_string()),
                node_description: Some("Main Speakers".to_string()),
            }),
            power_profile: Some(PowerProfileView {
                active: "balanced".to_string(),
                available: vec![
                    "performance".to_string(),
                    "balanced".to_string(),
                    "power-saver".to_string(),
                ],
                backend: "sysfs".to_string(),
            }),
            network: Some(NetworkSummaryView {
                active_ssid: Some("TestNet".to_string()),
                link_count: 1,
                bluetooth_powered: true,
                bluetooth_tui: "bluetui".to_string(),
            }),
            vpn_profiles: Some(VpnProfilesView {
                wireguard: vec!["wg0".to_string()],
                openvpn: vec!["corp".to_string()],
            }),
            sharing: Some(SharingSummaryView {
                mdns_active: true,
                wsdd_active: false,
                remote_desktop_slot: "wayvnc".to_string(),
                remote_desktop_active: false,
                ssh_active: true,
                smb_active: false,
            }),
            slots: SlotRegistry::default(),
            warnings: Vec::new(),
        };

        let cfg_dir = Path::new("/tmp/tycho-tui-row-test");
        let backend = MockControlBackend::new(snapshot.clone());
        let mut app = ControlDeckApp::new(snapshot);

        // Network tab: rows 1..=3 must perform zero Bluetooth mutations; row 0 toggles Bluetooth
        app.handle_key(key(KeyCode::Char('5')), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Network);
        for expected_row in 1..=3 {
            app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
            assert_eq!(app.selected_row, expected_row);
            app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
            assert!(
                backend.bt_calls.borrow().is_empty(),
                "Network row {expected_row} must not toggle Bluetooth"
            );
        }
        app.selected_row = 0;
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(backend.bt_calls.borrow().as_slice(), &[false]);

        // Audio tab: row 1 must perform zero mute mutations; row 0 toggles mute
        app.handle_key(key(KeyCode::Char('2')), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Audio);
        app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        assert_eq!(app.selected_row, 1);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(*backend.mute_calls.borrow(), 0);
        app.handle_key(key(KeyCode::Up), &backend, cfg_dir);
        assert_eq!(app.selected_row, 0);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(*backend.mute_calls.borrow(), 1);

        // Input tab: row 1 must perform zero input applies; row 0 applies input.conf
        app.handle_key(key(KeyCode::Char('4')), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Input);
        app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        assert_eq!(app.selected_row, 1);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(*backend.input_calls.borrow(), 0);
        app.handle_key(key(KeyCode::Up), &backend, cfg_dir);
        assert_eq!(app.selected_row, 0);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(*backend.input_calls.borrow(), 1);

        // Populated Power tab: Down to power-saver selects "power-saver", Up to performance selects "performance"
        app.handle_key(key(KeyCode::Char('3')), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Power);
        app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        assert_eq!(app.selected_row, 2);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        app.handle_key(key(KeyCode::Up), &backend, cfg_dir);
        app.handle_key(key(KeyCode::Up), &backend, cfg_dir);
        assert_eq!(app.selected_row, 0);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert_eq!(
            backend.power_calls.borrow().as_slice(),
            &["power-saver".to_string(), "performance".to_string()]
        );

        // Degraded Power tab (power_profile: None): item_count is 1 and selected_row clamps to 0
        let mut degraded_snapshot = app.snapshot.clone();
        degraded_snapshot.power_profile = None;
        let mut degraded_app = ControlDeckApp::new(degraded_snapshot);
        degraded_app.handle_key(key(KeyCode::Char('3')), &backend, cfg_dir);
        assert_eq!(degraded_app.active_tab, SettingsTab::Power);
        assert_eq!(degraded_app.item_count(), 1);
        degraded_app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        assert_eq!(degraded_app.selected_row, 0);

        // Sharing tab: arm firewall confirmation, then switch tabs -> clears confirm & updates footer
        app.handle_key(key(KeyCode::Char('6')), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Sharing);
        app.handle_key(key(KeyCode::Down), &backend, cfg_dir);
        app.handle_key(key(KeyCode::Enter), &backend, cfg_dir);
        assert!(app.pending_firewall_confirm);
        assert!(app.status_message.contains("Confirm firewall apply"));

        app.handle_key(key(KeyCode::Tab), &backend, cfg_dir);
        assert_eq!(app.active_tab, SettingsTab::Slots);
        assert!(!app.pending_firewall_confirm);
        assert!(!app.status_message.contains("Confirm firewall apply"));
        assert_eq!(app.status_message, "Firewall apply cancelled");

        let mut terminal =
            Terminal::new(TestBackend::new(80, 24)).expect("create footer check terminal");
        terminal
            .draw(|frame| render_control_deck(frame, &app))
            .expect("render after tab switch");
        let footer_row = row_text(&terminal, 22);
        assert!(
            footer_row.contains("Firewall apply cancelled"),
            "expected cancelled message in footer, got: {footer_row:?}"
        );
        assert!(
            !footer_row.contains("Confirm firewall apply"),
            "stale firewall confirmation lingered in footer: {footer_row:?}"
        );
    }
}
