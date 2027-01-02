# Amélie Desktop

A small Rust desktop shell for Wayland. Focus opens a grid of pinned and frequently launched applications. In Amélie, type to [find an open window or an installed app](#test-local-window-search). Use the same field to request a proposal explicitly. The interface is in Slovak. The [Amélie login session](#sign-in-to-amelie) uses Smithay to manage windows, input and displays. Amélie uses Iced and the layer-shell protocol.

## Project direction

[Prehľad funkcií po slovensky](docs/FUNKCIE.md) · [Vision](VISION.md) · [Roadmap and open work](ROADMAP.md) · [Architecture](ARCHITECTURE.md) · [Design](DESIGN.md) · [Contributor guide](AGENTS.md)

The Iced preview and the [nested Smithay compositor](#run-the-nested-compositor) run independently. Try [three virtual outputs](#try-three-virtual-outputs) in one window or [sign in to Amélie](#sign-in-to-amelie) through GDM.

## Try it in a window

Use current stable Rust, a C toolchain, pkg-config, Wayland, libxkbcommon and GLib's `gio` command. On Manjaro, the relevant packages are `base-devel`, `rust` (or an existing rustup toolchain), `wayland`, `libxkbcommon` and `glib2`.

```sh
git clone https://github.com/ziacik/amelie-desktop.git
cd amelie-desktop
cargo run --locked -- preview
```

Preview runs as a regular window under GNOME, Plasma or another Wayland desktop. It leaves the session configuration and wallpaper alone. The launcher lists real installed apps and **will launch them**. Close the window to quit.

- Type a name or keyword. Search ignores accents and case.
- Move with the arrows. While typing, Left and Right move the caret and Up and Down select a match. Enter or a click opens the application. F1 through F7 open the first seven entries. Page Up and Page Down jump seven places.
- With an empty field, press Tab or click **Všetky aplikácie** for the alphabetical catalog. Scroll or use the arrows. The field stays in place. Esc returns home. Esc from home or search dismisses Focus. Click **Amélie** to reopen it.
- Preview and a separately started `launcher` search apps only. Preview has no AI provider. The [offline exercise](#try-the-offline-focus-proposal) and [Codex trial](#try-codex-with-chatgpt) use the same field and separate review states.

Right-click an app or press Shift+F10 to [edit favorites](#check-focus-favorites). Drag it into **Pripnuté** to choose its position. Preview keeps changes in its own window. The launcher saves the exact order, including an empty selection.

The launcher ranks up to fourteen other apps by successful launches, breaking ties alphabetically. It keeps only counts and desktop IDs in `$XDG_STATE_HOME/amelie/launches` (default `~/.local/state/amelie/launches`). Remove that file to reset the ranking. Preview reads the order without recording launches.

## Try the Iced gallery

```sh
cargo run --locked -- gallery
cargo run --locked -- gallery-snapshots target/gallery
```

The [gallery](src/gallery.rs) shows a sample panel and two fictional windows. Use Left, Right, Tab or a click to change the selection. Hover the other title to see both cues together. Esc exits. No applications open and no provider runs.

- **P** toggles the fixed accent and the current Amélie wallpaper palette. The wallpaper image stays fixed. The gallery checks once per second. With missing, neutral or low-contrast data expect “Náhradná farba” and a mint outline.
- **M** toggles the 80 ms hover fade. In “Bez pohybu” the fill changes immediately. Set `AMELIE_REDUCED_MOTION=1` before starting the gallery, preview or shell to disable transitions from startup. The gallery toggle affects only its window.

Press **F2** or click “Ovládanie” for the [shared controls](src/controls.rs). The sound profile is a local example. Leaving the page discards it. No audio devices or files change.

1. Use Up and Down to browse devices. “Vybrané” stays on the current output until Enter, Space or a click. Hover another row and check that the outline stays on the keyboard target.
2. Use Tab and Shift+Tab to move between controls. Clear the name with Ctrl+A and Backspace. Expect a warning and a disabled “Uložiť profil” that Tab skips. Type a name of up to 32 characters. M and P enter text while editing.
3. Toggle notification sounds with Space. Change the volume with arrows or drag the slider. Home and End go to 0 and 100%.
4. Open “Uložiť profil”. Tab cycles inside the dialog. Esc cancels and returns to the button. Reopen, Tab to “Uložiť” and press Enter. Check the confirmation. F2 returns to the window samples.

The second command works without a display. Open `gallery-1x.png` and `gallery-2x.png` for the Montmartre scene. Compare `focus-1x.png` and `focus-2x.png` with the [approved checks](DESIGN.md#design-checks). Expect two lines per title, a bold selection and a 2 or 4 physical pixel outline. Compare the `controls`, `invalid` and `dialog` pairs for simultaneous hover and focus, validation with disabled save, and initial focus on “Zrušiť”. See [ADR 0049](docs/decisions/0049-gallery.md) for the rendering conditions and [ADR 0050](docs/decisions/0050-controls.md) for keyboard routing.

The [shell snapshots](src/snapshot.rs) use fixed sample applications with letter icons, status and time. Compare both scales of `home` with the [approved D2 home](docs/design/context/home.jpg). At 1920 × 1080 the panel starts at (450, 17) and Focus at (558, 230). Check `catalog` for fixed pins, `small` for four columns, `results` and `share` for the same field position, and `panel` for volume feedback during logout confirmation. Compare `windows`, `windows-small` and `attached` for duplicate titles, stacked cards and a removable selection with previews disabled. The live preview uses local icons. Neither snapshot export nor typing calls Codex.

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
3. Open a third terminal. Hold Alt and press Tab twice to preview both older windows. Shift+Tab goes back one card. The third terminal stays in front until you release Alt. Type `exit` in the selected terminal. The third terminal should receive the next keystrokes.
4. Resize the host and check `stty size` in each survivor. Close both and check that the dark background returns.

Try these controls in a floating window. For a borderless terminal, add `-o csd.preferred=none` to the second command above.

| Control | Expected result |
| --- | --- |
| Drag an application title bar, edge or corner | Move or resize where the application offers a handle. |
| Super + left drag | Move the window. When the window reaches an edge, preview the corresponding half. The pointer can stay inside the desktop. Move away to cancel or release to snap. |
| Alt+Shift+Left or Right | Move the active window to the adjacent output. |
| Super + right drag | Resize from the bottom right, respecting client limits. |
| Super+D | [Show Desktop](#test-show-desktop) on every output. Press again to restore the windows. |
| Super+Space | Switch between US and Slovak QWERTY. Click US or SK on the installed panel to do the same. |
| Alt+F4 | Ask the active application window to close. The application can prompt or decline. |
| Alt+F10 | Maximize a floating window or return a maximized or snapped window to its saved rectangle. |
| Alt+F9 | Minimize and focus the next visible window. |
| Alt+F8 | Restore the topmost minimized window with its previous placement. |

GNOME may intercept Super drags to manage the host window. The host can also reserve Alt shortcuts. Use a host that passes them through or run the automated test below. The nested seat uses the default XKB keymap. Native [application popups](docs/decisions/0042-popups.md) work inside the nested display. Host clipboard sharing is unavailable.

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

The terminal should shrink by 69 logical pixels (17 above the 52 px panel) and still receive typing. Click **Amélie** on the panel or run `WAYLAND_DISPLAY=amelie-12345 target/debug/amelie-desktop launcher`. Type in Focus and resize the host. Focus should cover the output. Press Escape and type in the terminal again. The panel stays and the search text should never reach the terminal.

Only connect trusted clients. The nested panel has no logout control.

### Test typed desktop actions

Run these checks without a provider. The compositor tests use private Wayland connections. The launch test opens only a temporary desktop entry.

```sh
cargo test --locked -p amelie-actions
cargo test --locked -p amelie-desktop catalog::actions
cargo test --locked -p amelie-compositor tests::native::actions
```

[Manual and approved operations](docs/decisions/0056-desktop-operations.md) share the same local targets. Check keyboard focus, movement, both screen halves, maximization and restoration on [virtual outputs](#try-three-virtual-outputs). Disconnecting and reconnecting a display invalidates its old handle. GIO can reuse a running app. A successful launch does not promise a new window.

### Try the offline Focus proposal

Build with `cargo build --locked` and run `target/debug/amelie-compositor --focus-fixture`. In another terminal substitute the printed display name below. These terminals stand in for two Firefox windows.

```sh
WAYLAND_DISPLAY=amelie-12345 foot -a firefox -T Inbox &
WAYLAND_DISPLAY=amelie-12345 foot -a firefox -T Calendar &
```

Press F7 inside the nested window. Type `Aktivuj Firefox` and press Ctrl+Enter. The [fixture](fixtures/activate.tsv) holds one sample input, a display name and matching Wayland application IDs. There is no model or network call. Ordinary typing searches installed apps and live windows. To restrict the proposal to the current matches, type `fire`, press Tab and then type the instruction.

Use ↑ or ↓ and Enter to choose a window. Check the target, then press Esc to cancel or Enter to activate. With one match the review appears immediately. To test a stale target, close the chosen terminal from outside the nested window and open another with the same title before confirming. The review should report that the selected window closed. A new Ctrl+Enter takes a fresh snapshot.

### Try the offline document review

Run `./scripts/try-recent.sh` from a Wayland session. It builds the checkout, starts a nested desktop with its own home, application catalog and session bus, and uses a fixed response. The example reader needs Python 3, PyGObject and GIO. This exercise runs offline and needs no installation, account or personal documents.

1. In the nested window press F7. The field contains “Otvor mi nedávny životopis.” Press Ctrl+Enter and read the first question. Press Enter to continue.
2. Press Esc at **Vyhľadať životopis?**. No results should appear. Repeat Ctrl+Enter and Enter. This time choose **Povoliť raz**. The private directory contains three recent matches, an unrelated note and an old CV. Only the three recent matches appear.
3. Click **CV – práca.txt** or press ↓ and Enter. Check the exact file and recipient. Esc discards the choice. **Otvoriť raz** should show “Ukážka B · vývoj aplikácií” in a separate reader. Close it with Esc.
4. Repeat and wait 60 seconds before confirming or switch away from the nested window. The review must expire or close. Close the nested desktop when done.

Run `./scripts/try-recent.sh --test` for the [automated Wayland exercise](compositor/src/focus/tests/recent.rs) with surfaceless EGL. It also checks replacement of the receiving app and session lock. Inspect `target/recent-*.png`. From an installed Amélie session run the same nested exercise, then open regular Focus with Super. Local app search should still work. The sample reader and document tool must be absent in that session.

### Check the local Codex protocol

For the [document permission design](docs/decisions/0068-document-permissions.md), use a trusted static Codex CLI on PATH (tested with 0.172.0), Bubblewrap, Python 3, a C compiler with static libc and a system that allows unprivileged user namespaces. Run `./scripts/test-codex-tools.sh`. This [experiment](scripts/codex-tools.py) uses a private loopback server and a fixed Slovak question. It has no login, host home directory or outside connection. It checks [the client environment](scripts/test-codex-isolation.c), advertised tools, the App Server request and its follow-up, and denial of a scoped MCP call. Expect `isolation passed`, `exec passed`, `dynamic passed` and `mcp passed`. A changed contract stops the check. No real documents are available and nothing is sent to OpenAI.

### Try the isolated Codex example

1. In a trusted checkout, run `./scripts/try-recent.sh --codex`. In the nested window press F7 and Ctrl+Enter. Review the question and **Codex · miestna skúška**. Esc returns to local search without starting the client.
2. Repeat and choose **Odoslať raz**. The installed client talks to a local model stub. It includes a description of its empty environment with the fixed request. Its only permitted callback asks for a local review. The follow-up contains a fixed acknowledgment. The client exits before Focus creates any samples.
3. Try **Zamietnuť** at the next question. Repeat and [select a sample](#try-the-offline-document-review). Confirm the receiving app separately. A missing client, unavailable isolation or unexpected response must stop the exercise. Close the nested desktop to finish.
4. Repeat from a terminal in an installed Amélie session. Switch to another window before opening a file. Returning must require fresh consent. Regular Super search must still work without this trial. The installed shell has no provider for document requests.

For the automated check run `./scripts/try-recent.sh --test-codex`. This runs the actual client against a synthetic model. CI runs `--test` without any Codex dependency and covers the unavailable client. See [the boundary and remaining requirements for live use](docs/decisions/0068-document-permissions.md#delivery).

### Try Codex with ChatGPT

This optional nested trial requires a trusted Codex CLI on PATH (tested with 0.172.0), internet access and [ChatGPT sign-in](https://developers.openai.com/codex/auth/). Run `codex login` if needed. Requests count against your Codex usage. The adapter rejects API-key login.

```sh
codex login status
cargo build --locked
target/debug/amelie-compositor --focus-codex
```

Open the [two test windows](#try-the-offline-focus-proposal) on the new display. Press F7, type `Prepni ma do Firefoxu` and press Ctrl+Enter. Review the text and press Esc to cancel or Enter for “Odoslať raz”. Only then does Focus start Codex. Choose a window and confirm the exact effect separately. Editing requires a fresh review. Local search and `--focus-fixture` never start Codex.

Focus gives Codex the reviewed text and a fixed [instruction](src/provider.rs) over standard input. Each new question fits on one line of up to 2,048 UTF-8 bytes. Codex contacts OpenAI with its own instructions, authentication and runtime metadata. Amélie adds no window list, titles, handles, clipboard, screenshots or documents. The CLI runs in a temporary directory with user configuration, project instructions, shell tools, image viewing and generation, goals, permission requests, hooks, plugins and memories disabled. This still requires a trusted CLI. [Document permissions](docs/decisions/0068-document-permissions.md) are a separate offline experiment. Esc stops pending work but cannot recall a sent request.

After 45 seconds, a failed login or an unsupported answer, local search remains available. Only the [supported action schema](src/provider/intent.rs) can start a proposal. [Local selection and approval](docs/decisions/0057-local-proposals.md) use the original window handles. An attached group limits the local choices to its original handles. Offline tests use fake processes. To exercise the signed-in account with one synthetic request, run `cargo test --locked -p amelie-desktop live_codex -- --ignored`.

### Ask a question in Focus

With the [Codex provider](#try-codex-with-chatgpt), tap Super in Amélie or F7 in the nested session. Ask `Koľko kusov má tucet?` with Ctrl+Enter or **Opýtať sa Amélie**. Check the text and choose **Odoslať raz**. The answer appears in the same window. Scroll using the wheel or Page Up and Page Down.

Type `A dva tucty?` and press Ctrl+Enter. Review the entire transcript, including the previous answer. Esc cancels and preserves the draft. Confirming sends that text once. Replies in a conversation are plain text. Ctrl+N clears the thread and starts a fresh one. Esc from the answer returns to local search and discards the history. Closing Focus forgets it too. Amélie keeps no chat log. Beyond 64 KiB of reviewed text, start a new conversation. Responses above 32 KiB are rejected.

The `answer` and `follow-up` gallery scenes use fixed examples. The [Wayland test](compositor/src/focus/tests/proposals.rs) uses a local stand-in for the CLI. Check `target/focus-chat.png`, `target/focus-history.png` and `target/focus-chat-{start,page}.png` for the actual composed frames. None of these tests needs your account.

### Test desktop proposals

Try these requests with Super in the installed session or F7 in the nested Codex trial. Ctrl+Enter opens the outbound review. Only **Odoslať raz** starts the provider. Inspect the proposed effect and use ↑ or ↓ and Enter for ambiguous targets. **Potvrdiť** applies the displayed choice. Esc cancels.

| Request | Expected local effect |
| --- | --- |
| Otvor IntelliJ | Review the installed desktop entry ID or get a missing-app message. |
| Prepni ma do terminálu | Select one matching terminal window and check that typing reaches it. |
| Maximalizuj aktuálne okno | Maximize the window active before Focus took the keyboard. |
| Presuň Firefox na pravý monitor | Review the rightmost display name and number. Unplug it before confirming and expect a stale-display warning. |
| Prichyť editor vľavo | Snap the chosen editor to the left half. Restore with Alt+F10. |

For a repeatable offline test run the [compositor suite](#automated-checks). It uses a private fake CLI and exercises outbound review, confirmation, cancellation, stale handles and a reconnect. The separate [offline fixture](#try-the-offline-focus-proposal) continues to recognize only its recorded phrase.

### Test a window plan

Use [the same outbound review](#test-desktop-proposals). Try **Daj vedľa seba Firefox a editor**. Choose a pair with ↑ or ↓ and Enter if necessary. Check the numbered steps, including a move if the editor is on another display. **Potvrdiť plán** places both windows on the first window's display. Page Up, Page Down and the wheel scroll the review and the report.

With two screens, ask **Presuň všetky okná Firefoxu na pravý monitor**. Inspect the window numbers and display name. Open another Firefox window after the review appears. It stays outside this plan. A page title containing an application name cannot add another application to the group.

Esc cancels in review. After confirmation Esc or **Zastaviť** stops the remaining steps. Closing a target or losing a monitor stops the plan at the affected step. The report lists each result. Completed changes stay in place. Esc returns to local search. For the repeatable [offline test](compositor/src/focus/tests/proposals.rs), compare `target/focus-plan.png`, `target/focus-stopped.png`, `target/focus-partial.png`, `target/focus-complete.png` and the final two halves in `target/focus-layout.png`.

### Automated checks

For an automated check, install the [wallpaper dependencies](#sign-in-to-amelie), FFmpeg, `wayland-utils`, `foot`, GTK 3 and PyGObject for the system Python (`gtk3` and `python-gobject` on Manjaro) and run

```sh
cargo build --locked
./scripts/build-video.sh
./scripts/test-compositor.sh
```

The [Focus test](compositor/src/focus/tests.rs) uses a temporary catalog and colored Wayland clients with the same title. It checks the composed pixels, pointer activation, group membership, stale selection and separate launch actions. Inspect `target/focus-windows.png`, `target/focus-attached.png`, `target/focus-stale.png` and `target/focus-small.png`. The [session tests](compositor/src/tests.rs) switch between duplicate terminal titles, type into a GTK entry selected by title and check the exact text sent to a fake Codex process.

The [pointer test](compositor/src/cursor/tests.rs) uses a private Wayland connection and surfaceless EGL. It checks shape requests, a client image spanning two outputs, hotspot changes, frame callbacks, hiding, restoration and the built-in arrow at the screen edge.

The [fullscreen client](scripts/fullscreen-probe.py) starts in fullscreen, switches from floating and maximized placement to either of two virtual outputs and exits with Escape. The test checks panel coverage, clicks, typing, output removal and lock isolation.

The [dialog tests](compositor/src/tests/native/dialogs.rs) cover parent changes, modality, stacking, output removal and focus restoration. A [GTK file chooser](scripts/dialog-probe.py) opens on the second virtual output while the pointer stays on the first. After Escape the test checks the text in the parent entry.

Two [GTK clients](scripts/clipboard-probe.py) exchange Slovak text on a private socket. The test checks click focus, Alt+Tab, host focus loss, Escape from Focus, selection replacement, clearing and owner exit.

The [three-client test](compositor/src/tests.rs) checks the frontmost window, pointer target and keyboard focus after clicks, typed activation, cycling and disconnects. The borderless client test waits for committed sizes after resize, all four snaps and restore. It also removes a virtual output while the window is minimized and checks that the restored window accepts clicks on its smaller replacement. The layer test runs the real panel and launcher with the Iced software renderer, resizes the output and checks the exact bytes received by the terminal across Escape. The [output tests](compositor/src/tests.rs) move a terminal between three different sizes and refresh rates, remove all outputs and reconnect one. They also check that the panel reserves space only on its own output. The script checks terminal sizes and counts Wayland outputs through a 3 → 2 → 3 cycle. A maximized terminal should keep its columns when a floating terminal opens or dies. On SIGTERM the nested socket and lock must disappear and the host must still answer requests. CI runs this check on a virtual labwc output.

## Sign in to Amelie

For [system authorization](#check-system-authorization) the standalone build needs the polkit agent and GIO development files (`polkit` and `glib2` on Manjaro, `libpolkit-agent-1-dev` and `libglib2.0-dev` on Ubuntu). The installed desktop starts its own agent for this login. Keep the system polkit service available.

The standalone build also needs PipeWire 0.3.50 or later and its SPA development headers (`libpipewire` on Manjaro, `libpipewire-0.3-dev` on Ubuntu). For [monitor sharing](#test-screen-sharing) install PipeWire, WirePlumber, `xdg-desktop-portal` and `xdg-desktop-portal-gtk`. The installer registers the [Amélie backend](session/portals/amelie.portal) and [desktop preference](session/amelie-portals.conf) under `/usr/share/xdg-desktop-portal/`. Local overrides in `~/.config/xdg-desktop-portal/` take precedence. The desktop can still start without a running portal or media server.

**Amélie** runs directly on the hardware. The panel offers [Suspend](#test-suspend-and-resume) by default. Physical [screen lock](#test-the-screen-lock) and wake-up checks are still pending. Use trusted applications and log out before leaving the machine unattended. Keep GNOME available.

1. Install the [hardware dependencies](#test-smithay-on-one-monitor), `gio`, `dbus-update-activation-environment` and `systemctl`. For the wallpaper and lock helpers install `jq`, libmpv, EGL, OpenGL and PAM development files plus DejaVu Sans (on Manjaro use `jq`, `mpv`, `mesa`, `libglvnd`, `pam` and `ttf-dejavu`). Run `./scripts/standalone-session.sh install` as your regular user. The installer builds the release binaries, wallpaper helpers and authentication agent, then uses sudo to install them in `/usr/local/lib/amelie/` and register [amelie.desktop](session/amelie.desktop). This replaces earlier Amélie registrations and removes their installed files for all users. Other desktops stay installed.
2. Save work, log out, select your account and choose **Amélie** from the GDM gear menu. Expect the panel over the current local wallpaper or the bundled Montmartre image. There is no startup terminal or one-minute keyboard deadline.
3. Click **Amélie** or tap either **Super** key alone. Focus opens on release. Tap Super again or press Esc to return to the previous window, then reopen Focus. Type `Firefox` and press Enter to launch it. Open another application the same way. Switch with Alt+Tab. Close a terminal and check that the desktop stays open.
4. To try the [optional Codex provider](#try-codex-with-chatgpt), leave Firefox running. Tap Super, type `Prepni ma do Firefoxu`, press Ctrl+Enter and review the text. Esc cancels. Choose **Odoslať raz** to send. Select a window if necessary and press **Potvrdiť**.
5. Save work and close applications. Click **Odhlásiť sa** on the panel, then confirm **Odhlásiť sa?**. Logout ends the compositor immediately. Ctrl+Alt+Backspace is the emergency exit while unlocked. Verify that GDM returns and the fallback session still starts.

Check the shortcut with a terminal active. Hold Super and verify that Focus waits for release. With Focus open, try Super+A and verify it stays open. Tap the other Super key alone and type in the terminal. Open Focus from the panel and check that Super closes it too. Super with another key, a click or scrolling must leave Focus closed. Super + left drag moves a window and Super + right drag resizes it. Neither opens Focus on release. F7 goes to the application. The [nested Focus trials](#try-the-offline-focus-proposal) keep F7.

After an upgrade, choose **Amélie** in GDM once. Check that the menu has just one Amélie entry and that `echo "$XDG_SESSION_DESKTOP"` prints `amelie` after login. Rerun the install command to update. To remove the desktop, run `./scripts/standalone-session.sh uninstall` from GNOME.

### Test the D2 launcher and panel

After [installing and signing in](#sign-in-to-amelie), check [#17](https://github.com/ziacik/amelie-desktop/issues/17) with a terminal focused.

1. Tap Super. Expect a fixed field above a grid, with up to seven pins and fourteen other apps. Check that the pointer highlight and keyboard outline can be on different tiles. Open **Všetky aplikácie**, move beyond the first visible rows and scroll back. On a smaller display expect fewer columns and a scrollable body. Esc returns home.
2. Type part of a name. Check local results, use arrows and launch with Enter. Reopen and try a click. Open Focus again, type a synthetic line, press Ctrl+Enter and check the exact text and provider. Esc cancels before sending and preserves the line. Another Esc returns typing to the previous window.
3. Check the [battery](#test-battery-status), [US/SK button](#test-slovak-input) and [volume keys](#test-audio-keys). The panel should stay centered with wallpaper visible around the ends. Check **Odhlásiť sa** then **Zrušiť**. Confirm logout only after saving work.

For [#73](https://github.com/ziacik/amelie-desktop/issues/73), leave keyboard selection on a neighboring tile and hover over the body of **Konzola** or another short app name. The underline should start and end under the text. Check both lines of a wrapped and an ellipsized name. Moving off removes the underline without moving the label, icon or keyboard selection. The [pixel regression](src/snapshot/hover.rs) checks the Focus grid at 1× and 2×.

For [#75](https://github.com/ziacik/amelie-desktop/issues/75), compare an app across favorites, frequent apps, the catalog and search. Named icons follow the current Amélie surface. With Teams for Linux and Papirus-Dark installed, run `cargo test --locked --bin amelie-desktop installed_teams_in_focus -- --ignored` and inspect `target/focus-teams.png`. The test uses a sample grid and compares the named Teams icon with the Papirus image. Without Papirus, Focus can still use hicolor icons or a letter tile.

### Check Focus favorites

For [#62](https://github.com/ziacik/amelie-desktop/issues/62) and [#74](https://github.com/ziacik/amelie-desktop/issues/74), tap Super in the [updated session](#sign-in-to-amelie). Try the same controls without saving in `target/debug/amelie-desktop preview`.

1. Select an app with the keyboard. Hover over a different tile. Check that the outline stays on the keyboard selection and the label underlines without changing the layout. Right-click the hovered app. Check its name, then choose **Odopnúť** to remove it or **Pripnúť** to append it. Escape or a click outside dismisses the menu. Focus stays open.
2. Open **Všetky aplikácie** with Tab. Each app appears once. Drag an app from the catalog or **Často používané** to the desired gap in **Pripnuté**. Release when the line appears. With the row scrolled out of view, use the temporary icons at the top. On narrow screens the line also works between wrapped favorites.
3. Reorder seven favorites by dragging the first to the last position. Drag another outside the target or press Escape mid-drag. Confirm the order is unchanged. Trying to add an eighth should explain how to make room. Remove every favorite, close and reopen Focus, then drag an app to the empty **Pripnuté** strip.
4. Type an app name. Right-click its local app row or select it with the keyboard and use Menu or Shift+F10, then Enter. Verify that the query remains and window cards keep their usual actions. Enter, ordinary clicks and Ctrl+N retain their [usual behavior](#test-local-window-search) with the menu closed.
5. Check that favorites are absent from **Často používané**. Close the last window of a favorite. Reopen Focus and check the same saved order.

The launcher keeps one desktop file ID per line without the final `.desktop` in `$XDG_CONFIG_HOME/amelie/pins` (default `~/.config/amelie/pins`). For example, use `firefox` and `org.gnome.Nautilus`. An existing file is the full selection. Only a missing file starts with [defaults](src/catalog/home.rs) and alphabetical fallback. Reopen Focus to pick up manual edits. A read-only file or a symbolic link keeps its original contents.

The [private display test](compositor/src/focus/tests/pins.rs) in [`./scripts/test-compositor.sh`](scripts/test-compositor.sh) uses temporary desktop files. It checks duplicate and hidden IDs, persistence across separate Focus processes, pointer and keyboard menus, drag insertion and cancellation, reordering a full row, a disappearing app and a failed save. Compare `home`, `catalog`, `pins-menu`, `pins-first`, `pins-drop`, `pins-reorder`, `pins-empty`, `pins-full` and `results` at both [gallery scales](#try-the-iced-gallery).

### Test local window search

Use Super in the [updated Amélie session](#sign-in-to-amelie) or F7 in the [offline nested trial](#try-the-offline-focus-proposal). For duplicate titles, start both test terminals with `-T Inbox`. Keep a window from another app open too. Search works offline without a provider account.

1. Type `fire`. Expect one card per matching window above a separate **Otvoriť aplikáciu** row for an installed Firefox. Identical titles have different numbers. Use ↓ and Enter to switch to the second window. Type there, then reopen Focus and click the first card. Verify that typing reaches that window. Try part of a title from the other app.
2. Select the app row and press Enter for the ordinary launch. With a matching Firefox desktop entry that advertises **Nové okno**, press Ctrl+N to request a new window. An app without that action should offer no such shortcut and Ctrl+N should explain why.
3. With two matching windows, press Tab or click **Vybrať obe okná**. The field should show their count. Type a short instruction. Open a third matching window from outside the nested desktop or with a delayed launch. The selection must stay at two. Press Esc or click × to remove it. Backspace also works on an empty instruction.
4. Repeat with a short-lived terminal, for example `foot -a firefox -T Inbox sleep 15 &`. When it exits, expect **Vybrané okno už nie je dostupné.** Enter must leave the other windows alone. Remove the selection and choose again. While Focus stays open, a new window with the same title must have a different number.
5. Check the [title-only preference](#test-the-window-switcher) and a narrow output. The query stays fixed while the cards scroll. Selecting windows keeps titles, handles and previews local. Ctrl+Enter starts a separate [proposal flow](#try-codex-with-chatgpt).

### Find Pamac in Focus

On Manjaro, type `pamac`, `pamac-manager` or **Pridanie alebo odstránenie softvéru**. [Focus](src/catalog.rs) includes the manager even if its desktop file supplies only translated keywords. It still hides the separate installer marked `NoDisplay`. For a read-only check on a machine with Pamac installed, run `cargo test --locked -p amelie-desktop installed_pamac_search -- --ignored --nocapture`. This opens no applications. See [system authorization](#check-system-authorization) for package changes.

### Check system authorization

For [#64](https://github.com/ziacik/amelie-desktop/issues/64), [install and sign in](#sign-in-to-amelie) again. The authentication agent only runs in the installed desktop. Start a fresh instance of Shelly and check that it detects an agent. If another agent already owns this login, Amélie leaves it in place.

On a system with the Pamac policy, run this from a terminal in the session. It checks permission for the shell without asking the package manager to change anything.

```sh
pkcheck --action-id org.manjaro.pamac.commit --process "$$" --allow-user-interaction
```

1. Expect **Overenie oprávnenia**, the exact policy ID and a permitted account. If the system has cached permission, wait for it to expire. A silent result does not verify the prompt.
2. Use Left and Right when several accounts qualify. Press Ctrl+Enter or **Pokračovať**. Check **Heslo**, then press Esc without submitting a password. The request should fail and typing should return to the terminal. Repeat and cancel during the first step.
3. In a fresh Pamac session, use the protected preferences entry if available. Cancel the authorization request. During an ordinary update, cancel the first uncached permission request before confirming any package changes. Verify that nothing was applied. Do not start a package transaction just for this check.
4. Repeat the terminal check and press Super+L while the prompt is open. After unlocking, the old request must be gone. A new request should work. During [screen sharing](#test-screen-sharing) the other side should continue to see the underlying desktop without the prompt or mask dots.

Run `./scripts/test-polkit.sh` with the build dependencies, PyGObject, `jq`, `foot`, software EGL and `dbus-run-session` for the [isolated test](compositor/src/authorization/tests.rs). It uses a private authority and synthetic responses. Compare `target/authorization-review.png`, `target/authorization-typing.png` and `target/authorization-retry.png`. No system authorization or package changes are requested.

With the Pamac 12 GObject bindings installed, use `./scripts/test-polkit.sh --pamac` to include the [Pamac client](scripts/pamac-authorization.py). The client asks for authorization on the private bus. Esc at the password field cancels the request and the client must receive a denial. The test daemon has no transaction method.

### Test reopening Files

For [#55](https://github.com/ziacik/amelie-desktop/issues/55), open a single Nautilus window and minimize it. Open a terminal in front. Press Super, search for `nautilus`, move down to **Otvoriť aplikáciu** and press Enter. The same window should come to the front. Press Ctrl+L and type a folder path. Check that the text appears in Files. Repeat with the window card and a pinned Files tile. Ctrl+N on the application should still open a separate window when the installed entry offers that action.

With Nautilus, foot and the [standalone dependencies](#sign-in-to-amelie) installed, run `./scripts/test-nautilus.sh`. It uses a temporary home, private session bus and a virtual display. The [test](compositor/src/focus/tests/nautilus.rs) checks that a background launch leaves the window minimized and types a folder name into the restored window.

### Test the window switcher

1. [Install the updated session and sign in](#sign-in-to-amelie). Open three overlapping windows with distinct titles, A, B and C in that order. Start in C on a wide display. Hold Alt and press Tab. Expect **Otvorené okná**, **2 z 3**, a mint outline and a check on B. C should still be in front and named in the panel.
2. Keep holding Alt. Tab selects A and Shift+Tab returns to B. Press Esc, release Alt and type in C. The order should still be C, B, A.
3. Repeat without Esc. Release Alt over B and type. B should be in front, named in the panel and receiving keys. A quick Alt+Tab should return directly to C.
4. For a closing candidate, run `foot -T Test sleep 10 &` in a terminal. Click the original terminal and hold Alt+Tab over Test until it exits. The switcher should disappear and releasing Alt should leave typing in the original terminal. With only one window the shortcut does nothing.

Set `AMELIE_PRIVATE_APPS=foot,firefox` before starting the compositor to suppress thumbnails for those Wayland app IDs. Use `AMELIE_PRIVATE_APPS='*'` for titles only. The same preference applies to Focus cards. Window titles remain visible and private browsing modes are not detected automatically.

The [native client test](compositor/src/tests/native/switcher.rs) checks key delivery, panel updates, host focus loss and stack order. The [render test](compositor/src/switcher/tests.rs) writes `target/switcher.png` from three synthetic terminals. Compare it with the [reference](docs/design/surfaces/switcher.jpg). The third card deliberately uses the title-only fallback.

### Test native fullscreen

1. After [installing and signing in](#sign-in-to-amelie), open native Wayland Firefox with two tabs. Start in a floating window. Play an embedded YouTube video on a page that permits fullscreen.
2. Click the player's fullscreen control. The video should fill the display, with no panel or browser toolbar. Move the pointer and check that the controls respond where drawn.
3. Press Escape. Check the original window position and size, the panel and continued playback. Switch tabs by clicking and type in the address bar. Repeat twice, then repeat from a maximized window.
4. Separately toggle F11 twice to enter and leave browser fullscreen. Check the panel, tab clicks and typing again. If input stops, record which transition failed and whether the pointer, Escape and Alt+Tab still work.

### Test native popups

Run `cargo test --locked -p amelie-compositor native_popups` for the [native client test](compositor/src/tests/native.rs). It uses a private socket pair and virtual outputs.

1. After [installing and signing in](#sign-in-to-amelie), check that Firefox reports Wayland in `about:support`. Click a pinned extension with a panel. Expect the panel near its toolbar button and try a control inside it.
2. Reopen the panel, press Escape, reopen it again and click the page. Check that the panel disappears each time. Click another tab and type in the address bar.
3. Right-click near the bottom right of the display. Check that the menu stays reachable. Open a submenu if available. Try Escape, then reopen and click outside. Close the parent window with a menu open. Check that the next window accepts typing and clicks.

For [#41](https://github.com/ziacik/amelie-desktop/issues/41), report any failing step, Firefox version and window placement. Keep page content and full protocol traces private.

### Test native move and resize

Run `cargo test --locked -p amelie-compositor tests::native::drag -- --include-ignored` with GTK 3 and PyGObject for the [private Wayland tests](compositor/src/tests/native/drag.rs).

1. [Update Amélie and sign in again](#sign-in-to-amelie). Check that Firefox reports Wayland in `about:support`. Open a GTK application with a header bar, such as GNOME Files. Start with both windows floating.
2. In each application, drag empty title bar space without Super. Move across displays if available. Touch a work area edge, pull back to cancel the preview, then repeat and release to snap. Drag away to restore.
3. Drag each available edge and corner inward and outward. Check that the opposite side stays fixed and the window stops at its size limits. After release, immediately click a visible control near the resized edge. Check that the click lands where drawn and further pointer motion leaves the window in place.
4. Repeat a Super + left move and Super + right resize. Toggle Firefox fullscreen with F11 and verify that Super drags leave the fullscreen window in place. Exit fullscreen and confirm that the title bar works again.

Report the application, failing gesture and display arrangement on [#42](https://github.com/ziacik/amelie-desktop/issues/42).

### Test battery status

[Update Amélie and sign in again](#sign-in-to-amelie). Check [#24](https://github.com/ziacik/amelie-desktop/issues/24) against the first present system battery in `/sys/class/power_supply`. Compare the panel with `cat /sys/class/power_supply/BAT0/{capacity,status}` if your battery is BAT0.

1. Unplug the charger. Within one three-second panel refresh after the system reports discharging, expect a down arrow and the current percentage. Reconnect and look for a bolt while charging, a check when full or a dash when idle. Repeat after resume when available.
2. At 15% or below while discharging, expect one persistent “Slabá batéria” label. It clears when charging starts or the level rises above 15%. A missing level shows “—”. A computer without a battery shows no battery indicator.

### Test Slovak input

For [#47](https://github.com/ziacik/amelie-desktop/issues/47), start in the [updated session](#sign-in-to-amelie). The panel starts at US. Hover over US to the right of the clock. Expect a highlight and the Super+Space hint. With a terminal focused, click US and type 23456 without Shift. Expect SK and `ľščťž` without refocusing the terminal. Click SK to return to US.

1. Press Super+Space and hold Space briefly. Expect SK, no extra spaces and no launcher. Type the keys marked 23456YZ without Shift in a terminal. Expect `ľščťžyz`.
2. Tap Super to open Focus. Check Slovak typing there. Switch back with Super+Space, close Focus and verify US digits in the terminal. The selected group follows you across windows.
3. After verifying the [screen lock](#test-the-screen-lock), lock with SK selected. Enter the password using US. Expect SK again on unlock.

### Test Alt+F4

1. [Update Amélie and sign in again](#sign-in-to-amelie). Open a terminal, then a native Wayland editor that prompts before discarding changes. Type disposable text in a new document.
2. Press Alt+F4. Cancel the prompt and continue typing. Check that the original text remains and the terminal stays open.
3. Press Alt+F4 again and confirm discarding the test document. Type in the terminal without clicking. It should receive input immediately.
4. Open Focus with Super and press Alt+F4. Check that Focus stays open. Press Escape and verify the terminal still accepts input. Repeat with the desktop hidden by Super+D, then restore it with Super+D.

Report the editor and results on [#43](https://github.com/ziacik/amelie-desktop/issues/43). A host desktop may intercept Alt+F4 when running nested.

### Test native dialogs

1. [Install and sign in again](#sign-in-to-amelie). With GTK 3 and PyGObject installed, run `GDK_BACKEND=wayland /usr/bin/python3 scripts/dialog-probe.py` from the repository. Open another window for switching.
2. Move the probe near an edge. With two monitors, move it to the second and leave the pointer on the first. Press F1 in the probe. Expect **Otvoriť** above its parent on the same display with the controls reachable.
3. Switch to the other window with Alt+Tab and back. The chooser should stay above its parent. Press Escape and type into the parent immediately without clicking. Repeat with the parent near the opposite edge.
4. Close the probe and report the placement, switching and typing results on [#44](https://github.com/ziacik/amelie-desktop/issues/44). Keep file names out of the report.

### Test the screen lock

Use the [updated GDM session](#sign-in-to-amelie) for [#22](https://github.com/ziacik/amelie-desktop/issues/22). Save work first and keep a separate login available. The [locker](session/video/src/bin/amelie-lock/auth.rs) uses the current account and the Manjaro `system-auth` PAM service. It supports a single hidden password prompt. Keep passwords and personal media out of reports.

1. Choose an existing [animated wallpaper](#test-the-wallpaper). Open windows on multiple displays and focus a terminal. Press **Super+L**. Every output should immediately hide the desktop, then show the clock, date and **Heslo** over the same looping video. The lock player restarts the clip. Wait for the prompt on every display before entering a password.
2. Click, scroll and try Super, Alt+Tab and Super+D. No desktop action should run. Esc clears the field. If account policy permits, try one incorrect password and expect **Overenie zlyhalo**. Enter the correct password and press Enter. Check the original active terminal, window placement, typing and pointer. No lock input should reach applications.
3. Click **Zamknúť** in the panel. Unplug and reconnect a monitor and switch to another VT and back. Expect only a solid background or the lock screen on every returning display. Authenticate again. Repeat with a still wallpaper and with Focus open when pressing Super+L. A pending Focus proposal must disappear.
4. In a disposable session, lock and use a separate authenticated VT to identify the exact `amelie-lock` PID for that session. Terminate only that helper. Returning to Amélie should show a fresh prompt or a solid background. No application should appear before authentication.

**Recovery.** The compositor retries the helper once. If the screen stays blank, press Super+L again. If recovery fails, sign in on another VT, identify the affected session using `loginctl list-sessions` and `loginctl session-status ID`, then use `loginctl terminate-session ID` only for that Amélie session. This ends its applications and can lose unsaved work. Sign in through GDM again. Never type a password into a blank screen.

### Test suspend and resume

The **Uspať** button sits between **Zamknúť** and **Odhlásiť sa** in the top panel after [installation and a fresh sign-in](#sign-in-to-amelie). On a narrow display use the moon icon. Super+L locks the screen. Once locked, click the moon in the top-right corner of any display or press **Tab** then **Enter**. Hovering over the moon or selecting it with Tab reveals **Uspať** without moving the icon. No password is required to request sleep. Only authentication restores the desktop. The lock checks for [#23](https://github.com/ziacik/amelie-desktop/issues/23) and [#67](https://github.com/ziacik/amelie-desktop/issues/67) cover both controls. For lid switches, idle timers and sleep requests from other programs see [system-initiated sleep](#test-system-initiated-sleep).

1. Save work and keep another login available during the first physical test. Review [lock recovery](#test-the-screen-lock). This hardware check is still pending.
2. Open a terminal and another window on separate displays. Check the keyboard layout and note the window positions. Click **Uspať**. Only a confirmed lock on every active output may release the suspend request. On a refusal or a lock failure expect a Slovak warning and a locked desktop.
3. Wake the machine. Verify the screen stays opaque until a lock prompt appears on each output. No keys should reach apps. Authenticate and check keyboard input, pointer, layout, focus, window positions and refresh on both displays.
4. Repeat with an external monitor removed during sleep, then reconnect before unlocking. Expect a protected returning screen and reachable windows after unlock. On any failure keep the machine supervised and follow [lock recovery](#test-the-screen-lock).
5. Press Super+L and type a few dummy characters without pressing Enter. Move the pointer to the moon and away on each screen. The label should appear and disappear. Tab should highlight **Uspať**. Esc returns to the password. Click the moon on the second screen. On wake check the empty field and locked desktop. Press Tab and Enter to sleep again without unlocking. Wake and authenticate normally.

[The panel test](scripts/test-audio.sh) clicks both the text button and the moon icon on a private display without a system bus. The [private login service test](compositor/src/lock/suspend/worker/tests.rs) never contacts system logind. The [Smithay lock test](compositor/src/lock/tests.rs) checks the real lock acknowledgment, simulates a monitor change across sleep, then drives both lock-screen controls against a private login service. It saves the composed screens in `target/locked-suspend*.png`. The gallery includes `suspend`, `suspend-small` and `lock-error`. The composed startup failure is in `target/suspend-failed.png`.

### Test system-initiated sleep

After [sign-in](#sign-in-to-amelie), check `systemd-inhibit --list` for **Amélie**, `sleep` and `delay`. The [sleep monitor](docs/decisions/0077-system-sleep.md) uses the system's existing lid, dock and idle policy. Amélie can only delay sleep briefly. If the delay expires, is denied or logind is bypassed, the system can sleep before the last protected frame appears. Save work and keep the machine supervised during [#69](https://github.com/ziacik/amelie-desktop/issues/69) testing.

1. With harmless windows on two displays, request sleep through the system from outside the shell. If the system is configured to sleep on lid close, repeat using the lid. A dock can change the system's decision. No policy change is required.
2. Wake with one monitor disconnected. Expect a solid background or the lock screen on every returning display, including when you reconnect the monitor. Verify that only a fresh password unlocks. Check that the delay reappears in `systemd-inhibit --list`.
3. Repeat from an already locked desktop with a few dummy characters in the password field. Expect an empty field after wake. Try **Uspať** from the panel and from the lock screen, checking for a single sleep cycle without an extra delay from Amélie.

The [private service](compositor/src/lock/suspend/external/tests.rs) tests delay lifetime without accessing the system bus. `./scripts/test-video.sh` also checks the opaque guard in `target/external-sleep-guard.png` and verifies both explicit commands with that service.

### Test Show Desktop

Sign in to the [updated session](#sign-in-to-amelie) for [#26](https://github.com/ziacik/amelie-desktop/issues/26). Finish any drag and close Focus first.

1. Arrange overlapping windows across two monitors. Minimize one with Alt+F9. Leave a terminal active and the pointer over it.
2. Press Super+D and hold D briefly. All application windows disappear together. The panel stays usable and the [wallpaper](#test-the-wallpaper) keeps playing. Release Super first. Focus should stay closed. Click and scroll over the former terminal position and type a few letters without pressing Enter.
3. Press Super+D again. Check the original stacking, placement, monitors and keyboard focus. The terminal should contain no extra letters or scroll changes. The minimized window stays minimized until Alt+F8.
4. Run `foot sleep 15 &` in a terminal. Once the new window is visible, press Super+D and wait for it to close. The desktop should stay visible. Unplug an external monitor and press Super+D. Its windows should be reachable on the first remaining monitor.
5. Press Super+D, open Focus from the panel and press Esc. The windows stay hidden. Open Focus again and launch a new terminal. It should appear in front of the restored windows. Explicit window activation also ends Show Desktop.

### Check the daily wallpaper

For [#56](https://github.com/ziacik/amelie-desktop/issues/56), the [optional condition](session/ai-wallpaper.service.d/amelie-wait-desktop) is for an existing `ai-wallpaper.timer` and `ai-wallpaper.service` on a Wayland desktop with systemd 252 or newer. It keeps the original command, schedule and provider costs. If the timer catches up before login, wait for the user manager to publish a matching desktop and socket. Skip the occurrence if the local date changes first. Manual service starts bypass the wait.

To opt in, copy the two files from [the drop-in directory](session/ai-wallpaper.service.d) to `~/.config/systemd/user/ai-wallpaper.service.d/` and run `systemctl --user daemon-reload`. Check `systemctl --user show ai-wallpaper.service -p DropInPaths`. To opt out, remove just `30-amelie.conf` and `amelie-wait-desktop` from that directory and reload the user manager.

With the Amélie session running, Node, FFmpeg and ai-wallpaper installed, run `./scripts/test-wallpaper-user.sh`. This asks the user manager to check the condition and restore synthetic history under a temporary home. It leaves the timer and desktop selection alone. The [private playback test](compositor/src/wallpaper/tests.rs) simulates delayed readiness and checks moving pixels.

For the installed test, let the existing timer fire naturally. Check `systemctl --user show ai-wallpaper.timer -p LastTriggerUSec` and `systemctl --user show ai-wallpaper.service -p Result -p ExecMainStartTimestamp -p ExecMainExitTimestamp`. Expect one run after login, a changed active selection and moving wallpaper on the desktop. Check the decoder as described below. Keep service prompts, environment values and wallpaper history private. Avoid manually restarting the generator during verification.

### Test the wallpaper

Sign in to the updated **Amélie** session. The [supervisor](session/wallpaper) reads the active entry in `$XDG_CONFIG_HOME/ai-wallpaper/state.json` (by default `~/.config/ai-wallpaper/state.json`) at login and every two seconds. It only plays local files. The bundled picture works without ai-wallpaper.

Open a maximized terminal and tap Super. The [wallpaper behind Focus](docs/decisions/0039-focus-wallpaper.md) should remain visible and video should keep moving. Check that windows on other monitors stay visible. Press Esc and verify the terminal returns with its original size and keyboard focus. Repeat with a still image.

Focus and the [floating panel](docs/decisions/0051-focus-grid.md) prefer wgpu. With tiny-skia fallback, launcher and panel margins can hide the wallpaper. To check the actual video pixels behind Focus on a GPU with H.264 decoding, run `cargo build --locked -p amelie-desktop`, `./scripts/build-video.sh` and `XDG_RUNTIME_DIR=$(mktemp -d) cargo test --locked -p amelie-compositor --features standalone video_visible_through_focus -- --ignored`. This uses FFmpeg and a private runtime directory to isolate the launcher lock from the running session.

The installed desktop and lock screen use a still background if the player detects software rendering or decoding. During playback, check `cat "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY.amelie-video"` for a hardware decoder such as `hwdec-current=vaapi` on each output. Check CPU use with `ps -C amelie-video -o pid,pcpu,comm`.

To test GPU playback without logging out, run `./scripts/build-video.sh` then `cargo test --locked -p amelie-compositor --features standalone accelerated_playback_on_smithay -- --ignored --nocapture`. This requires FFmpeg, foot and a GPU with H.264 decoding. It uses three virtual outputs on a private socket.

1. For [#27](https://github.com/ziacik/amelie-desktop/issues/27), use `wallpaper history` and note the active entry. Choose an existing video with `wallpaper restore <id-prefix>`. Check that it loops silently and fills every display without stretching. Switch to a still and back without logging out. Restore the original selection afterwards.
2. Open Focus from the panel, type in a terminal and move a window between displays. The background stays behind all three and never takes focus. Repeat the [Super+D checks](#test-show-desktop) with video and still images.
3. Unplug and reconnect an external display. Check coverage on the remaining and returning outputs. Switch away to a VT and return. Check playback again after [suspend and resume](#test-suspend-and-resume).
4. Save work and log out. From another session check that the old session’s `amelie-video` or `amelie-still` process has exited. Keep personal paths and wallpaper history out of reports.

### Test brightness keys

Install `brightnessctl` on Manjaro, rerun `./scripts/standalone-session.sh install` and sign in to **Amélie**. Check [#37](https://github.com/ziacik/amelie-desktop/issues/37) with a terminal focused. Run `brightnessctl -m -c backlight info` and `brightnessctl -m -c leds -d '*kbd_backlight*' info` before and after each test.

1. Tap display brightness down and up. Check the physical display, the raw value and **Jas** in the panel. Each press changes 5% of the maximum rounded to a hardware step, clamped to 1 through maximum.
2. On supported hardware, use the keyboard light keys. Expect one raw step, **Klávesnica** and no change to the display. Hold the toggle and check that it switches only once. Press again to switch between off and maximum.
3. Hold each adjustment key. Check that the same indicator updates until release, disappears about 1.4 seconds later and leaves typing in the terminal. Try Super with a brightness key. Focus must stay closed.
4. Switch away from the session while holding an adjustment key, release it and return. Verify no further changes. On hardware without a keyboard light, or without write access, check that input stays responsive and no unconfirmed level appears. Restore the original levels.

See [brightness handling](docs/decisions/0029-brightness.md) for device selection and limitations.

### Test the pointer

Run `./scripts/standalone-session.sh install`, then sign in again to **Amélie**. Check [#21](https://github.com/ziacik/amelie-desktop/issues/21) with a native Wayland Firefox window and a terminal.

1. Expect one themed arrow on the desktop. Move over the Firefox address field and a link. Expect a text cursor and a pointing hand. Click to place the caret and check that the active point matches the image.
2. Hold Super and drag the window with the left button, then the right. Expect a closed hand while moving and a diagonal resize cursor while resizing. Release over the window, then move onto the desktop. The arrow should return.
3. In Firefox open `data:text/html,<body style="height:100vh;cursor:none">Hidden pointer</body>`. The pointer should disappear over the page and return on the desktop. Close the window while hovering the page and check again.
4. Move slowly and quickly across every monitor boundary in both directions. Stop at each corner and cross a boundary during a Super drag. Check for one continuous image, clipped at the outer edges, with no trails or second pointer.

See [pointer rendering](docs/decisions/0032-cursor.md) for theme selection and fallback behavior.

### Test screenshots

After [installing and signing in](#sign-in-to-amelie), use a native Wayland image editor and non-sensitive content for [#25](https://github.com/ziacik/amelie-desktop/issues/25). Keep the images local.

1. Press **Print**. When **Snímka je v schránke** appears, paste into the editor as a new image. Check orientation and colors. Repeat with two displays. Expect the sum of their widths and the taller height, with the outputs in desktop order.
2. Press **Shift+Print**. Drag outside the selection to draw across both displays. Drag inside to move it or use the eight handles to resize it. The arrow keys move one pixel, Shift+arrow moves ten. Click **Zachytiť** or press Enter. Paste and compare the dimensions with the badge. Check both sides of the seam. The pointer, tint, border, handles and toolbar must be absent.
3. Switch modes with Tab or the toolbar. In **Okno**, click the visible part of a partly covered window. Expect only that window when pasted, without raising it. In **Obrazovka**, click one monitor and confirm. Expect just that display.
4. Copy a word. Cancel the picker with Esc and paste the word. Repeat while disconnecting an external display during selection. The picker should close and the word should survive. Reopen the picker and check that its controls fit the remaining display.
5. Press Super+L during selection. Try both shortcuts while [locked](#test-the-screen-lock). Expect no picker or confirmation. Unlock and check the same word is still available.

The [private tests](compositor/src/screenshot/tests.rs) run in `./scripts/test-compositor.sh`. Compare `target/screenshot-montmartre.png` and `target/screenshot-confirmation.png` with the [approved references](docs/design/screenshots/README.md). A host desktop may reserve Print when running nested.

### Test screen sharing

After [installation and a fresh sign-in](#sign-in-to-amelie), use a native Wayland browser and non-sensitive content on two monitors for [#48](https://github.com/ziacik/amelie-desktop/issues/48). A shared monitor includes visible application windows and anything drawn inside them. Amélie keeps its [notification cards](#check-notifications) out of the stream. Only one session can share at a time.

If an application cannot offer a monitor after an update, check the public portal without capturing anything. Both commands should report `u 1` with the Amélie backend.

```sh
busctl --user --auto-start=no get-property org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.ScreenCast AvailableSourceTypes
busctl --user --auto-start=no get-property org.freedesktop.portal.Desktop /org/freedesktop/portal/desktop org.freedesktop.portal.ScreenCast AvailableCursorModes
```

Check `XDG_CURRENT_DESKTOP=Amelie` in the user service environment and the [portal configuration](session/amelie-portals.conf). A broker that was already running when the backend was installed may still be using its previous selection. Finish any portal dialogs and sharing sessions first. Running `systemctl --user restart xdg-desktop-portal.service` interrupts those requests. Repeat the two checks and reopen the application's chooser. Amélie does not restart this shared service automatically.

1. Open the [local test page](scripts/test-cast.html) in Firefox. Click **Vybrať obrazovku**, allow the browser to ask the operating system, then press Esc. Expect no preview. Use **Zrušiť** to check cancellation by pointer.
2. Try again. Click **Zdieľať** on the desired monitor or use Tab to move the outline and Ctrl+Enter to confirm. A bare Enter cannot grant access. Check that the preview follows a moving window on that monitor only. The pointer, chooser and **Zdieľaš · Zastaviť** control should stay out of the preview.
3. Click **Zastaviť** at the bottom of the shared monitor, including while a window covers it in fullscreen. Expect the live preview to disappear. Repeat and close the tab, then try disconnecting the external display and [locking](#test-the-screen-lock) while sharing. The stream must end each time. Reconnecting and unlocking must never restart it.
4. Repeat in a private browser call with a second participant or device. Verify the received image and all stop paths. Record browser version, display sizes and results without publishing screen content.

For automated checks, install GStreamer with `gst-launch-1.0` and the PipeWire plugin, GTK 3 and PyGObject, then run `./scripts/test-cast.sh`. A [GTK client](scripts/test-cast.py) calls the real portal and reads a restricted PipeWire connection. The [test](compositor/src/cast/tests.rs) uses a private bus, media server and two virtual outputs. Inspect `target/cast-choice.png` and `target/cast-stop.png`.

### Test clipboard text

After `./scripts/standalone-session.sh install`, sign in to **Amélie**. Open Firefox and GNOME Terminal from Focus. Keep both running for [#36](https://github.com/ziacik/amelie-desktop/issues/36).

1. Copy `Žltý kôň` from the Firefox address bar with Ctrl+C. Click the terminal and press Ctrl+Shift+V. Check the exact text without pressing Enter. Clear the prompt with Ctrl+U.
2. Type `Čučoriedka` at the prompt, select the word and press Ctrl+Shift+C. Use Alt+Tab to return to Firefox. Open Focus with Super and dismiss it with Esc. Press Ctrl+L then Ctrl+V. Expect only the new word.
3. Replace the sample and repeat with click and Alt+Tab exchanged. Close the source application. The desktop keeps no clipboard history. Report pass or failure without posting personal clipboard data.

### Test keyboard LEDs

After `./scripts/standalone-session.sh install`, sign in to **Amélie** and open a text editor. For [#39](https://github.com/ziacik/amelie-desktop/issues/39), record what each key types and whether its indicator lights and goes dark.

1. Toggle Caps Lock twice. After each press, type A without Shift. Expect `A` with the LED on and `a` with it off.
2. Toggle Num Lock twice. After each press, use keypad 1. Expect `1` with the LED on and End with it off. Check Scroll Lock too if the keyboard and layout support it.
3. With Caps Lock on, reconnect a keyboard or switch to another VT and back. Check that the indicator matches typing immediately. If two keyboards are connected, toggle on one and check both.

### Check sound settings

For [#49](https://github.com/ziacik/amelie-desktop/issues/49), use PipeWire, WirePlumber, `pw-dump` and `wpctl`. [Install and sign in](#sign-in-to-amelie) again. Open **Nastavenia** from the panel gear or press Super and type `nastavenia`. The [Settings window](src/settings.rs) controls the running audio server. For development, `target/debug/amelie-desktop settings` opens the same window and any changes affect your current session. The F2 gallery stays local to the example.

1. Pause playback and finish calls. Record the original input, output, levels and mute states with `wpctl status` and `wpctl get-volume` for `@DEFAULT_AUDIO_SINK@` and `@DEFAULT_AUDIO_SOURCE@`. Connect a second output. Open **Zvuk** and press Tab. Move the outline with the arrows. The check and **Vybrané** must stay with the original output until Enter. Confirm and compare the default in `wpctl status`. Start quiet playback on the default route to verify the physical output.
2. Tab to the slider. Use the arrows in one-point steps, drag with the mouse and press a hardware volume key. At 60% unmuted, one volume-up step should show 65% in Settings, the panel and the temporary bottom display. The outline stays on the slider. Tab to **Stíšiť výstup** and press Space. Verify the panel and `wpctl`.
3. Click **Mikrofón**, select a different available input and check the input slider and mute toggle independently. Disconnect the selected device. Verify that Settings follows the new default or shows a missing device. Restore the original devices, levels and mute states. Record the hardware route before and after the change without private identifiers.

Run `./scripts/test-audio.sh` for the [isolated check](compositor/src/standalone/controls/tests/settings.rs). It uses a private session bus, temporary home, policy manager, PipeWire server and four virtual devices. No hardware monitor runs. Compare `target/sound-browse.png`, `target/sound-volume.png` and `target/sound-microphone.png` with the [approved reference](docs/design/surfaces/README.md). The gallery includes wide, compact and offline states at both scales.

### Check network and Bluetooth

For [#50](https://github.com/ziacik/amelie-desktop/issues/50), open **Nastavenia** from the panel gear or Focus after [installing and signing in](#sign-in-to-amelie). Developers can run `target/debug/amelie-desktop settings` from an existing Wayland desktop. Both control **real system services**. Use a disposable hotspot and a spare Bluetooth device, keep an independent keyboard and mouse available, and finish calls and transfers first. Avoid these changes on a remote connection.

1. Open **Sieť**. Compare the current state to NetworkManager. Choose **Hľadať**. Highlight a known network with Tab and the arrows, press Enter, then Esc. The active network must stay the same. Select a test hotspot, type the password in the masked field and choose **Pripojiť**. Confirm that the active row and actual connectivity change. Try an invalid password on the test hotspot and check for failure without exposing the password.
2. Select the connected test network and confirm **Odpojiť**. The temporary profile should disappear. Reconnect using a saved profile and verify internet access. Check Wi-Fi off and on, plus an Ethernet cable if available. A radio block, offline state, missing service or authorization refusal should explain the problem and leave the other pages usable.
3. Open **Bluetooth**, turn on the adapter if needed and make the test device pairable. Choose **Hľadať**. Verify that **Zastaviť** ends this scan. Repeat and wait 20 seconds to check automatic stop. Select the device by name and address, choose **Spárovať** and cancel at the code prompt. It must remain unpaired. Repeat, compare both codes and confirm **Zhoduje sa** only on a match. For a keyboard, type the displayed code on that keyboard if prompted.
4. Verify the paired state, then test **Pripojiť** and **Odpojiť**. Compare with the actual device. Restore the original network, devices and radio states. Record outcomes without passwords, codes, SSIDs, device names or addresses. The [connection decision](docs/decisions/0069-connections.md) lists supported modes and limitations.

Run `./scripts/test-connections.sh` for the [isolated Settings exercise](compositor/src/standalone/controls/tests/settings/connections.rs). It supplies [synthetic services](scripts/test-connections.py) on a private D-Bus with a temporary home. Inspect `target/network-password.png`, `target/network-connected.png`, `target/bluetooth-discovery.png`, `target/bluetooth-confirm.png` and `target/bluetooth-paired.png`. No physical network or Bluetooth device is needed.

### Check Miracast projection

For [#60](https://github.com/ziacik/amelie-desktop/issues/60), use a Wi-Fi Direct adapter managed by NetworkManager, a Miracast receiver that accepts confirmation on the TV or projector, and the [screen sharing stack](#test-screen-sharing). Settings needs Python 3, PyGObject, GStreamer with the Python bindings, GstVideo, PipeWire, x264, the MPEG-TS muxer and RTP plugins. The [Linux job](.github/workflows/ci.yml) lists the Ubuntu test dependencies. On Manjaro the relevant packages include `python-gobject`, `gst-python`, `gst-plugin-pipewire`, `gst-plugins-base`, `gst-plugins-good`, `gst-plugins-bad` and `gst-plugins-ugly`.

1. Finish calls and transfers first. Use a local session and non-sensitive content. Note the existing network connectivity and audio output. Wi-Fi Direct can interrupt wireless access on adapters that cannot maintain both links. Do not rely on a remote session during this check.
2. Put the receiver in Miracast mode. Open **Nastavenia → Premietanie → Hľadať**. The 20-second countdown is the requested discovery interval. Previously known receivers can appear immediately. New ones should appear during the countdown. With the receiver off and no other results, expect an empty result after the final refresh. Turn the receiver back on and try **Hľadať znova**.
3. Check the name and address. Cancel at the warning and again at the monitor picker. Neither should start a connection. Try again, choose **Vybrať monitor**, select the intended monitor and confirm **Zdieľať**. Accept the request on the receiver if prompted. Receivers requiring PIN entry on the computer are unsupported. Keep the Settings page open.
4. Move a window from the unshared monitor to the shared one. Verify moving content on the TV only after the move. Check that sound still plays locally, the receiver is silent, and whether the original Wi-Fi still provides connectivity. If the receiver cannot connect, check local policy for inbound TCP 7236 on the dedicated P2P interface and the [format limits](docs/decisions/0070-miracast.md). Amélie does not install firewall rules.
5. Test **Zastaviť** on the monitor and in Settings. Repeat with receiver shutdown, removal of the shared monitor, lock and closing Settings. Expect the stream and temporary connection to end. Unlocking and reconnecting a display require new consent. Verify the original network and audio path afterwards. Record results without device identifiers, names, images or addresses.

Run `./scripts/test-projection.sh` for the [two-monitor test](compositor/src/standalone/controls/tests/settings/projection.rs) with [synthetic Wi-Fi Direct](scripts/test-projection-network.py) and a [loopback receiver](scripts/test-projection.py). The test additionally needs GTK 3 and the GStreamer libav decoder. Inspect `target/projection-search.png`, `target/projection-empty.png`, `target/projection-review.png`, `target/projection-live.png` and `target/projection-output.png`. On hosts with Bubblewrap and unprivileged user namespaces, `./scripts/test-projection.sh --isolated` also isolates the network and writes the images under `target/projection-check/`.

### Check notifications

After [sign-in](#sign-in-to-amelie) the desktop handles [#51](https://github.com/ziacik/amelie-desktop/issues/51) if no other service owns `org.freedesktop.Notifications`. Leave a text editor focused while a calendar reminder arrives. For a plain sample, start `sleep 4 && notify-send -a Kalendár -c appointment.reminder 'Stretnutie pred galériou' 'O 15 minút · Hlavný vchod'` in a terminal and switch to the editor.

1. Keep typing. The reminder appears at the top right of the active monitor. **×** dismisses it. **Odložiť o 5 minút** brings it back with the most recent text. An untouched reminder with the default timeout disappears after eight seconds.
2. **Otvoriť** is available only when the application supplies a default action. Use the counter to browse additional actions, then click the action label to choose one. The application decides what happens next. A plain message only offers dismissal and snooze.
3. Lock with Super+L before a reminder. Check that the lock screen reveals nothing and the reminder is presented after unlocking. While sharing a test monitor or taking a screenshot, verify that Amélie's reminder stays local. Content inside application windows remains visible.

For [#68](https://github.com/ziacik/amelie-desktop/issues/68), run `notify-send -t 5000 'Pripomienka' 'Prečítaj si túto správu.'` and point at the message within five seconds. Stay there for at least six seconds and move across the padding and buttons. The card stays open until you move off it and the remaining time elapses. Repeat without moving onto the card to check the original five-second timeout.

Run [`./scripts/test-notifications.sh`](scripts/test-notifications.sh) for an isolated trial with a private bus, two D-Bus clients and GTK using libnotify. It needs Python GI with GTK 3 and Notify 0.7, jq, D-Bus and software EGL. Compare `target/notification-{calendar,bright,busy,actions,locked}.png` with the [approved reminder](docs/design/surfaces/README.md).

### Check power profiles

For [#52](https://github.com/ziacik/amelie-desktop/issues/52), open the panel gear → **Napájanie** or run `target/debug/amelie-desktop settings` after a build. Battery and charger readings work independently of `power-profiles-daemon`.

1. Compare the percentage and state with the [panel and system battery](#test-battery-status). Check the system charger's `online` value under `/sys/class/power_supply/`. Unplug it, wait a few seconds and reconnect. External power can be present even when the battery is full or charging has paused.
2. With the profile service running, compare the choices with `powerprofilesctl list` and record `powerprofilesctl get`. Skip manual switching while an application holds a profile. A manual change can cancel that request.
3. Press Tab from **Napájanie** and use ↑ or ↓. The outline moves. **Aktívny** stays at the reported profile. Use Enter or Space to select a different available profile. Compare **Aktívny** with `powerprofilesctl get` again, then click the original profile to restore it. Check the result. A denied or unconfirmed request should show an explanation in Slovak.
4. On a computer without a battery, check the external power reading and available profiles. Without a profile service, expect the battery card and a message about unavailable profiles. No page action should lock or suspend the computer.

Run [`./scripts/test-connections.sh`](scripts/test-connections.sh) for an isolated service, including denied, delayed and unconfirmed writes, external changes, the legacy interface and a missing service. Inspect `target/power-{browse,refused,saver}.png`. [Supply fixtures](src/settings/power/tests.rs) cover charger and battery changes without unplugging hardware.

### Test audio keys

With WirePlumber running, rerun `./scripts/standalone-session.sh install` and sign in to **Amélie**. For [#38](https://github.com/ziacik/amelie-desktop/issues/38), compare `wpctl get-volume @DEFAULT_AUDIO_SINK@` and `wpctl get-volume @DEFAULT_AUDIO_SOURCE@` before and after each step. Pause playback and close calls before checking limits and microphone mute.

1. With a terminal focused, tap volume up and down. Expect steps of five percentage points within 0–100%. Hold each key. The panel updates until release. The bottom indicator disappears about 1.4 seconds later and typing stays in the terminal.
2. Hold speaker mute. Expect **Stíšené** once. Change volume while muted and check that mute stays on. Hold microphone mute and verify only the input changes. Press each key again and compare **Hlasitosť** and **Mikrofón zapnutý** with the reported states. A muted input shows **Mikrofón vypnutý**.
3. Switch the default output and check that only the new output changes on the next step. Switch away from the session while holding volume down, release it and return. Verify that repeating stopped. If a device is absent, its key must leave the desktop responsive without showing a successful change. Restore the original devices, levels and mute states.

See [audio handling](docs/decisions/0030-audio.md) for device selection and failure behavior.

### Test GNOME application activation

On a fresh **Amélie** login, open GNOME Terminal from Focus without importing any environment variables. Run `echo "$WAYLAND_DISPLAY"` and compare it with `systemctl --user show-environment | grep '^WAYLAND_DISPLAY='`. Both should name the current Amélie socket. Close the terminal and reopen it. Repeat after logout and login with a new socket, then verify that GNOME Terminal still opens in the fallback desktop. A nested trial must leave the host value unchanged. Run `systemd-run --user --wait --pipe --collect printenv XDG_CURRENT_DESKTOP XDG_SESSION_DESKTOP WAYLAND_DISPLAY` in Amélie. Expect `Amelie`, `amelie` and the current socket. See [activation lifetime](docs/decisions/0038-activation-desktop.md).

### Test touchpad input

In the updated **Amélie** session, test [touchpad settings](docs/decisions/0027-touchpad.md) with a physical mouse connected.

1. Tap a link with one, two and three fingers where supported. Expect left, right and middle click respectively. Double-tap text, hold the second tap and move to select. Lift and move again. Selection must stop changing.
2. On a page larger than the viewport, move two fingers vertically and horizontally. Content should follow the fingers. Check physical buttons and the unchanged mouse wheel direction. Repeat after reconnecting a touchpad and after switching to a VT and back.
3. For [#34](https://github.com/ziacik/amelie-desktop/issues/34), confirm Firefox reports Wayland in `about:support`. Repeat short and diagonal scrolls in Firefox and another native client. Change tabs, move between scrollable areas and Alt+Tab mid-gesture. Return and start a fresh gesture. If scrolling stalls, record the steps and whether the other client still scrolls. Compare pointer enter, leave, axis, axis_stop and frame events without sharing page content.

## Test Smithay on one monitor

This is a hardware trial for [#18](https://github.com/ziacik/amelie-desktop/issues/18). It opens one terminal without the panel, launcher or screen lock. Use trusted clients only. Keep GNOME available in GDM. Start with **one connected monitor**. For additional displays see [the hardware procedure](#test-three-physical-monitors).

On Manjaro, use a current Rust toolchain, `base-devel`, `pkgconf`, `wayland`, `libxkbcommon`, `mesa`, `libglvnd`, `libdrm`, `libinput`, `systemd-libs`, `libpipewire`, `seatd` (for libseat), `foot` and `wayland-utils`. Use the existing logind session. Run as your regular user.

1. Optionally run the checks below from the existing desktop. They read cached connector modes on seat0 and draw into a private GPU buffer. They do not switch display modes.

   ```sh
   cargo test --locked -p amelie-compositor --features standalone standalone::tests -- --include-ignored --nocapture
   ```

2. Run `cargo build --locked --release -p amelie-compositor --features standalone`. Save work, log out, sign in on a free virtual console and run `target/release/amelie-compositor --standalone` from the repository. This diagnostic has no login menu entry.
3. Expect a dark desktop, a themed pointer and a foot terminal. **Press a key within one minute**. The test exits if no client frame reaches the display within 15 seconds or no keyboard event arrives within 60 seconds. Use **Ctrl+Alt+Backspace** for emergency exit.
4. Type `echo amelie` and run `wayland-info`. Record the current output name, pixel size and refresh. Run `foot &`, move the pointer across both windows and click each in turn. Check typing, Alt+Tab and Super + left drag. Close the second terminal and type `exit` in the first. Expect to return to the console. Switch back to GDM and verify input and display recovery.
5. For a monitor advertising a lower rate at the same resolution, repeat with `target/release/amelie-compositor --standalone --refresh 60` (replace 60 with the supported whole Hz value). Check the actual rate, including fractional rates such as 59.94 Hz. Startup stops if no connected output can match the requested rate within 0.5 Hz at its preferred resolution. Omit the flag for the preferred mode.

## Test three physical monitors

Use the [same console diagnostic](#test-smithay-on-one-monitor). This trial supports outputs on the primary GPU, in connector order from left to right, top aligned at scale 1. It does not import GNOME profiles. The following checks still need real displays.

1. Connect three monitors before login. Start the diagnostic without a refresh override and press a key within the first minute. Check `wayland-info` for three outputs with distinct positions. Record their names, modes and refresh rates. Move the pointer across both boundaries.
2. Run `foot &`. Use Alt+Shift+Right to move the new terminal to the last output. Check clicking, typing and maximizing with Alt+F10. Minimize it with Alt+F9 and unplug that monitor.
3. Check that the other two displays still work. Press Alt+F8 and expect the window on the first display. Click and type in it. Reconnect the monitor, verify three outputs again and move the window back. Repeat the unplug with a visible window and expect it to move immediately.
4. Close the extra terminal and type `exit` in the original one. Verify GDM and the fallback session. Repeat with a supported lower refresh as above. Each matching monitor should use that rate. Others should keep their preferred modes. Record any mismatch.

## Wayland helper tests

The [Smithay playback test](compositor/src/wallpaper/tests.rs) uses a private socket, synthetic media and surfaceless EGL. With a terminal hidden by Super+D it checks pixels across three outputs, two loops, a pause in frame callbacks, output changes, decoder failure and logout. Run `./scripts/build-video.sh` then `cargo test --locked -p amelie-compositor playback_on_smithay -- --ignored` with FFmpeg and `foot` installed. CI also runs the [native clients](session/video) on a virtual output. [The lock test](compositor/src/lock/tests.rs) uses the same temporary PAM database as the virtual client test. It checks animated pixels, failed authentication, output changes, a locker crash and focus restoration. Run `dbus-run-session -- ./scripts/test-video.sh` after the project checks. On Manjaro, set `AMELIE_TEST_PAM_MATRIX=/usr/lib/pam_wrapper/pam_matrix.so` and `AMELIE_TEST_PAM_WRAPPER=/usr/lib/libpam_wrapper.so` for this command with `pam_wrapper` installed. Only test helpers receive the temporary PAM configuration.

## Development

```sh
./scripts/check.sh
```

Checks formatting, runs Clippy with warnings as errors, runs the test suite, builds the binary and renders `target/preview.png` with Iced's software renderer. The preview uses the local app catalogue, icons and clock. The check also renders the [gallery](#try-the-iced-gallery) twice and compares the PNGs byte for byte. No display server is needed. The standalone build checks also need the development libraries listed under [hardware testing](#test-smithay-on-one-monitor). Installation tests use temporary directories. Tests use the standard Linux utilities `gio` and `/usr/bin/touch`.

Keep the lockfile. The transitive dependency `iced_exdevtools 0.19.1` relies on the keyboard API of `winit-core 0.31.0-beta.2`.

## Scope of 0.1

The windowed preview uses `assets/montmartre.png`. The Wayland overlay uses whichever wallpaper is already set. The windowed prototype omits the dock, notification service and Settings. Before switching daily sessions, test panel placement, launcher focus, audio and Teams screen sharing on the target machine.

## License

Amélie uses the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE). It permits commercial use and redistribution subject to its terms and excludes Anthropic, PBC and related parties as defined in the license.

The bundled [Adwaita Sans subsets](assets/fonts/README.md) use the [SIL Open Font License 1.1](assets/fonts/OFL.txt).
