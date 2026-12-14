# cosmic-applet-ai-usage

A COSMIC™ panel applet showing AI coding-assistant quota and usage, backed by
[akitaonrails/ai-usagebar](https://github.com/akitaonrails/ai-usagebar).

This is a fork of
[jacksonsieben/cosmic-applet-ai-usage](https://github.com/jacksonsieben/cosmic-applet-ai-usage)
that adds one chip per vendor with its logo, settings in COSMIC's config store,
panel-size-aware sizing, and a build against the COSMIC 1.12 libcosmic.

ai-usagebar ships native integrations for GNOME Shell, KDE Plasma,
Omarchy/Waybar and the macOS menu bar, none of which the COSMIC panel can
load. Its CLI is desktop-independent, so this applet uses it as the data
source and only does the drawing.

![The fork in the COSMIC panel with vendor chips: the gauge icon, then the Claude logo at 32% and the Grok logo at 0%, separated by thin dividers, with show_reset off and text_color set to theme](screenshots/panel-chips.png)

With no settings it shows upstream's single gauge:

![The applet in the COSMIC panel with the default single gauge, showing 73% of the Claude session window used and 4h 13m until it resets](screenshots/panel.png)

It changes nothing on the ai-usagebar side: it runs `ai-usagebar usage --json`
and draws the result. It bundles no copy of the tool and no installer for it.

```
Panel (default):          [gauge] 14% · 4h 53m
Panel (vendors set):      [gauge] │ [Claude] 14% · 4h 53m │ [Grok] 63% · 4d 0h
Panel (show_reset false): [gauge] │ [Claude] 14% │ [Grok] 63%

Popup:  [Claude] Claude                 Claude Pro
        Session (5h)                            14%
        ████░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░░
        Resets in 4h 53m · 2% elapsed · 12pts ahead

        [Grok] SuperGrok                 SuperGrok
        Weekly usage                            63%
        ██████████████████████████░░░░░░░░░░░░░░░░
        Resets in 4d 0h · 42% elapsed

        [ Refresh ]              [ Open TUI ]
```

## Requirements

- COSMIC 1.12 (libcosmic is pinned to the revision COSMIC 1.12's own applets
  use; see [On the libcosmic pin](#on-the-libcosmic-pin)).
- rustc and cargo 1.93 or newer (libcosmic's `rust-version`). Ubuntu 26.04's
  default `rustc` 1.93 builds it. Editors running rust-analyzer need 1.94 or
  newer plus the standard library source; on Ubuntu 26.04 install the
  versioned 1.97 toolchain and build with `cargo-1.97`:
  ```bash
  sudo apt install rustc-1.97 cargo-1.97 rust-1.97-src rust-1.97-analyzer rust-1.97-clippy rustfmt-1.97
  ```
  With rustup, `rust-toolchain.toml` selects 1.95, the same channel as
  pop-os/cosmic-applets.
- libcosmic's build dependencies (Ubuntu package names):
  `cmake libexpat1-dev libfontconfig-dev libfreetype-dev libxkbcommon-dev pkgconf`.
- `ai-usagebar` on disk. `~/.local/bin`, `~/.cargo/bin`, `/usr/local/bin` and
  `/usr/bin` are searched explicitly, because cosmic-panel does not hand
  applets the user's shell `PATH`.
- Credentials for at least one vendor. Claude works with no setup if
  `~/.claude/.credentials.json` exists; others read
  `~/.config/ai-usagebar/config.toml` or environment variables (see
  ai-usagebar's README).

## Install

```bash
cargo build --release      # or cargo-1.97 build --release
./install.sh
```

Then add it in **Settings → Desktop → Panel → Configure panel applets → Add
applet → "AI Usage"**.

`install.sh` is user-local (`~/.local`) and needs no root. Override with
`PREFIX=/usr/local ./install.sh`.

To load a rebuilt binary, remove the applet from the panel and add it again,
or log out and back in. COSMIC 1.12 has no `cosmic-panel` systemd user unit to
restart.

### Two gotchas the installer handles for you

**cosmic-panel runs with a minimal PATH**
(`/usr/local/bin:/usr/local/sbin:/usr/bin:/usr/sbin`, no `~/.local/bin`). A
desktop entry with a bare `Exec=cosmic-applet-ai-usage` is found, attempted,
and silently fails: the applet never appears and nothing is logged.
`install.sh` rewrites `Exec=` to an absolute path. For the same reason
`usagebar.rs` resolves the `ai-usagebar` binary explicitly.

**The panel reloads on config content changes, not on mtime.** `touch`ing
`plugins_wings` does nothing. To make the panel pick up a newly installed
applet, remove the entry, save, then add it again, or restart the session.

## Settings

Settings live in COSMIC's own config store, one small
[RON](https://github.com/ron-rs/ron) file per key in
`~/.config/cosmic/dev.sieben.CosmicAppletAiUsage/v1/`, read and watched the
same way as COSMIC's own applets. Every key is optional: with no files the
panel shows the same content as upstream (the single gauge with its reset
time). A saved change applies at once, with no panel restart.

| Key (file name) | Example content | Default | Effect |
| --- | --- | --- | --- |
| `vendors` | `["anthropic", "supergrok"]` | `[]` | One chip per vendor, in this order. An empty list keeps the single gauge. |
| `show_reset` | `false` | `true` | Show the time until reset after each chip's value (horizontal panels only). |
| `text_color` | `"theme"` | `"severity"` | Panel only. `"severity"` colors every value green, yellow, orange or red. `"theme"` uses the panel's own text color while usage is low and keeps yellow, orange and red as warnings. The popup always uses the severity colors. |

The `vendors` ids are ai-usagebar's entry ids. List yours with:

```bash
ai-usagebar usage --json | jq -r '.entries[].id'
```

A second account shows up as `anthropic@<label>`, a custom provider as
`custom:<id>`. Listing an id twice shows it once.

For example:

```bash
dir=~/.config/cosmic/dev.sieben.CosmicAppletAiUsage/v1
mkdir -p "$dir"
echo '["anthropic", "supergrok"]' > "$dir/vendors"
echo 'false' > "$dir/show_reset"
echo '"theme"' > "$dir/text_color"
```

A file that does not parse (for example `theme` without its quotes) is
ignored, that key keeps its default, and the applet logs a line saying so.

The refresh interval is still the `AI_USAGE_APPLET_INTERVAL` environment
variable (seconds, default 300, floored at 60).

## Behavior

- **Panel, default:** the primary vendor's first gauge and its reset time. The
  primary vendor is `[ui] primary` in ai-usagebar's config; if that vendor has
  no data, the first working vendor is used. Vendors that report no gauge at
  all (OpenRouter reports a dollar balance) show their first plain value.
- **Panel, with `vendors`:** the applet's gauge icon, then a chip per listed
  vendor, each after a thin divider: the vendor's logo, then its first gauge (and reset time unless
  `show_reset` is `false`). A vendor that is set up but failing (an expired
  login, a network error) shows `!` in red. A vendor that was never set up, or
  an unknown id, is left out.
- **Colors** are ai-usagebar's per-gauge severity: under 50% used is green,
  50% yellow, 75% orange, 90% red.
- **Sizes** follow the panel's size setting (XS to XL) the way COSMIC's own
  applets do: icons use the panel's suggested icon size, text uses
  `applet.text()`, spacing and padding use the panel's suggested padding.
  Vertical panels stack the items one icon wide, with smaller text and no
  reset time, as the battery applet does.
- **Popup** renders the full `sections[]` list for each vendor: gauges, plain
  values and free-text blocks, in the order ai-usagebar emits them, with the
  vendor's logo next to its name.
- **Click** opens the popup and triggers a refresh. The CLI keeps a 60 s
  response cache of its own, so extra calls are cheap.
- **Open TUI** runs `ai-usagebar-tui` in the first terminal found: Ghostty,
  COSMIC Terminal, Alacritty, foot, xterm.
- **Failures are non-destructive:** if a refresh fails, the last good report
  stays on the panel. Vendors that are not configured are collapsed into one
  "Not configured:" line in the popup.

## Vendor logos

`resources/vendors/` holds the monochrome vendor marks, copied unchanged from
ai-usagebar's GNOME extension (v1.58.0). Each is named `<brand>-symbolic.svg`
after the `brand` slug in ai-usagebar's JSON and is embedded in the binary. A
vendor without a mark shows ai-usagebar's `short_name` (for example `cld`)
instead. Sources and licences (Simple Icons CC0, lobe-icons MIT, and vendor
marks used for identification) are listed in
[resources/vendors/README.md](resources/vendors/README.md); ai-usagebar's and
lobe-icons' MIT texts are next to it.

To add a mark: drop `<brand>-symbolic.svg` into `resources/vendors/`, add the
brand to the list in `src/icons.rs`, and note its source in the README there.
A test fails if a file is not listed.

## Layout

| Path | Purpose |
| --- | --- |
| `src/model.rs` | serde types for `ai-usagebar usage --json`, chips, severity colors |
| `src/settings.rs` | settings from COSMIC's config store |
| `src/icons.rs` | embedded vendor marks, looked up by `brand` |
| `src/usagebar.rs` | binary resolution, async invocation, TUI launching |
| `src/app.rs` | the applet: panel view, popup view, refresh loop |

The JSON types are deliberately tolerant: every field defaults, because
ai-usagebar documents `severity` and `reset_at` as additive. A newer or older
CLI should degrade, not fail to parse.

### On the libcosmic pin

libcosmic publishes no release tags and its `master` branch moves the applet
API, so the build is pinned to what
[pop-os/cosmic-applets](https://github.com/pop-os/cosmic-applets) uses for
COSMIC 1.12 (`c0fca14`), the same way that repo does it:

- `Cargo.toml` names libcosmic by its bare git URL, with the same feature set.
  A `rev` there would make Cargo build a second libcosmic, because
  cosmic-panel and cosmic-settings-daemon also name it by the bare URL.
- `Cargo.lock` holds the revisions: libcosmic `be7937d`, cosmic-panel
  `45340f5`, cosmic-settings-daemon `212f39a`, dbus-settings-bindings
  `6ccc9fb`, the same as cosmic-applets' lockfile.
- cosmic-protocols is forced to `c0cff4d` with the same `[patch]`.

Always build with the lockfile as it is (`--locked` is safe). A plain
`cargo update` moves every git dependency to its branch head. To move to a new
COSMIC release, take the revisions from that release's cosmic-applets
`Cargo.lock` and apply them with `cargo update -p <crate> --precise <rev>`
(`libcosmic`, `cosmic-panel-config`, `cosmic-settings-config`,
`cosmic-settings-daemon-zbus`), and match its `[patch]`.

The fork started from upstream's pin, `511384f` (COSMIC 1.0.0).

## Tests

```bash
cargo test
```

Covers report parsing, primary-vendor selection and its fallback, tolerance of
unknown or missing keys, the `detail` parsing behind the reset time, chip
order and filtering, the settings defaults and duplicate ids, and that every
logo file is listed.

## License

MIT, see [LICENSE](LICENSE). Vendor marks: see
[resources/vendors/README.md](resources/vendors/README.md).
