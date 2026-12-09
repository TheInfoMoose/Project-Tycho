# Greeter (`greeter`)

## Scope
Decoupled pre-login greeter integrating `greetd` (Rust) and `ReGreet` (GTK 4) with PAM session and keyring handoff (`components/greeter`, D4, D6). Ships `config/greetd.toml`, `config/regreet.toml`, `pam/greetd`, `bin/tycho-greeter-session`, and `bin/tycho-greeter-verify.sh` over `greetd` IPC, PAM, and Wayland.

## Connections
- **Contained by:** `desktop`
- **Invokes:** `session-entry` (`pam-wayland-handoff`)
- **Feeds:** `keyring-secrets` (`pam-unlock`)
