# Amélie Desktop

A small Rust desktop shell for Wayland. The Focus launcher arranges up to seven apps in an arc over the desktop. Scroll to bring an app to the center or start typing to filter the arc. The interface is in Slovak. Hyprland manages windows, input and displays. Amélie uses Iced and the layer-shell protocol.

## Project direction

[Vision](VISION.md) · [Roadmap and open work](ROADMAP.md) · [Architecture](ARCHITECTURE.md) · [Design](DESIGN.md) · [Contributor guide](AGENTS.md)

The Iced preview and the [nested Smithay compositor](#run-the-nested-compositor) run independently. The existing login session still uses Hyprland. Try [three virtual outputs](#try-three-virtual-outputs) in one window or install the separate [Smithay test entry](#test-smithay-on-one-monitor) in GDM.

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

## Run the nested compositor

In a Wayland session with EGL and OpenGL ES 3, run:

```sh
cargo run --locked -p amelie-compositor
```

A dark, empty window titled **Amélie – vnorená plocha** should open. Resize it, then close it or press Ctrl+C in the terminal. The original desktop and its applications should remain usable. This starts no login session and changes no session settings.

The terminal prints `WAYLAND_DISPLAY=amelie-<pid>`. In another terminal, replace `amelie-12345` with that value in both commands. Keep the display override local to each command.

```sh
WAYLAND_DISPLAY=amelie-12345 foot -m &
WAYLAND_DISPLAY=amelie-12345 foot &
```

1. Start the maximized terminal first. Wait until it appears before starting the floating terminal. Type `echo front` in the floating terminal.
2. Click the exposed right edge of the maximized terminal. It should cover the floating terminal and receive `echo back`. Press Alt+Tab to bring the floating terminal back to its original position.
3. Open a third terminal. Hold Alt and press Tab twice to visit both older windows. While holding Alt, press Shift+Tab to go back one step. Release Alt and type `exit`. The window immediately underneath should receive the next keystrokes.
4. Resize the host and check `stty size` in each survivor. Close both and check that the dark background returns.

Try these controls anywhere inside a window. For a borderless terminal, add `-o csd.preferred=none` to the second command above.

| Control | Expected result |
| --- | --- |
| Super + left drag | Move the window. When the window reaches an edge, preview the corresponding half. The pointer can stay inside the desktop. Move away to cancel or release to snap. |
| Alt+Shift+Left or Right | Move the active window to the adjacent output. |
| Super + right drag | Resize from the bottom right, respecting client limits. |
| Alt+F10 | Maximize a floating window or return a maximized or snapped window to its saved rectangle. |
| Alt+F9 | Minimize and focus the next visible window. |
| Alt+F8 | Restore the topmost minimized window with its previous placement. |

GNOME may intercept Super drags to manage the host window. The host can also reserve Alt shortcuts. Use a host that passes them through or run the automated test below. The nested seat uses the default XKB keymap. Host clipboard sharing and popups are unavailable.

### Try three virtual outputs

Run [the preview script](scripts/try-outputs.sh) from a Wayland session with `foot` installed. It builds the nested compositor and opens one terminal. No installation or logout is needed.

```sh
./scripts/try-outputs.sh
```

- Two thin lines separate the three outputs. Move the terminal to the rightmost output with Alt+Shift+Right or drag it across a line with Super and the left mouse button.
- Press **F6** to disconnect the third output. The terminal should move to the leftmost output and accept typing. Press F6 again and move the window back to the right.
- If the host passes through Alt+F9 and Alt+F8, minimize the terminal on the right, disconnect that output with F6 and restore the terminal on the left. Otherwise use the automated checks below.
- Type `exit` **in the preview terminal** to close the test. The usual nested compositor still starts with one output. F6 is reserved only in `--virtual-outputs` mode.

### Try the panel and Focus

Keep a maximized terminal open on the nested display. Use the printed socket name in place of `amelie-12345`.

```sh
cargo build --locked
WAYLAND_DISPLAY=amelie-12345 target/debug/amelie-desktop panel &
```

The terminal should shrink by the 42 px panel height and still receive typing. Click **Amélie** on the panel or run `WAYLAND_DISPLAY=amelie-12345 target/debug/amelie-desktop launcher`. Type in Focus and resize the host. Focus should cover the output. Press Escape and type in the terminal again. The panel stays and the search text should never reach the terminal.

This runs the existing shell. Only connect trusted clients. The nested socket isolates display traffic, but session controls can affect the host. Avoid power and session actions during this check. The new visual system is scheduled for [#17](https://github.com/ziacik/amelie-desktop/issues/17).

### Try the offline Focus proposal

Build with `cargo build --locked` and run `target/debug/amelie-compositor --focus-fixture`. In another terminal substitute the printed display name below. These terminals stand in for two Firefox windows.

```sh
WAYLAND_DISPLAY=amelie-12345 foot -a firefox -T Inbox &
WAYLAND_DISPLAY=amelie-12345 foot -a firefox -T Calendar &
```

Press F7 inside the nested window. Type `Aktivuj Firefox` and press Ctrl+Enter. The [fixture](fixtures/activate.tsv) holds one sample input, a display name and matching Wayland application IDs. There is no model or network call. Ordinary typing still searches installed apps.

Use ↑ or ↓ and Enter to choose a window. Check the target, then press Esc to cancel or Enter to activate. With one match the review appears immediately. To test a stale target, close the chosen terminal from outside the nested window and open another with the same title before confirming. The review should report that the selected window closed. A new Ctrl+Enter takes a fresh snapshot.

### Try Codex with ChatGPT

This optional nested trial requires a trusted Codex CLI on PATH (tested with 0.172.0), internet access and [ChatGPT sign-in](https://developers.openai.com/codex/auth/). Run `codex login` if needed. Requests count against your Codex usage. The adapter rejects API-key login.

```sh
codex login status
cargo build --locked
target/debug/amelie-compositor --focus-codex
```

Open the [two test windows](#try-the-offline-focus-proposal) on the new display. Press F7, type `Prepni ma do Firefoxu` and press Ctrl+Enter. Review the text and press Esc to cancel or Enter for “Odoslať raz”. Only then does Focus start Codex. Choose a window and confirm activation separately. Editing requires a fresh review. The normal compositor and `--focus-fixture` never start Codex.

Focus gives Codex the reviewed line (up to 120 characters) and a fixed [classification instruction](src/provider.rs) over standard input. Codex contacts OpenAI with its own instructions, authentication and runtime metadata. Amélie adds no window list, titles, handles, clipboard, screenshots or documents. The CLI runs in a temporary directory with user configuration, project instructions, shell tools, hooks, plugins and memories disabled. Esc stops pending work but cannot recall a sent request.

After 45 seconds, a failed login or an unsupported answer, local search remains available. Only a successful single `ACTIVATE_FIREFOX` answer can start window discovery. Offline tests use fake processes. To exercise the signed-in account with one synthetic request, run `cargo test --locked -p amelie-desktop live_codex -- --ignored`.

### Automated checks

For an automated check, install `wayland-utils`, `foot`, GTK 3 and PyGObject for the system Python (`gtk3` and `python-gobject` on Manjaro) and run

```sh
cargo build --locked
./scripts/test-compositor.sh
```

The [pointer test](compositor/src/cursor/tests.rs) uses a private Wayland connection and surfaceless EGL. It checks shape requests, a client image spanning two outputs, hotspot changes, frame callbacks, hiding, restoration and the built-in arrow at the screen edge.

Two [GTK clients](scripts/clipboard-probe.py) exchange Slovak text on a private socket. The test checks click focus, Alt+Tab, host focus loss, Escape from Focus, selection replacement, clearing and owner exit.

The [three-client test](compositor/src/tests.rs) checks the frontmost window, pointer target and keyboard focus after clicks, typed activation, cycling and disconnects. The borderless client test waits for committed sizes after resize, all four snaps and restore. It also removes a virtual output while the window is minimized and checks that the restored window accepts clicks on its smaller replacement. The layer test runs the real panel and launcher with the Iced software renderer, resizes the output and checks the exact bytes received by the terminal across Escape. The [output tests](compositor/src/tests.rs) move a terminal between three different sizes and refresh rates, remove all outputs and reconnect one. They also check that the panel reserves space only on its own output. The script checks terminal sizes and counts Wayland outputs through a 3 → 2 → 3 cycle. A maximized terminal should keep its columns when a floating terminal opens or dies. On SIGTERM the nested socket and lock must disappear and the host must still answer requests. CI runs this check on a virtual labwc output.

## Sign in to Amelie Smithay

**Amélie – Smithay** runs directly on the hardware. This session has no screen lock or safe suspend. Use trusted applications and log out before leaving the machine unattended. Keep GNOME available.

1. With the [hardware dependencies](#test-smithay-on-one-monitor) and `gio`, `dbus-update-activation-environment` and `systemctl` installed, run `./scripts/standalone-session.sh install-smithay` as your regular user. The installer uses sudo for the two release binaries in `/usr/local/lib/amelie-smithay/` and the [GDM entry](session/amelie-smithay.desktop). The terminal trial and previous desktop have separate paths.
2. Save work, log out, select your account and choose **Amélie – Smithay** from the GDM gear menu. Expect the panel on a dark background. There is no startup terminal or one-minute keyboard deadline.
3. Click **Amélie** or tap either **Super** key alone. Focus opens on release. Tap Super again or press Esc to return to the previous window, then reopen Focus. Type `Firefox` and press Enter to launch it. Open another application the same way. Switch with Alt+Tab. Close a terminal and check that the desktop stays open.
4. To try the [optional Codex provider](#try-codex-with-chatgpt), leave Firefox running. Tap Super, type `Prepni ma do Firefoxu`, press Ctrl+Enter and review the text. Esc cancels. Choose **Odoslať raz** to send. Select a window if necessary and confirm **Aktivovať**.
5. Save work and close applications. Click **Odhlásiť sa** on the panel, then confirm **Odhlásiť sa?**. Logout ends the compositor immediately. Ctrl+Alt+Backspace is the emergency exit. Verify that GDM returns and the fallback session still starts.

Check the shortcut with a terminal active. Hold Super and verify that Focus waits for release. With Focus open, try Super+A and verify it stays open. Tap the other Super key alone and type in the terminal. Open Focus from the panel and check that Super closes it too. Super with another key, a click or scrolling must leave Focus closed. Super + left drag moves a window and Super + right drag resizes it. Neither opens Focus on release. F7 goes to the application. The [nested Focus trials](#try-the-offline-focus-proposal) keep F7.

To remove only this entry and its binaries, run `./scripts/standalone-session.sh uninstall-smithay` from the fallback desktop. Record physical startup, input, logout and fallback results in [#18](https://github.com/ziacik/amelie-desktop/issues/18).

### Test brightness keys

Install `brightnessctl` on Manjaro, rerun `./scripts/standalone-session.sh install-smithay` and sign in to **Amélie – Smithay**. Check [#37](https://github.com/ziacik/amelie-desktop/issues/37) with a terminal focused. Run `brightnessctl -m -c backlight info` and `brightnessctl -m -c leds -d '*kbd_backlight*' info` before and after each test.

1. Tap display brightness down and up. Check the physical display, the raw value and **Jas** in the panel. Each press changes 5% of the maximum rounded to a hardware step, clamped to 1 through maximum.
2. On supported hardware, use the keyboard light keys. Expect one raw step, **Klávesnica** and no change to the display. Hold the toggle and check that it switches only once. Press again to switch between off and maximum.
3. Hold each adjustment key. Check that the same indicator updates until release, disappears about 1.4 seconds later and leaves typing in the terminal. Try Super with a brightness key. Focus must stay closed.
4. Switch away from the session while holding an adjustment key, release it and return. Verify no further changes. On hardware without a keyboard light, or without write access, check that input stays responsive and no unconfirmed level appears. Restore the original levels.

See [brightness handling](docs/decisions/0029-brightness.md) for device selection and limitations.

### Test the pointer

Run `./scripts/standalone-session.sh install-smithay`, then sign in again to **Amélie – Smithay**. Check [#21](https://github.com/ziacik/amelie-desktop/issues/21) with a native Wayland Firefox window and a terminal.

1. Expect one themed arrow on the desktop. Move over the Firefox address field and a link. Expect a text cursor and a pointing hand. Click to place the caret and check that the active point matches the image.
2. Hold Super and drag the window with the left button, then the right. Expect a closed hand while moving and a diagonal resize cursor while resizing. Release over the window, then move onto the desktop. The arrow should return.
3. In Firefox open `data:text/html,<body style="height:100vh;cursor:none">Hidden pointer</body>`. The pointer should disappear over the page and return on the desktop. Close the window while hovering the page and check again.
4. Move slowly and quickly across every monitor boundary in both directions. Stop at each corner and cross a boundary during a Super drag. Check for one continuous image, clipped at the outer edges, with no trails or second pointer.

See [pointer rendering](docs/decisions/0032-cursor.md) for theme selection and fallback behavior.

### Test clipboard text

After `./scripts/standalone-session.sh install-smithay`, sign in to **Amélie – Smithay**. Open Firefox and GNOME Terminal from Focus. Keep both running for [#36](https://github.com/ziacik/amelie-desktop/issues/36).

1. Copy `Žltý kôň` from the Firefox address bar with Ctrl+C. Click the terminal and press Ctrl+Shift+V. Check the exact text without pressing Enter. Clear the prompt with Ctrl+U.
2. Type `Čučoriedka` at the prompt, select the word and press Ctrl+Shift+C. Use Alt+Tab to return to Firefox. Open Focus with Super and dismiss it with Esc. Press Ctrl+L then Ctrl+V. Expect only the new word.
3. Replace the sample and repeat with click and Alt+Tab exchanged. Close the source application. The desktop keeps no clipboard history. Report pass or failure without posting personal clipboard data.

### Test audio keys

With WirePlumber running, rerun `./scripts/standalone-session.sh install-smithay` and sign in to **Amélie – Smithay**. For [#38](https://github.com/ziacik/amelie-desktop/issues/38), compare `wpctl get-volume @DEFAULT_AUDIO_SINK@` and `wpctl get-volume @DEFAULT_AUDIO_SOURCE@` before and after each step. Pause playback and close calls before checking limits and microphone mute.

1. With a terminal focused, tap volume up and down. Expect **Hlasitosť** and steps of five percentage points within 0–100%. Hold each key. The panel updates until release, hides the indicator about 1.4 seconds later and leaves typing in the terminal.
2. Hold speaker mute. Expect **Stíšené** once. Change volume while muted and check that mute stays on. Hold microphone mute and verify only the input changes. Press each key again and compare **Hlasitosť** and **Mikrofón zapnutý** with the reported states. A muted input shows **Mikrofón vypnutý**.
3. Switch the default output and check that only the new output changes on the next step. Switch away from the session while holding volume down, release it and return. Verify that repeating stopped. If a device is absent, its key must leave the desktop responsive without showing a successful change. Restore the original devices, levels and mute states.

See [audio handling](docs/decisions/0030-audio.md) for device selection and failure behavior.

### Test GNOME application activation

On a fresh **Amélie – Smithay** login, open GNOME Terminal from Focus without importing any environment variables. Run `echo "$WAYLAND_DISPLAY"` and compare it with `systemctl --user show-environment | grep '^WAYLAND_DISPLAY='`. Both should name the current Amélie socket. Close the terminal and reopen it. Repeat after logout and login with a new socket, then verify that GNOME Terminal still opens in the fallback desktop. A nested trial must leave the host value unchanged. See [activation lifetime](docs/decisions/0028-activation.md).

### Test touchpad input

In the updated **Amélie – Smithay** session, test [touchpad settings](docs/decisions/0027-touchpad.md) with a physical mouse connected.

1. Tap a link with one, two and three fingers where supported. Expect left, right and middle click respectively. Double-tap text, hold the second tap and move to select. Lift and move again. Selection must stop changing.
2. On a page larger than the viewport, move two fingers vertically and horizontally. Content should follow the fingers. Check physical buttons and the unchanged mouse wheel direction. Repeat after reconnecting a touchpad and after switching to a VT and back.
3. For [#34](https://github.com/ziacik/amelie-desktop/issues/34), confirm Firefox reports Wayland in `about:support`. Repeat short and diagonal scrolls in Firefox and another native client. Change tabs, move between scrollable areas and Alt+Tab mid-gesture. Return and start a fresh gesture. If scrolling stalls, record the steps and whether the other client still scrolls. Compare pointer enter, leave, axis, axis_stop and frame events without sharing page content.

## Test Smithay on one monitor

This is a hardware trial for [#18](https://github.com/ziacik/amelie-desktop/issues/18). It opens one terminal without the panel, launcher or screen lock. Use trusted clients only. Keep GNOME or the existing Amélie Desktop available in GDM. Start with **one connected monitor**. For additional displays see [the hardware procedure](#test-three-physical-monitors).

On Manjaro, use a current Rust toolchain, `base-devel`, `pkgconf`, `wayland`, `libxkbcommon`, `mesa`, `libglvnd`, `libdrm`, `libinput`, `systemd-libs`, `seatd` (for libseat), `foot` and `wayland-utils`. Use the existing logind session. Run as your regular user.

1. Optionally run the checks below from the existing desktop. They read cached connector modes on seat0 and draw into a private GPU buffer. They do not switch display modes.

   ```sh
   cargo test --locked -p amelie-compositor --features standalone standalone::tests -- --include-ignored --nocapture
   ```

2. Run `./scripts/standalone-session.sh install`. It builds the release binary, then uses sudo to install it in `/usr/local/lib/amelie-standalone/` and register `/usr/share/wayland-sessions/amelie-standalone.desktop`. Save your work, log out and choose **Amélie – test Smithay** from the GDM gear menu.
3. Expect a dark desktop, a crosshair and a foot terminal. **Press a key within one minute**. The test exits if no client frame reaches the display within 15 seconds or no keyboard event arrives within 60 seconds. Use **Ctrl+Alt+Backspace** for emergency exit.
4. Type `echo amelie` and run `wayland-info`. Record the current output name, pixel size and refresh. Run `foot &`, move the pointer across both windows and click each in turn. Check typing, Alt+Tab and Super + left drag. Close the second terminal and type `exit` in the first. Expect to return to GDM. Select the previous session and verify input and display recovery.
5. For a monitor advertising a lower rate at the same resolution, repeat with `./scripts/standalone-session.sh install 60` (replace 60 with the supported whole Hz value). Check the actual rate, including fractional rates such as 59.94 Hz. Startup stops if no connected output can match the requested rate within 0.5 Hz at its preferred resolution. Reinstall without a rate to restore the preferred mode.

From the fallback desktop, run `./scripts/standalone-session.sh uninstall` to remove only the test entry and binary.

## Test three physical monitors

Use the [same test entry and fallback](#test-smithay-on-one-monitor). This trial supports outputs on the primary GPU, in connector order from left to right, top aligned at scale 1. It does not import GNOME profiles. The following checks still need real displays.

1. Connect three monitors before login. Install without a refresh override, log in and press a key within the first minute. Check `wayland-info` for three outputs with distinct positions. Record their names, modes and refresh rates. Move the pointer across both boundaries.
2. Run `foot &`. Use Alt+Shift+Right to move the new terminal to the last output. Check clicking, typing and maximizing with Alt+F10. Minimize it with Alt+F9 and unplug that monitor.
3. Check that the other two displays still work. Press Alt+F8 and expect the window on the first display. Click and type in it. Reconnect the monitor, verify three outputs again and move the window back. Repeat the unplug with a visible window and expect it to move immediately.
4. Close the extra terminal and type `exit` in the original one. Verify GDM and the fallback session. Repeat with a supported lower refresh as above. Each matching monitor should use that rate. Others should keep their preferred modes. Record any mismatch and reinstall without the override.

## Install alongside GNOME on Manjaro

This experimental session uses Hyprland 0.55 or newer with Lua. Keep GNOME installed and leave GDM enabled. From the repository directory, run as your usual user with a current stable Rust toolchain:

```sh
sudo pacman -S --needed base-devel pkgconf wayland libxkbcommon glib2 hyprland python jq mpv libglvnd foot hyprshutdown ttf-dejavu pam xorg-xwayland xdg-desktop-portal-hyprland brightnessctl wireplumber playerctl grim slurp wl-clipboard util-linux
./scripts/install-session.sh
```

The script compiles as your user, then asks for sudo to install a system-wide session for all users. It puts a private copy of the binary, wallpaper and Lua configuration in `/usr/local/lib/amelie-desktop/` and registers `/usr/share/wayland-sessions/amelie.desktop`. It leaves GNOME, your standalone preview and `~/.config/hypr` alone. Rerun the script after pulling updates.

Save your work, log out, select your account and choose **Amélie Desktop** from the gear menu before entering your password. Choose GNOME the same way to return. If the new entry is missing, reboot. If GDM returns to login on first launch, try once more or select GNOME.

GDM sets `XDG_CURRENT_DESKTOP=Amelie:Hyprland` so portal lookup can fall back to Hyprland. Applications started through Focus or a new terminal inherit the legacy `GNOME_DESKTOP_SESSION_ID` hint. This lets Electron's synchronous password storage use an existing Secret Service via libsecret. Other applications that check this hint may also assume GNOME. The hint does not install or unlock a keyring. Log out and back in after updating the session.

The Amélie panel shows a temporary indicator in the current wallpaper accent. Volume and brightness keys show a percentage bar. Mute, playback, radio switches and successful screenshots show brief Slovak messages. The panel receives local updates on a per-display Unix socket and dismisses the indicator 1.4 seconds after the last update.

Natural scrolling is enabled for touchpads only. Windows open floating, without compositor borders. Drag a window to a display edge to snap it there at its current size. Drag its edge to resize.

| Shortcut | Action |
| --- | --- |
| Super (Win), tapped alone | Open Focus on release |
| Super + Space | Switch US / Slovak keyboard layout |
| Super + Enter | Open Foot |
| Alt + Tab / Alt + Shift + Tab | Cycle windows forward / backward and raise the selected window |
| Super + Tab or **Okná** in the panel | Show open windows across regular workspaces. Click a title or use arrows and Enter. Esc cancels. |
| Print / Shift + Print | Copy all displays / a selected region to the clipboard as PNG |
| Volume / mute / mic mute | Adjust default output by 5% (max 100%) or toggle output / input mute |
| Brightness / keyboard light | Adjust panel brightness by 5% or keyboard LEDs by one hardware step |
| Media keys | Control playback via playerctl |
| Airplane mode / WLAN | Block all radios or unblock all when already blocked / toggle Wi-Fi |
| Alt + F4 | Close active window |
| Super + V | Toggle tiling for the active window |
| Super + left or right drag | Move or resize a window |
| Super + arrows | Focus a nearby window |
| Super + 1–9 | Switch workspace (add Shift to send the window there) |
| Super + L | Lock immediately with Amélie Lock |

Tap Super to open Focus. Below search, choose **Zamknúť** (lock), **Uspať** (suspend after the compositor confirms the lock), **Odhlásiť sa** (log out) or **Vypnúť** (power off). Confirm logout or power off in the same row. Session actions are disabled in preview. There is no automatic idle lock.

Amélie Lock uses Wayland `ext-session-lock-v1` and the Manjaro `system-auth` PAM stack for the account that started it. Switch layout with Super + Space even when locked. Type your password and press Enter. Escape clears the field. The lock shows the current ai-wallpaper video through libmpv, with a still fallback. Only single-password login is supported.

If necessary, switch to a text console with Ctrl + Alt + F3, log in, inspect `loginctl list-sessions` and use `loginctl terminate-session ID` only for the stuck graphical session. This discards unsaved work.

To remove the session, log back into GNOME and run:

```sh
./scripts/uninstall-session.sh
```

This removes only the session files. Packages and the separate Hyprland login entry provided by the distribution remain.

## GNOME monitor profiles

At login Amélie uses Python 3 to read `$XDG_CONFIG_HOME/monitors.xml` (normally `~/.config/monitors.xml`). It asks Hyprland for connected outputs and restores resolution, refresh rate, logical position and scale for a unique matching GNOME v2 profile. GNOME settings stay unchanged.

Connect the displays before login. Connector names must match, as must usable serial numbers when present on both sides. Every output must offer its saved mode. Missing or ambiguous matches, mirrored or rotated layouts and physical coordinates leave Hyprland's automatic settings in place. The helper does not watch hotplug events. To preview the rules in Amélie, run:

```sh
python3 -I /usr/local/lib/amelie-desktop/monitors.py --dry-run
```

Omit `--dry-run` to reapply a profile. Run `hyprctl reload` to return to the session defaults.

## Live palette

The panel and Focus tint their backgrounds, selection, search field and marker from the current wallpaper. Preview uses Montmartre. Still images are sampled once. During playback the video helper downsamples the wallpaper on the GPU at most once per second across all outputs, then reads 16 × 16 RGBA pixels. It never captures application windows. The session shares this sample via the Wayland socket path plus `.amelie-palette` and removes it on exit. Colors ease toward the new hue, with a coral fallback for neutral or missing samples.

## Animated wallpapers

Amélie follows the active entry in `$XDG_CONFIG_HOME/ai-wallpaper/state.json` (normally `~/.config/ai-wallpaper/state.json`). The `amelie-video` helper in `session/video` embeds libmpv. The Rust player uses wayland-client, Smithay Client Toolkit and EGL/OpenGL directly on Wayland, with silent looping playback and one decoder per output. Each player requests `hwdec=auto` and pauses if the compositor stops delivering frames for two seconds. If the file is missing or playback fails, Amélie tries the matching still, then the bundled Montmartre wallpaper.

The separate `amelie-still` helper draws PNG, JPEG and WebP files on the background layer using Wayland shared memory. It center-crops to fill each output and needs neither EGL nor a running video decoder. CI uses headless labwc to check the still, video playback and session lock.

For an existing installation, run these commands from the Amélie repository:

```sh
sudo pacman -S --needed mpv libglvnd wayland jq
./scripts/install-session.sh
```

Check the actual decoder **during playback** in an Amélie terminal:

```sh
cat "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY.amelie-video"
```

Each output reports `hwdec-current`. Values such as `vaapi` or `nvdec` indicate hardware decoding. A `-copy` suffix means decoded frames go through system memory. `no` means software decoding. Availability depends on the codec, driver and GPU. The OpenGL renderer alone does not establish hardware decoding.

Log out and back in after installing. With the Amélie-aware [ai-wallpaper CLI](https://github.com/ziacik/ai-wallpaper), run these commands inside Amélie:

```sh
wallpaper doctor
wallpaper history
wallpaper restore 1
```

The last command activates the newest entry. Choose a different history number as needed. The supervisor checks for changes every two seconds. It never generates new media or calls an API. Generation with `--no-apply` leaves the active wallpaper unchanged. For a user service that runs outside the desktop environment, set `AMELIE_SESSION=1` only for jobs specifically targeting Amélie.

## Run on an existing Hyprland session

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

The standalone `install.sh` builds with the release profile and copies only the executable into `~/.local/bin`. Set `PREFIX` to choose another prefix. Remove that executable to uninstall. No session files, key bindings or autostart entries are changed.

## Development

```sh
./scripts/check.sh
```

Checks formatting, runs Clippy with warnings as errors, runs the test suite, builds the binary and renders `target/preview.png` with Iced's software renderer. The snapshot uses the local app catalogue, icons and clock. No display server is needed. The standalone build checks also need the development libraries listed under [hardware testing](#test-smithay-on-one-monitor). Installation tests use temporary directories. Tests use the standard Linux utilities `gio` and `/usr/bin/touch`.

Keep the lockfile. The transitive dependency `iced_exdevtools 0.19.1` relies on the keyboard API of `winit-core 0.31.0-beta.2`.

## Scope of 0.1

The windowed preview and session fallback use `assets/montmartre.png`. The Wayland overlay uses whichever wallpaper is already set. Dock, notifications and settings are still outside this prototype. Before switching daily sessions, test panel placement, launcher focus, audio and Teams screen sharing on the target machine.

## License

Amélie uses the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE). It permits commercial use and redistribution subject to its terms and excludes Anthropic, PBC and related parties as defined in the license.
