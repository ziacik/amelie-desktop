# Amélie roadmap

[Prehľad funkcií](docs/FUNKCIE.md) · [Vision](VISION.md) · [Decisions](docs/decisions/README.md) · [Architecture](ARCHITECTURE.md) · [Open issues](https://github.com/ziacik/amelie-desktop/issues)

## Resume here

M0 and M1 are complete. The owner approved the [Focus direction](docs/design/context/README.md), [visual system](DESIGN.md) and [desktop surfaces](docs/design/surfaces/README.md) in [#5](https://github.com/ziacik/amelie-desktop/issues/5). The [typed actions](actions/src/lib.rs) from [#6](https://github.com/ziacik/amelie-desktop/issues/6) have offline tests. The [dispatcher](actions/src/dispatcher.rs) enforces scoped grants and one-use approvals in [#7](https://github.com/ziacik/amelie-desktop/issues/7). The [nested Smithay compositor](README.md#run-the-nested-compositor) starts and stops in a host Wayland window in [#8](https://github.com/ziacik/amelie-desktop/issues/8). [Native terminals](README.md#run-the-nested-compositor) share the nested output and receive keyboard and pointer input in [#9](https://github.com/ziacik/amelie-desktop/issues/9). Clicks, Alt+Tab and typed activation share [one window stack](docs/decisions/0014-stacking.md) in [#10](https://github.com/ziacik/amelie-desktop/issues/10). [Floating geometry and edge snapping](docs/decisions/0015-geometry.md) in [#11](https://github.com/ziacik/amelie-desktop/issues/11) are complete for the nested compositor. Check physical output removal during [standalone testing](https://github.com/ziacik/amelie-desktop/issues/18). The [existing panel and Focus](docs/decisions/0018-layers.md) run on the nested output in [#12](https://github.com/ziacik/amelie-desktop/issues/12).

Test Smithay with the [console diagnostic](README.md#test-smithay-on-one-monitor) or try [three virtual outputs](README.md#try-three-virtual-outputs) in a nested window. The [offline Focus trial](README.md#try-the-offline-focus-proposal) in [#13](https://github.com/ziacik/amelie-desktop/issues/13) exercises the preview on live windows. The [opt-in Codex provider](README.md#try-codex-with-chatgpt) in [#14](https://github.com/ziacik/amelie-desktop/issues/14) shares this preview.

The [installed session](README.md#sign-in-to-amelie) supports Super, [touchpad input](README.md#test-touchpad-input) including [Firefox scrolling #34](https://github.com/ziacik/amelie-desktop/issues/34), [GNOME application activation](README.md#test-gnome-application-activation) ([#35](https://github.com/ziacik/amelie-desktop/issues/35)), [brightness](README.md#test-brightness-keys), [audio keys](README.md#test-audio-keys) and [clipboard text](README.md#test-clipboard-text). Verify [keyboard LEDs #39](https://github.com/ziacik/amelie-desktop/issues/39) against [typing on hardware](README.md#test-keyboard-leds). The [native cursor #21](https://github.com/ziacik/amelie-desktop/issues/21) awaits [physical checks](README.md#test-the-pointer). Verify [wallpaper #27](https://github.com/ziacik/amelie-desktop/issues/27) and [Show Desktop #26](https://github.com/ziacik/amelie-desktop/issues/26) together on hardware using the [playback](README.md#test-the-wallpaper) and [Super+D](README.md#test-show-desktop) checks. The panel and [lock screen #67](https://github.com/ziacik/amelie-desktop/issues/67) offer [suspend #23](README.md#test-suspend-and-resume). Test [system-initiated sleep #69](README.md#test-system-initiated-sleep) on a laptop. Verify a physical wake-up and the [lock checks](README.md#test-the-screen-lock) for [#22](https://github.com/ziacik/amelie-desktop/issues/22).

Check [battery status #24](https://github.com/ziacik/amelie-desktop/issues/24) with a [charger](README.md#test-battery-status) and [Super+Space #47](https://github.com/ziacik/amelie-desktop/issues/47) with [Slovak QWERTY](README.md#test-slovak-input) in the updated session. Check both indicators in the [new panel](README.md#test-the-d2-launcher-and-panel).

[Print Screen #25](https://github.com/ziacik/amelie-desktop/issues/25) has [native paste tests](compositor/src/screenshot/tests.rs). Verify [capture, monitor changes and lock on hardware](README.md#test-screenshots).

[Screen sharing #48](https://github.com/ziacik/amelie-desktop/issues/48) has [private portal and PipeWire tests](scripts/test-cast.sh). Verify an [installed browser call](README.md#test-screen-sharing), including stopping, lock and unplugging. For [Miracast #60](https://github.com/ziacik/amelie-desktop/issues/60) verify [a real TV or projector](README.md#check-miracast-projection) after the [loopback test](scripts/test-projection.sh).

## Proposed implementation order

The owner confirmed [native fullscreen #40](https://github.com/ziacik/amelie-desktop/issues/40) in the installed session. Verify [native popups #41](https://github.com/ziacik/amelie-desktop/issues/41) with [Firefox extension panels and context menus](README.md#test-native-popups) after signing in to the updated session.

Verify [client-initiated move and resize #42](https://github.com/ziacik/amelie-desktop/issues/42) with [Firefox and GTK](README.md#test-native-move-and-resize) in the updated session. Check [Alt+F4 #43](https://github.com/ziacik/amelie-desktop/issues/43) with an [unsaved document](README.md#test-altf4). Verify [parented dialogs #44](https://github.com/ziacik/amelie-desktop/issues/44) with the [GTK file chooser](README.md#test-native-dialogs). Preserve Super drags and leave compositor borders and future window controls open.

The [shared Iced theme and gallery #15](https://github.com/ziacik/amelie-desktop/issues/15) and [keyboard-accessible controls #16](https://github.com/ziacik/amelie-desktop/issues/16) support [offline review at two scales](README.md#try-the-iced-gallery). Verify the [D2 Focus grid and panel #17](https://github.com/ziacik/amelie-desktop/issues/17) in the [installed session](README.md#test-the-d2-launcher-and-panel). Check the [Alt+Tab preview #28](https://github.com/ziacik/amelie-desktop/issues/28) with [three overlapping windows](README.md#test-the-window-switcher). Verify [local app and window search #29](https://github.com/ziacik/amelie-desktop/issues/29) with [duplicate titles and a closing selection](README.md#test-local-window-search). [Typed operations #30](https://github.com/ziacik/amelie-desktop/issues/30) have [offline and native checks](README.md#test-typed-desktop-actions). [General desktop proposals #31](https://github.com/ziacik/amelie-desktop/issues/31) resolve [targets locally](README.md#test-desktop-proposals). [Conversation in Focus #32](https://github.com/ziacik/amelie-desktop/issues/32) shows the [complete text before each send](README.md#ask-a-question-in-focus). [Multi-step requests #33](https://github.com/ziacik/amelie-desktop/issues/33) support [reviewing, stopping and checking an ordered plan](README.md#test-a-window-plan).

Prioritize daily use in Amélie across milestone boundaries. Check each change in the installed session. Use [hardware validation #18](https://github.com/ziacik/amelie-desktop/issues/18) for background and track [provider acceptance #14](https://github.com/ziacik/amelie-desktop/issues/14) separately.

1. **Input** · [Super opens Focus #19](https://github.com/ziacik/amelie-desktop/issues/19) → [Touchpad taps and natural scrolling #20](https://github.com/ziacik/amelie-desktop/issues/20) → [Brightness keys #37](https://github.com/ziacik/amelie-desktop/issues/37) → [Volume and mute keys #38](https://github.com/ziacik/amelie-desktop/issues/38) → [Clipboard text #36](https://github.com/ziacik/amelie-desktop/issues/36) → [Native cursor #21](https://github.com/ziacik/amelie-desktop/issues/21)
2. **Desktop** · [Animated wallpapers #27](https://github.com/ziacik/amelie-desktop/issues/27) → [Show desktop with Super+D #26](https://github.com/ziacik/amelie-desktop/issues/26)
3. **Laptop essentials** · [Battery status #24](https://github.com/ziacik/amelie-desktop/issues/24) → [Keyboard layout #47](https://github.com/ziacik/amelie-desktop/issues/47) → [Screen lock #22](https://github.com/ziacik/amelie-desktop/issues/22) → [Safe suspend and resume #23](https://github.com/ziacik/amelie-desktop/issues/23) → [Suspend from the lock screen #67](https://github.com/ziacik/amelie-desktop/issues/67) → [Protect the session on external suspend #69](https://github.com/ziacik/amelie-desktop/issues/69)
4. **Wayland application compatibility** · [Move and resize #42](https://github.com/ziacik/amelie-desktop/issues/42) → [Alt+F4 #43](https://github.com/ziacik/amelie-desktop/issues/43) → [Parented dialogs #44](https://github.com/ziacik/amelie-desktop/issues/44)
5. **Panel and Focus** · [Theme and gallery #15](https://github.com/ziacik/amelie-desktop/issues/15) → [Accessible controls #16](https://github.com/ziacik/amelie-desktop/issues/16) → [D2 grid and panel #17](https://github.com/ziacik/amelie-desktop/issues/17) → [Alt+Tab preview #28](https://github.com/ziacik/amelie-desktop/issues/28) → [Local app and window search #29](https://github.com/ziacik/amelie-desktop/issues/29)
6. **Screenshots** · [Print Screen #25](https://github.com/ziacik/amelie-desktop/issues/25)
7. **Codex** · [Typed app and window actions #30](https://github.com/ziacik/amelie-desktop/issues/30) → [General desktop proposals #31](https://github.com/ziacik/amelie-desktop/issues/31) → [Conversational answers #32](https://github.com/ziacik/amelie-desktop/issues/32) → [Multi-step requests #33](https://github.com/ziacik/amelie-desktop/issues/33)
8. **Screen sharing** · [Portal and PipeWire #48](https://github.com/ziacik/amelie-desktop/issues/48)
9. **Daily-use fixes** · [Restore minimized Nautilus on relaunch from Focus #55](https://github.com/ziacik/amelie-desktop/issues/55) ([relaunch test](README.md#test-reopening-files)) → [Find Pamac in Focus #63](https://github.com/ziacik/amelie-desktop/issues/63) ([catalog test](README.md#find-pamac-in-focus)) → [Detect Amélie when the systemd timer runs ai-wallpaper #56](https://github.com/ziacik/amelie-desktop/issues/56) ([timer check](README.md#check-the-daily-wallpaper)) → [Confirm system permissions for Pamac and Shelly with polkit #64](https://github.com/ziacik/amelie-desktop/issues/64) ([session check](README.md#check-system-authorization))
10. **Daily use (M5)** · [Settings and sound #49](https://github.com/ziacik/amelie-desktop/issues/49) ([sound checks](README.md#check-sound-settings)) → [Network and Bluetooth #50](https://github.com/ziacik/amelie-desktop/issues/50) ([connection checks](README.md#check-network-and-bluetooth)) → [Project a monitor to a Miracast TV or projector #60](https://github.com/ziacik/amelie-desktop/issues/60) ([receiver checks](README.md#check-miracast-projection)) → [Mirror a monitor to a Chromecast receiver over the local network #71](https://github.com/ziacik/amelie-desktop/issues/71) → [Notifications #51](https://github.com/ziacik/amelie-desktop/issues/51) ([notification checks](README.md#check-notifications)) → [Power profiles #52](https://github.com/ziacik/amelie-desktop/issues/52) ([power checks](README.md#check-power-profiles)) → [Pin and unpin favorite apps in Focus #62](https://github.com/ziacik/amelie-desktop/issues/62) ([favorites checks](README.md#check-focus-favorites)) → [Application icons matching the active surface #75](https://github.com/ziacik/amelie-desktop/issues/75) → [Edit favorites by context menu or dragging #74](https://github.com/ziacik/amelie-desktop/issues/74) → [Try Amélie without minimization and simplify window shortcuts #72](https://github.com/ziacik/amelie-desktop/issues/72) → [Choose a design and switch between running apps #61](https://github.com/ziacik/amelie-desktop/issues/61) → [Evaluate fuzzy search in Focus #58](https://github.com/ziacik/amelie-desktop/issues/58) → [Latency, memory and battery #53](https://github.com/ziacik/amelie-desktop/issues/53)
11. **Workspace tools (M6)** · [Evaluate scoped options #54](https://github.com/ziacik/amelie-desktop/issues/54) → [Explore AI wallpaper generation and regeneration from Focus #57](https://github.com/ziacik/amelie-desktop/issues/57)

Multi-step requests require #31.

### M5 · Codex tools in Focus

After [Settings #49](https://github.com/ziacik/amelie-desktop/issues/49), take up [scoped Codex tools #59](https://github.com/ziacik/amelie-desktop/issues/59). Start with the [permission design](VISION.md#codex-tools-in-focus). Trace what leaves the device, test which limits Amélie can enforce and record the decision before enabling tools. Evaluate Codex App Server and MCP separately. Split out implementation issues as the design develops.

First try finding and opening a recent CV with synthetic files. Verify that denying access stops the search, ambiguous matches stay local and a replaced file cannot inherit approval. Keep the existing provider restrictions wherever isolation remains unproven.

[Permission decision](docs/decisions/0068-document-permissions.md) → [Offline document trial #65](https://github.com/ziacik/amelie-desktop/issues/65) ([try it](README.md#try-the-offline-document-review)) → [Isolated client trial #66](https://github.com/ziacik/amelie-desktop/issues/66) ([try it](README.md#try-the-isolated-codex-example)). Keep access to real documents disabled throughout these trials.

### Paused

- [XDG activation #45](https://github.com/ziacik/amelie-desktop/issues/45). Revisit when a specific workflow needs a focus handoff. Opening a link alone may not mean the user wants to switch applications.
- [Drag and drop #46](https://github.com/ziacik/amelie-desktop/issues/46). Revisit when a daily workflow needs it.

## Milestones

| Stage | Exit condition |
| --- | --- |
| M0 · Foundations | Decisions and contribution rules are versioned. CI and wallpaper fallback run without excluded dependencies. |
| M1 · Identity | Owner selects a concept and the team records tokens and surface states. |
| M2 · Native desktop and actions | A nested session runs real clients. Direct window switching and arrangement work offline. Test the proposal and permission contract separately with a fixture and one optional provider. |
| M3 · Amélie UI | A deterministic gallery and shared controls reproduce the chosen direction in panel and Focus. Can overlap M2 after design selection. |
| M4 · Standalone session | GDM, input, displays, clipboard, drag and drop, lock, suspend, wallpapers, screenshots and screen sharing work on hardware. Keep one [Amélie login entry](docs/decisions/0033-login-menu.md). |
| M5 · Daily use | Settings, networking, Bluetooth, sound, notifications and power management pass daily-use checks. Manage favorites inside Focus and switch between running apps while keeping the bottom edge free. Verify live monitor mirroring on both Miracast and Chromecast receivers. Measure latency, memory and battery. |
| M6 · Workspace tools | Evaluate an edge shelf, opt-in project restore, contextual actions and editable automation rules. |

## Long-term direction

[A desktop you can rewrite](VISION.md#a-desktop-you-can-rewrite) has no scheduled milestone yet. Demonstrate a change to the compositor's source requested in Focus. Build and test it in isolation, then let the user try it in a nested desktop and approve the build for the next session. Verify that the user can recover the previous build from outside a broken session and retain local changes across an upstream update.

## Original milestone issues

### M0

- [#3 Remove prohibited dependencies from CI and wallpaper fallback](https://github.com/ziacik/amelie-desktop/issues/3)

### M1

- [#2 Compare three visual directions for Focus](https://github.com/ziacik/amelie-desktop/issues/2)
- [#4 Specify the selected visual system](https://github.com/ziacik/amelie-desktop/issues/4)
- [#5 Design desktop surfaces and action confirmation states](https://github.com/ziacik/amelie-desktop/issues/5)

### M2

- [#6 Define typed desktop actions and results in Rust](https://github.com/ziacik/amelie-desktop/issues/6)
- [#7 Enforce scoped permissions for agent requests](https://github.com/ziacik/amelie-desktop/issues/7)
- [#8 Start a nested Smithay compositor](https://github.com/ziacik/amelie-desktop/issues/8)
- [#9 Map a native Wayland client and route input](https://github.com/ziacik/amelie-desktop/issues/9)
- [#10 Unify focus and stacking for overlapping windows](https://github.com/ziacik/amelie-desktop/issues/10)
- [#11 Implement floating geometry and edge snapping](https://github.com/ziacik/amelie-desktop/issues/11)
- [#12 Host the existing panel and Focus on layer-shell](https://github.com/ziacik/amelie-desktop/issues/12)
- [#13 Preview a Slovak window action in Focus offline](https://github.com/ziacik/amelie-desktop/issues/13)
- [#14 Connect one opt-in model to the Focus action preview](https://github.com/ziacik/amelie-desktop/issues/14)

### M3

- [#15 Build shared Iced theme tokens and a component gallery](https://github.com/ziacik/amelie-desktop/issues/15)
- [#16 Implement keyboard-accessible controls](https://github.com/ziacik/amelie-desktop/issues/16)
- [#17 Replace the carousel with the approved D2 Focus grid and migrate the panel](https://github.com/ziacik/amelie-desktop/issues/17)

### M4

- [#18 Validate a standalone session on Manjaro](https://github.com/ziacik/amelie-desktop/issues/18)

The [Amélie session](README.md#sign-in-to-amelie) starts the panel and Focus from a single GDM entry. Verify login, application launch and logout on hardware. The first [separate GDM session](docs/decisions/0019-standalone.md) was reported working on one monitor. Automated tests cover moves, unplug, restore and reconnect on virtual outputs. Repeat the [physical checks](README.md#test-three-physical-monitors) when changing scanout or input. Record startup, input, clean logout and fallback, a lower advertised refresh and three physical outputs including unplug and reconnect.

Later stages describe outcomes and carry no delivery dates.
