# Project-Tycho Keyring & Secret Service (`keyring-secrets`)

Session-side `org.freedesktop.secrets` (`gnome-keyring` default or `oo7` slot) and `SSH_AUTH_SOCK` unlock/propagation integration for Project-Tycho, paired with `greeter`'s PAM unlock handoff and bound to `tycho-session.target`.

## Architecture & Lifecycle

1. **PAM / `greetd` Unlock Handoff:**
   - `components/greeter/pam/greetd` (installed to `/etc/pam.d/greetd`) already carries the optional `pam_gnome_keyring.so` authentication and session `auto_start` hooks so the login keyring is unlocked at login time.
   - `pam/tycho-keyring-handoff.conf` documents the matching PAM lines for fallback stacks (`/etc/pam.d/login`, `/etc/pam.d/swaylock`).
2. **Backend Slots (`gnome-keyring` vs `oo7`):**
   - `gnome-keyring` (default): `tycho-keyring-init` runs `gnome-keyring-daemon --start --components="$TYCHO_KEYRING_COMPONENTS"`, safely parses `SSH_AUTH_SOCK` and `GNOME_KEYRING_CONTROL` from stdout without `eval`, and falls back to `ssh-agent` under `$XDG_RUNTIME_DIR/$TYCHO_SSH_AGENT_SOCK_NAME` if `SSH_AUTH_SOCK` is unset and `TYCHO_SSH_AGENT_ENABLE=1`.
   - `oo7`: `tycho-keyring-init` invokes the configured `oo7-daemon` check/start hook (when executable) and ensures `SSH_AUTH_SOCK` is preserved or backed by fallback `ssh-agent` when `TYCHO_SSH_AGENT_ENABLE=1`.
3. **Environment Propagation (`SSH_AUTH_SOCK` & `GNOME_KEYRING_CONTROL`):**
   - Unless `--no-systemd` or `TYCHO_KEYRING_NO_SYSTEMD=1` is set, `tycho-keyring-init` exports resolved non-empty keys into both `systemd --user` (`systemctl --user import-environment ...`) and the D-Bus activation environment (`dbus-update-activation-environment --systemd ...`), matching `session-entry`'s propagation contract.

## Install Paths

| Repo Path | System Install Target |
|---|---|
| `config/keyring.conf` | `/etc/tycho/keyring.conf` (user override: `$XDG_CONFIG_HOME/tycho/keyring.conf` or `~/.config/tycho/keyring.conf`) |
| `pam/tycho-keyring-handoff.conf` | Reference lines for `/etc/pam.d/greetd` (already in `components/greeter/pam/greetd`), `/etc/pam.d/login`, `/etc/pam.d/swaylock` |
| `systemd/tycho-keyring.service` | `/usr/lib/systemd/user/tycho-keyring.service` |
| `bin/tycho-keyring-init` | `/usr/bin/tycho-keyring-init` |

## Usage

```bash
# Dry-run with current config (no daemons, sockets, or systemd/D-Bus calls)
tycho-keyring-init --dry-run

# Print resolved KEY=VALUE lines without calling systemctl/dbus-update-activation-environment
tycho-keyring-init --no-systemd --print-env
```

## Verification (`--self-test`)

Run the offline verifier (zero Python dependencies):

```bash
components/keyring-secrets/bin/tycho-keyring-verify.sh --self-test
```

This validates `keyring.conf`, `tycho-keyring.service`, PAM handoff alignment with `components/greeter/pam/greetd`, `bash -n` syntax, `--dry-run` for both `gnome-keyring` and `oo7`, exit `2` on invalid backend/flags, and mock end-to-end `SSH_AUTH_SOCK` + `GNOME_KEYRING_CONTROL` propagation.
