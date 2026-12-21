# Amélie Desktop

A small Rust desktop shell for Wayland. The Focus launcher arranges up to seven apps in an arc over the desktop. Scroll to bring an app to the center or start typing to filter the arc. The interface is in Slovak. Hyprland manages windows, input and displays. Amélie uses Iced and the layer-shell protocol.

## Try it in a window

Use current stable Rust, a C toolchain, pkg-config, Wayland, libxkbcommon and GLib's `gio` command. On Manjaro, the relevant packages are `base-devel`, `rust` (or an existing rustup toolchain), `wayland`, `libxkbcommon` and `glib2`.

```sh
git clone https://github.com/ziacik/amelie-desktop.git
cd amelie-desktop
cargo run --locked -- preview
```

Preview runs as a regular window under GNOME, Plasma or another Wayland or X11 desktop. It leaves the session configuration and wallpaper alone. The launcher lists real installed apps and **will launch them**. Close the window to quit.

- Type a name or keyword. Search ignores accents and case.
- Scroll or use Up and Down to move apps along the arc. Left and Right move the selection until you start typing, then move the text cursor. Press Enter or click a result to open it.
- F1 through F7 open visible apps from left to right. Page Up and Page Down jump seven places.
- Press Escape or click outside the launcher to dismiss it. Click **Amélie** to reopen it.

## Run on Hyprland

In an existing Hyprland session run the following in a terminal.

```sh
cargo run --locked -- panel
```

The panel reserves 42 logical pixels at the top. Click **Amélie** to launch the overlay. Stop the panel with Ctrl+C. When WirePlumber's `wpctl` is available, the panel shows output volume. Clicking the volume toggles mute.

For two displays, run one panel process per output. Use the actual names from `hyprctl monitors`, for example `target/debug/amelie-desktop panel DP-1`. The launcher opens on the active output. To bind a shortcut, use the command `amelie-desktop launcher` after installing the binary.

```sh
./scripts/install.sh
~/.local/bin/amelie-desktop launcher
```

The installer builds with the release profile and copies only the executable into `~/.local/bin`. Set `PREFIX` to choose another prefix. Remove that executable to uninstall. No session files, key bindings or autostart entries are changed.

## Development

```sh
./scripts/check.sh
```

Checks formatting, runs Clippy with warnings as errors, runs the test suite, builds the binary and renders `target/preview.png` with Iced's software renderer. The snapshot uses the local app catalogue, icons and clock. No display server is needed. Tests use the standard Linux utilities `gio` and `/usr/bin/touch`.

Keep the lockfile. The transitive dependency `iced_exdevtools 0.19.1` relies on the keyboard API of `winit-core 0.31.0-beta.2`.

## Scope of 0.1

The windowed preview uses `assets/montmartre.png`. The Wayland overlay uses whichever wallpaper is already set. Dock, notifications, settings, lock screen and session management are still outside this prototype. Before switching daily sessions, test panel placement, launcher focus, audio and Teams screen sharing on the target machine.
