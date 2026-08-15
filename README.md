# cosmic-applet-ai-usage

A COSMIC™ panel applet showing AI coding-assistant quota and usage, backed by
[akitaonrails/ai-usagebar](https://github.com/akitaonrails/ai-usagebar).

ai-usagebar ships native integrations for GNOME Shell, Omarchy/Waybar and the
macOS menu bar — none of which the COSMIC panel can load. Its CLI is fully
desktop-independent though, so this applet reuses it as a data source and does
only the rendering.

![The applet in the COSMIC panel, showing 73% of the Claude session window used and 4h 13m until it resets](screenshots/panel.png)

It changes nothing on the ai-usagebar side: it declares `ai-usagebar` as an
external command, calls `ai-usagebar usage --json`, and draws the result. It
bundles no copy of the tool and no installer for it.

```
Panel:  [gauge] 14% · 4h 53m

Popup:  Claude                          Claude Pro
        Session (5h)                            14%
        ████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
        Resets in 4h 53m · 2% elapsed · 12pts ahead

        Weekly (7d)                             15%
        █████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
        Resets in 3d 21h · 44% elapsed · 29pts under

        Not configured: Codex, Z.AI, OpenRouter

        [ Refresh ]              [ Open TUI ]
```

## Requirements

- COSMIC (developed against 1.0.0)
- rustc 1.93+. libcosmic 1.0.0 requires it and Fedora 41 only packages 1.91, so
  on Fedora you will need rustup:
  ```bash
  curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal
  ```
  `rust-toolchain.toml` then selects 1.93 automatically.
- `ai-usagebar` on disk — `~/.local/bin`, `~/.cargo/bin`, `/usr/local/bin` and
  `/usr/bin` are searched explicitly, because cosmic-panel does not necessarily
  hand applets the user's shell `PATH`.
- Credentials configured for at least one vendor. Claude works with no setup if
  `~/.claude/.credentials.json` exists; others read
  `~/.config/ai-usagebar/config.toml` or environment variables.

## Install

```bash
cargo build --release
./install.sh
```

Then add it in **Settings → Desktop → Panel → Configure panel applets → Add
applet → "AI Usage"**.

`install.sh` is user-local (`~/.local`) and needs no root. Override with
`PREFIX=/usr/local ./install.sh`.

### Two gotchas the installer handles for you

**cosmic-panel runs with a minimal PATH.** On a live COSMIC 1.0 session it is
`/usr/local/bin:/usr/local/sbin:/usr/bin:/usr/sbin` — no `~/.local/bin`. A
desktop entry with a bare `Exec=cosmic-applet-ai-usage` is therefore found,
attempted, and silently fails: the applet simply never appears, with nothing
logged. `install.sh` rewrites `Exec=` to an absolute path. The same reasoning is
why `usagebar.rs` resolves the `ai-usagebar` binary explicitly instead of
trusting `PATH`.

**The panel reloads on config content changes, not on mtime.** `touch`ing
`plugins_wings` does nothing. To make the panel pick up a newly installed
applet, remove the entry, save, then re-add it — or restart the session.

## Behavior

- **Panel** shows the primary vendor's first gauge, colored by the severity
  ai-usagebar reports (green → yellow → orange → red). The primary vendor is
  whatever `[ui] primary` in ai-usagebar's own config says; if that vendor has
  no data, the first working vendor is used instead. Vendors that report no
  gauge at all — OpenRouter reports a dollar balance — fall back to their first
  plain value.
- **Popup** renders the full `sections[]` list: gauges, plain values and
  free-text blocks, in the order ai-usagebar emits them.
- **Click** opens the popup and triggers a refresh.
- **Refresh interval** defaults to 300s, matching ai-usagebar's own Waybar
  recommendation for staying clear of vendor rate limits. Override with
  `AI_USAGE_APPLET_INTERVAL` (seconds, floored at 60). The CLI keeps a 60s
  response cache of its own, so extra calls are cheap.
- **Failures are non-destructive**: if a refresh fails, the last good report
  stays on the panel rather than blanking it. Vendors that are simply not
  configured are collapsed into one "Not configured:" line instead of a wall
  of error text.

## Layout

| Path | Purpose |
| --- | --- |
| `src/model.rs` | serde types for `ai-usagebar usage --json`, plus severity colors |
| `src/usagebar.rs` | binary resolution, async invocation, TUI launching |
| `src/app.rs` | the applet: panel view, popup view, refresh loop |

The JSON types are deliberately tolerant — every field defaults, because
ai-usagebar documents `severity` and `reset_at` as additive. A newer or older
CLI should degrade, not fail to parse.

### On the libcosmic pin

`Cargo.toml` pins libcosmic to rev `511384f`, the exact revision
[pop-os/cosmic-applets](https://github.com/pop-os/cosmic-applets) ships for
COSMIC 1.0.0. libcosmic publishes no release tags, and its `master` branch
actively moves the applet API — the popup constructor changed from
`iced_winit::commands::popup::get_popup` to the view-carrying
`surface::action::app_popup`, and `widget::row()`/`column()` gained a required
children argument. An unpinned dependency therefore breaks without warning.
Bump the pin deliberately, alongside a COSMIC release.

## Tests

```bash
cargo test
```

Covers report parsing, primary-vendor selection and its fallback, tolerance of
unknown/missing keys, and the `detail` string parsing that produces the
"4h 53m" half of the panel text.

## License

MIT — see [LICENSE](LICENSE).
