<div align="center">

# obs-stats

**A terminal-native observability cockpit for OBS Studio.**

Watch CPU, frame pacing, encoder health, outputs, scenes and audio — live, from a terminal, over obs-websocket 5.x.

[![Latest release](https://img.shields.io/github/v/release/worxbend/obs-stats?style=for-the-badge&color=D97757&labelColor=1B1916&logo=github)](https://github.com/worxbend/obs-stats/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/worxbend/obs-stats/ci.yml?branch=main&style=for-the-badge&label=CI&labelColor=1B1916&color=87B37B)](https://github.com/worxbend/obs-stats/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-87B37B?style=for-the-badge&labelColor=1B1916)](LICENSE)
[![Built with Rust](https://img.shields.io/badge/Rust-2024-D97757?style=for-the-badge&logo=rust&labelColor=1B1916)](https://www.rust-lang.org)
[![Ratatui](https://img.shields.io/badge/TUI-ratatui-7BA9C7?style=for-the-badge&labelColor=1B1916)](https://ratatui.rs)
[![obs-websocket 5.x](https://img.shields.io/badge/obs--websocket-5.x-E0B44C?style=for-the-badge&labelColor=1B1916)](https://github.com/obsproject/obs-websocket)

[Install](#-install) · [Quick start](#-quick-start) · [Views](#-the-views) · [Keys](#-keys) · [Themes](#-themes) · [Config](#-configuration) · [Site](https://worxbend.github.io/obs-stats/) · [Tools map](https://obs.worxbend.com/)

<img src="docs/images/overview.svg" alt="obs-stats overview: system, video and health cards over live stream and recording panels and a bitrate chart" width="900">

</div>

---

## ✨ Why

OBS's own stats dock tells you *that* frames were dropped. It does not tell you **which pipeline dropped them**, whether it started five minutes ago, or whether the cause was your CPU, your encoder, or your uplink.

`obs-stats` separates the three, tracks them over time, and turns them into a verdict you can read from across the room.

|   |   |
|---|---|
| 📊 **Six focused dashboards** | Overview, frame pacing, outputs, scenes, audio meters, and an event log — one keypress apart. |
| 🩺 **A real verdict** | `HEALTHY` / `STRAINED` / `DROPPING`, derived from drop rates, congestion, frame budget and FPS against target — not a single number. |
| 🎯 **Three loss channels, kept apart** | Renderer skips (your GPU), encoder skips (your CPU/encoder), network drops (your uplink). Different causes, different fixes. |
| 🔔 **Alerts when it matters** | Frames actually being lost raise a dashboard banner *and* a Linux desktop notification — naming the cause, the count, and the fix. |
| ⏱️ **Per-stream counters** | Drops are measured from the moment the stream started, not since OBS launched — so yesterday's numbers don't hide today's problem. |
| 🎨 **Signature Grafana theme + built-in palettes** | A btop-style live picker that restyles the whole UI as you move, with `Enter` to keep and `Esc` to revert. |
| ⌨️ **AstroNvim-shaped keymap** | `space` leader with a which-key popup, `:` command line with completion, and a fuzzy palette — plus `gg`, `]b`, `Ctrl-d` where you would expect them. |
| 🔒 **Secret-safe by design** | The password comes from an environment variable and is never written to config, logs, or error messages. |
| 🤖 **Scriptable** | `obs-stats once` prints the same numbers as JSON with a stable schema and documented exit codes. |
| 🦀 **One static binary** | Pure Rust, ratatui + crossterm. No runtime, no daemon, no dependencies. |

> Screenshots on this page are rendered by the app itself — [`examples/screenshot.rs`](examples/screenshot.rs) draws real frames through ratatui's test backend and serialises the cell buffer to SVG, so the images cannot drift from the code. They use representative sample data.

---

## 📦 Install

### From a release

```sh
curl -fsSL https://raw.githubusercontent.com/worxbend/obs-stats/main/scripts/install.sh | sh
```

The script picks the right archive for your platform, verifies its SHA-256, and installs to `~/.local/bin`. Set `OBS_STATS_INSTALL_DIR` to install elsewhere.

Or grab a binary from the [releases page](https://github.com/worxbend/obs-stats/releases/latest) — Linux (x86-64, aarch64, musl), macOS (Intel, Apple Silicon), and Windows (x86-64).

### From source

```sh
cargo install --git https://github.com/worxbend/obs-stats
```

Requires Rust 1.88 or newer (2024 edition; ratatui 0.30 sets the floor).

---

## 🚀 Quick start

1. In OBS: **Tools → WebSocket Server Settings → Enable WebSocket server**. Note the port (4455 by default) and, under **Show Connect Info**, the password.

2. Export the password and run:

   ```sh
   export OBS_WEBSOCKET_PASSWORD='...'
   obs-stats
   ```

   If you turned authentication off in OBS, skip the export — `obs-stats` connects anonymously.

3. Press `space` for the which-key menu, `?` for the key reference, `:` for the command line, `q` to quit.

Watching OBS on another machine:

```sh
obs-stats --host 192.168.1.20 --port 4455
obs-stats --host obs.example.com --port 443 --tls   # wss://, through a TLS proxy
```

Writing a config so you don't repeat yourself:

```sh
obs-stats init          # writes ~/.config/obs-stats/config.yml
obs-stats config        # prints the effective settings
```

---

## 🖥️ The views

### Overview — `1`

The telemetry cockpit: four headline metrics, a retained-history throughput chart, rolling averages and peaks, a backpressure heat strip, and a health verdict with attitude. System, video, stream and recording cards keep the supporting detail close. Compact terminals fold the headlines into two columns without burying the values.

No samples means a connection-state screen, not pretend zero readings. Lost connections label retained telemetry `STALE`. Encoder type and configured target bitrate are not available from the current integration and are never guessed.

<img src="docs/images/overview.svg" alt="Overview dashboard" width="880">

### Performance — `2`

Frame pacing in detail: achieved FPS against the configured target, average render time against the frame budget, and the three loss channels reported separately.

<img src="docs/images/performance.svg" alt="Performance dashboard showing FPS and frame render time charts over frame accounting" width="880">

### Stream — `3`

Everything OBS reports about both outputs, with a bitrate chart and a congestion trend. Includes a "how much longer can I record?" estimate derived from the write rate and free disk space.

<img src="docs/images/stream.svg" alt="Stream dashboard with bitrate and congestion charts over stream and recording detail" width="880">

### Scenes — `4`

The scene list with the program and preview scenes tagged, plus the active profile and scene collection. Read-only: this is a monitor, not a control surface.

<img src="docs/images/scenes.svg" alt="Scenes dashboard listing scenes with PROGRAM and PREVIEW tags beside profiles and collections" width="880">

### Audio — `5`

Every audio-bearing input with its fader position and a live peak meter. Meters are drawn on a **dB scale**, so normal speech around −20 dBFS fills roughly two thirds of the bar instead of the ~10% a linear scale would show. The segment colour warns before you clip.

<img src="docs/images/audio.svg" alt="Audio dashboard with per-input dB meters and a scale legend" width="880">

### Log — `6`

Scene switches, output state changes, mute toggles and source changes, timestamped relative to when `obs-stats` started — so "how long before the drop did the scene change?" is a subtraction you don't have to do.

<img src="docs/images/log.svg" alt="Log view listing timestamped OBS events" width="880">

---

## 🔔 Alerts

Frames being lost is the thing you most need to know about and least likely to
be looking at the terminal for. So `obs-stats` raises a banner across every
view **and** sends a Linux desktop notification.

<img src="docs/images/alert.svg" alt="The dashboard with a red DROPPING FRAMES banner naming the count, the consequence and the remedy" width="880">

Alerts are about **rate**, not totals — a stream that dropped forty frames an
hour ago and none since is healthy. One fires when enough frames are lost
within a rolling window, with a threshold, a cooldown, and only while an output
is actually running.

| Alert | Cause | Severity |
|---|---|---|
| `DROPPING FRAMES` | Network could not deliver encoded frames | Critical |
| `RECONNECTING` | The stream dropped | Critical |
| `ENCODER LAG` | Encoder could not keep up | Warning |
| `RENDER LAG` | Renderer could not build frames in time | Warning |

Notifications speak D-Bus directly with a pure-Rust client — nothing to
install, nothing extra linked, and they are skipped automatically when there is
no session bus (a TTY, ssh, a container). Delivery runs on its own thread, so a
wedged notification daemon can never stall a frame.

```sh
obs-stats --no-notify     # keep the banner, skip the desktop
obs-stats --no-alerts     # turn the whole thing off

cargo run --example notification_check   # test your desktop's notifications
```

Full detail, including tuning: [docs/alerts.md](docs/alerts.md).

---

## ⌨️ Keys

The keymap is vim-shaped, laid out the way AstroNvim lays one out: `space` is the leader, `:` is a command line, and the usual motions work where a motion makes sense. Every key the app shipped with before still works.

### The leader

`space` opens a which-key popup listing what is reachable from here. Keep typing to go deeper, `Esc` to back out.

<img src="docs/images/whichkey.svg" alt="The which-key popup listing the leader menu over the dashboard" width="880">

| Sequence | Action |
|---|---|
| `space f f` | Fuzzy command palette |
| `space f t` / `space f v` | Palette, filtered to themes / views |
| `space b` | Views — next, previous, or pick one |
| `space u` | UI toggles — Unicode, icons, pause, theme |
| `space p` | Polling — faster, slower, refresh |
| `space t` · `space r` · `space q` | Theme picker · Refresh · Quit |

### The command line

`:` opens a command line over the status row. `Tab` completes the command and then its argument, `Enter` runs, `↑` walks the history.

<img src="docs/images/command.svg" alt="The command line completing a theme name from a popup above it" width="880">

```
:theme nord          :view audio          :poll 500
:colo dracula        :b log               :set poll 500
```

`:help` `:refresh` `:pause` `:unicode` `:icons` `:quit` round it out, with the vim aliases you would guess — `:q`, `:e`, `:colo`, `:b`. Anything wrong is reported in words: `no such theme: puce`.

### The palette

`space f f` fuzzy-finds over the same registry, plus a row per theme and per view. `ovw` finds `view overview`.

<img src="docs/images/palette.svg" alt="The fuzzy command palette listing themes matching a query" width="880">

### Motions and views

| Key | Action |
|---|---|
| `Tab` / `Shift-Tab`, `L` / `H`, `] b` / `[ b` | Next / previous view |
| `→` `←` or `l` `h` | Next / previous view |
| `1` … `6` | Jump straight to a view |
| `j` `k` or `↓` `↑` | Move the list cursor |
| `Ctrl-d` / `Ctrl-u` | Half a page down / up |
| `Ctrl-f` / `Ctrl-b`, `PgDn` / `PgUp` | A page down / up |
| `g g` / `G` | Jump to top / bottom |
| `r` · `p` · `+` / `-` | Refresh · Pause · Poll faster / slower |
| `t` or `F2` · `u` · `?` or `F1` | Theme picker · Unicode · Help |
| `q`, `Esc`, `Ctrl-C` | Quit |

Pausing freezes the metrics but **not** the connection state — a paused dashboard still tells you when OBS goes away.

### Mouse

Unless `--no-mouse`: scroll or click a row to move the cursor, drag to sweep through a list, drag the scrollbar to scrub. Click a tab to switch views; click the pause marker, the poll cadence, the theme name or the alert counter in the chrome to act on each. In an overlay, click a row to select and click again to apply — or click outside to dismiss.

Press `?` in the app for the full table, generated from the keymap itself.

<img src="docs/images/help.svg" alt="Help overlay listing views and key bindings" width="820">

---

## 🎨 Themes

Press `F2` or `t`. Moving the cursor restyles the entire UI live; `Enter` keeps it, `Esc` puts the old one back.

<img src="docs/images/themes.svg" alt="Theme picker with palette swatches previewing Dracula across the whole dashboard" width="880">

| id | name | | id | name |
|---|---|---|---|---|
| `grafana` | Grafana (default) | | | |
| `claude` | Claude | | `kanagawa` | Kanagawa |
| `obs` | OBS Studio | | `rose-pine` | Rosé Pine |
| `btop` | Btop | | `one-dark` | One Dark |
| `nord` | Nord | | `monokai` | Monokai |
| `dracula` | Dracula | | `ayu-dark` | Ayu Dark |
| `gruvbox` | Gruvbox Dark | | `github-dark` | GitHub Dark |
| `gruvbox-light` | Gruvbox Light | | `github-light` | GitHub Light |
| `solarized-dark` | Solarized Dark | | `synthwave` | Synthwave |
| `solarized-light` | Solarized Light | | `matrix` | Matrix |
| `tokyo-night` | Tokyo Night | | `high-contrast` | High Contrast |
| `catppuccin-mocha` | Catppuccin Mocha | | `mono` | Mono (TTY-safe) |
| `catppuccin-latte` | Catppuccin Latte | | `everforest` | Everforest |

Set one permanently with `ui.theme` in the config, or per-run with `--theme <id>`. `obs-stats themes` lists them all.

On a Linux virtual console or any terminal without a good Unicode font, use `--ascii` (or `ui.unicode: false`). Borders, bars, meters, markers, separators **and the charts** all switch to ASCII — ratatui's own `Chart` and `Sparkline` draw with braille and block elements and have no ASCII mode, so `obs-stats` renders those itself. Pair it with `mono`, which never paints a background of its own:

```sh
obs-stats --ascii --theme mono
```

---

## ⚙️ Configuration

`obs-stats init` writes a fully commented `~/.config/obs-stats/config.yml`. Every key is optional.

```yaml
connection:
  host: 127.0.0.1
  port: 4455
  tls: false                             # true dials wss:// (OBS behind a TLS proxy)
  client_certificate_file: ""            # PKCS#12 presented on wss://; empty presents none
  client_certificate_password_env: ""    # env name; empty means the PKCS#12 has no password
  relay_fingerprints: []                 # sha256:<64 hex>; empty keeps the system trust store
  password_env: OBS_WEBSOCKET_PASSWORD   # the *name* of the variable, never the password
  connect_timeout_ms: 3000

ui:
  theme: grafana
  poll_interval_ms: 1000    # hot metrics; scenes/inputs refresh at 1/10 this rate
  history_seconds: 120      # how much history the charts retain
  unicode: true
  show_icons: true
  mouse: true
  start_view: overview
```

Precedence is **defaults → config file → CLI flags**. `$OBS_STATS_CONFIG` overrides the file location.

The password is deliberately not a config field, so the file is always safe to commit and to paste into a bug report. See [docs/configuration.md](docs/configuration.md) for the full reference.

---

## 🤖 Scripting

`obs-stats once` connects, collects one full picture, prints it as JSON, and exits:

```sh
obs-stats once | jq '.video.active_fps, .stream.drop_percent, .health'
```

```json
{
  "obs":    { "version": "31.0.2", "websocket_version": "5.5.4", "platform": "linux" },
  "system": { "cpu_percent": 18.4, "memory_mib": 2140.0, "disk_free_mib": 412000.0 },
  "video":  { "active_fps": 59.94, "target_fps": 60.0, "average_frame_render_ms": 4.8, … },
  "frames": { "render_skipped": 61, "output_skipped": 18, … },
  "stream": { "active": true, "drop_percent": 0.0024, "congestion": 0.04, … },
  "health": "HEALTHY"
}
```

Exit codes are stable:

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | Terminal or I/O failure |
| `2` | Invalid configuration or flags |
| `3` | Could not connect / connection lost |
| `4` | Authentication failed or required |
| `5` | OBS timed out or spoke unexpectedly |

---

## 🧭 How it works

```
OBS Studio ──obs-websocket 5.x──▶ session task ──Update──▶ Snapshot ──▶ ratatui
                                  (owns socket)            (the model)   (draws)
                 ◀──batched requests──
```

One background task owns the socket. It reconnects on its own with backoff, polls on a timer, and pushes updates at the UI over a channel. **The render loop never awaits OBS**, so an OBS that hangs or disappears degrades to a visibly stale dashboard rather than a frozen terminal.

Polling is split by cost. Every tick sends one batched request for `GetStats` + `GetStreamStatus` + `GetRecordStatus`. Every tenth tick adds scenes, inputs, profiles, collections and video settings — things that change on human timescales. Audio levels arrive as `InputVolumeMeters` events rather than being polled at all.

The layers are separable and separately tested: `obs` (protocol) → `metrics` (model, rates, history) → `tui` (pure rendering). The UI performs no I/O; the model holds no handles. Model and rendering tests run without live OBS. Meter bursts are coalesced at the 10 Hz frame clock while keyboard input and resize render immediately; Ratatui writes only changed cells.

---

## 📚 Documentation

- [Configuration reference](docs/configuration.md)
- [Frame-loss alerts and notifications](docs/alerts.md)
- [Reading the metrics](docs/metrics.md) — what each number means and what to do about it
- [Key bindings](docs/keybindings.md)
- [Themes](docs/themes.md)
- [Dashboard design and preview scenarios](docs/design.md)
- [Contributing and release verification](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)
- [Troubleshooting](docs/troubleshooting.md)

Elsewhere:

- [Project site](https://worxbend.github.io/obs-stats/) — the docs above, rendered
- [obs.worxbend.com](https://obs.worxbend.com/) — the wider worxbend streaming toolkit, and where `obs-stats` sits in a two-machine OBS setup

---

## 🛠️ Development

```sh
cargo test                                  # no OBS needed
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo run --example screenshot -- --demo    # regenerate docs/images/*.svg
cargo run --example screenshot -- --demo --text   # dump layouts as plain text
cargo run --example screenshot -- --demo --text --ascii   # ...in ASCII mode
```

---

## 📄 License

MIT — see [LICENSE](LICENSE).

Built with [ratatui](https://ratatui.rs) and [crossterm](https://github.com/crossterm-rs/crossterm), against [obs-websocket](https://github.com/obsproject/obs-websocket).
