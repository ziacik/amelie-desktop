# Amélie roadmap

[Vision](VISION.md) · [Decisions](docs/decisions/README.md) · [Architecture](ARCHITECTURE.md) · [Open issues](https://github.com/ziacik/amelie-desktop/issues)

## Resume here

M0 and M1 are complete. The owner approved the [Focus direction](docs/design/context/README.md), [visual system](DESIGN.md) and [desktop surfaces](docs/design/surfaces/README.md) in [#5](https://github.com/ziacik/amelie-desktop/issues/5). The [typed actions](actions/src/lib.rs) from [#6](https://github.com/ziacik/amelie-desktop/issues/6) have offline tests. The [dispatcher](actions/src/dispatcher.rs) enforces scoped grants and one-use approvals in [#7](https://github.com/ziacik/amelie-desktop/issues/7). The [nested Smithay compositor](README.md#run-the-nested-compositor) starts and stops in a host Wayland window in [#8](https://github.com/ziacik/amelie-desktop/issues/8). [Native terminals](README.md#run-the-nested-compositor) share the nested output and receive keyboard and pointer input in [#9](https://github.com/ziacik/amelie-desktop/issues/9). Clicks, Alt+Tab and typed activation share [one window stack](docs/decisions/0014-stacking.md) in [#10](https://github.com/ziacik/amelie-desktop/issues/10). [Floating geometry and edge snapping](docs/decisions/0015-geometry.md) in [#11](https://github.com/ziacik/amelie-desktop/issues/11) are complete for the nested compositor. Check physical output removal during [standalone testing](https://github.com/ziacik/amelie-desktop/issues/18). The [existing panel and Focus](docs/decisions/0018-layers.md) run on the nested output in [#12](https://github.com/ziacik/amelie-desktop/issues/12).

The [standalone Smithay trial](README.md#test-smithay-on-one-monitor) in [#18](https://github.com/ziacik/amelie-desktop/issues/18) is awaiting hardware checks. [Three virtual outputs](README.md#try-three-virtual-outputs) can be tested now. The [offline Focus trial](README.md#try-the-offline-focus-proposal) in [#13](https://github.com/ziacik/amelie-desktop/issues/13) exercises the preview on live windows. The [opt-in Codex provider](README.md#try-codex-with-chatgpt) in [#14](https://github.com/ziacik/amelie-desktop/issues/14) shares this preview. Next is the [M3 gallery](https://github.com/ziacik/amelie-desktop/issues/15).

## Milestones

| Stage | Exit condition |
| --- | --- |
| M0 · Foundations | Decisions and contribution rules are versioned. CI and wallpaper fallback run without excluded dependencies. |
| M1 · Identity | Owner selects a concept and the team records tokens and surface states. |
| M2 · Native desktop and actions | A nested session runs real clients. Direct window switching and arrangement work offline. Test the proposal and permission contract separately with a fixture and one optional provider. |
| M3 · Amélie UI | A deterministic gallery and shared controls reproduce the chosen direction in panel and Focus. Can overlap M2 after design selection. |
| M4 · Standalone session | GDM, input, displays, clipboard, drag and drop, lock, suspend, wallpapers, screenshots and screen sharing work on hardware. Retire Hyprland only after parity and rollback checks. |
| M5 · Daily use | Settings, networking, Bluetooth, sound, notifications and power management pass daily-use checks. Measure latency, memory and battery. |
| M6 · Workspace tools | Evaluate an edge shelf, opt-in project restore, contextual actions and editable automation rules. |

## Initial work queue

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
- [#17 Migrate panel and Focus to the shared controls](https://github.com/ziacik/amelie-desktop/issues/17)

### M4

- [#18 Validate a standalone session on Manjaro](https://github.com/ziacik/amelie-desktop/issues/18)

The [Smithay desktop](README.md#sign-in-to-amelie-smithay) has its own GDM entry for the panel and Focus. Verify login, application launch and logout on hardware. The first [separate GDM session](docs/decisions/0019-standalone.md) was reported working on one monitor. Automated tests cover moves, unplug, restore and reconnect on virtual outputs. Keep #18 open with `needs-testing` until the updated build passes the [physical checks](README.md#test-three-physical-monitors). Record startup, input, clean logout and fallback, a lower advertised refresh and three physical outputs including unplug and reconnect.

Expand M4 before hardware cutover. Later stages describe outcomes and carry no delivery dates.
