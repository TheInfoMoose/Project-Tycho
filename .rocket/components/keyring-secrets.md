# Keyring & Secret Service (`keyring-secrets`)

## Scope
Wayland session secret service (`org.freedesktop.secrets` via `gnome-keyring` or `oo7`) and `SSH_AUTH_SOCK` agent unlocked via PAM/`greetd` handoff for browsers, Wi-Fi, git, and GUI apps (`components/keyring-secrets`, D4, D10). Ships `bin/tycho-keyring-init`, `bin/tycho-keyring-verify.sh`, `config/keyring.conf`, `pam/tycho-keyring-handoff.conf`, and `systemd/tycho-keyring.service`.

## Connections
- **Contained by:** `desktop`
- **Unlocked by:** `greeter` (`pam-unlock`)
- **Used by:** `session-entry`
