# Tycho Files (TUI File Manager) (`tycho-files`)

## Scope
Custom stripped Yazi-inspired pure-Rust TUI file manager (`tycho-files` in `components/tycho-files`, D10, D11) built on `ratatui` with async directory indexing, Miller columns, bulk file operations, `udisks2` mount browsing, and Kitty Graphics Protocol image previews. Drops Lua plugins, DDS, and non-Linux shims; fills the replaceable `tycho-control` `file_manager` slot.

## Connections
- **Contained by:** `desktop`
- **Depends on:** `removable-media` (`udisks2-mounts`)
- **Configured by:** `tycho-control` (`slot-contract`)
