# Architecture

## Current prototype

Rust and Iced render the launcher and panel. Smithay owns the [only login session](docs/decisions/0033-login-menu.md), including window activation, outputs and shortcuts. Layer-shell hosts overlays. The README documents current commands.

The [nested compositor](compositor/src/main.rs) runs in its own Wayland window. It serves native clients on a [separate socket](docs/decisions/0013-nested.md). The [shell](compositor/src/shell.rs) maps xdg toplevels on their first buffer, fits their [saved geometry](docs/decisions/0015-geometry.md) to the work area of each output and removes them on unmap or disconnect. Rendering and [pointer hit testing](compositor/src/input.rs) share the same surface origins, including offsets for client decorations. [Native popups](docs/decisions/0042-popups.md) share their parent’s stack position and output. An explicit grab routes keys to the top menu until dismissal. Clicks and [Alt release after browsing](docs/decisions/0052-switcher.md) dispatch `ActivateWindow` through the manual entry point. The [switcher](compositor/src/switcher.rs) composites live window surfaces over Iced cards without taking seat focus. [Alt+F4](docs/decisions/0044-close.md) asks the focused toplevel to close and leaves it interactive until the client unmaps it or disconnects. The [stack](docs/decisions/0014-stacking.md) records activation order. [Parented dialogs](docs/decisions/0048-dialogs.md) stay above their ancestors in the scene. Only explicit modality blocks parent input. [Super+D](docs/decisions/0035-show-desktop.md) hides the entire application stack from rendering and input while preserving placement and minimization. [Layer-shell](docs/decisions/0018-layers.md) places the panel and Focus above them. The panel reserves space and Focus temporarily takes keyboard input. A frontmost [fullscreen window](docs/decisions/0041-fullscreen.md) covers the panel on its output for both rendering and input. [Clipboard offers](docs/decisions/0031-clipboard.md) follow the same keyboard focus, including the return from Focus. See the [overlap test](README.md#run-the-nested-compositor).

[Manual screenshots](docs/decisions/0055-capture.md) use the same scene in a separate render pass. Smithay owns the selection geometry and the current PNG. An offline worker draws the [Iced controls](src/screenshot.rs) and encodes the image. No Wayland capture protocol is advertised to clients.

[System authorization](docs/decisions/0066-polkit-agent.md) uses one unprivileged [polkit listener](session/polkit/agent.c) in the installed login session. The [compositor](compositor/src/authorization.rs) isolates input and draws only display metadata and mask dots. The listener passes responses to the system authentication helper. Policy stays with polkit. This path is independent of the screen lock, Focus and the action dispatcher.

[Screen sharing](docs/decisions/0062-portal-sharing.md) uses the desktop portal in the installed session. A private [Iced chooser](src/cast.rs) authorizes one live output. The [renderer](compositor/src/cast.rs) reads the selected monitor only on demand. A worker sends frames through PipeWire. The clipboard and the action dispatcher have no access to the stream.

The [output layout](compositor/src/outputs.rs) publishes a Wayland output and a session handle per connected display. Windows keep local floating bounds. Rendering and input translate through the same screen origin and clip to the owning output. [Application title bars and resize handles](docs/decisions/0043-client-drags.md) share the Super drag path. During a resize, the committed window size determines the origin for drawing and hit testing. Moves across boundaries and Alt+Shift+Left or Right dispatch `MoveWindowToOutput`. Both backends share [removal and reconnection rules](docs/decisions/0020-outputs.md), including for minimized windows. The [pointer](docs/decisions/0032-cursor.md) follows seat focus. A client cursor can span outputs, with its hotspot in global coordinates and the image clipped to each frame. The [virtual trial](README.md#try-three-virtual-outputs) places three outputs inside one Winit window.

The [standalone trial](docs/decisions/0019-standalone.md) uses libseat, libinput and DRM/KMS on the primary GPU. The [hardware backend](compositor/src/standalone.rs) shares one renderer across outputs. Each has a GBM surface, a redraw flag and at most one outstanding page flip. On udev changes and seat resume it [matches connectors to controllers](compositor/src/standalone/monitors.rs) and reuses unchanged surfaces. The [console diagnostic](README.md#test-smithay-on-one-monitor) starts a terminal on the private socket. The [Smithay desktop](docs/decisions/0024-smithay-session.md) uses the same backend with a persistent panel, private launcher and separate logout channel. One worker handles [brightness](docs/decisions/0029-brightness.md) and [audio keys](docs/decisions/0030-audio.md) off the compositor thread and sends confirmed levels and mute states to the panel.

[Settings](docs/decisions/0067-sound-settings.md) is a regular Wayland window launched from the same desktop entry in Focus and the panel. Its [audio worker](src/settings/sound.rs) verifies the default, node identity and requested state through PipeWire and WirePlumber. The [volume display](compositor/src/volume.rs) uses a worker-rendered Iced image on the active output. It takes no input and stays out of screenshots and monitor streams.

The [power page](docs/decisions/0073-power-profiles.md) reads [system supplies](src/settings/power.rs) and [profiles](src/settings/power/profiles.rs) separately. It shares the panel's battery reader and the connection pages' [D-Bus owner checks](src/settings/bus.rs). Only a fresh service reading can move the active profile marker. Profile selection has no path to session lock or suspend.

[Desktop notifications](docs/decisions/0071-notifications.md) arrive on a dedicated session bus connection. The [queue](compositor/src/notifications/queue.rs) tracks owners, revisions, deadlines and snoozes. A [worker](compositor/src/notifications.rs) draws one card for the display pass. It never requests keyboard focus. A click can send an offered key to the original connection.

The [connection pages](docs/decisions/0069-connections.md) use the system bus on the Settings executor. [NetworkManager](src/settings/connections/wifi.rs) manages profiles and routes. [Bluetooth discovery](src/settings/connections/bluetooth.rs) and the [one-device pairing agent](src/settings/connections/pairing.rs) use separate BlueZ connections. The compositor handles neither Wi-Fi credentials nor pairing replies.

[Miracast](docs/decisions/0070-miracast.md) uses the same [monitor chooser](src/cast.rs). [Settings](src/settings/connections/projection.rs) checks the selected receiver again after portal approval and owns one temporary Wi-Fi Direct connection. [A child process](src/settings/connections/projection/worker.rs) reads the restricted PipeWire stream and sends video only over that link. Stopping either part ends projection.

The [panel](src/ui.rs) reserves 69 logical pixels including its top margin. It reads [system battery data](src/battery.rs) on its own three-second refresh. The [keyboard shortcut](compositor/src/input.rs) switches XKB groups in Smithay. The panel receives the current group and active window title through the reverse direction of its [private socket](compositor/src/focus.rs). See [battery reporting](docs/decisions/0045-battery.md) and [keyboard layouts](docs/decisions/0046-layouts.md).

The standalone compositor advertises [DMA-BUF feedback](docs/decisions/0037-wallpaper-gpu.md) and imports client buffers with its GLES renderer. The [wallpaper supervisor](session/wallpaper) watches the current local selection and runs one video or still client. An [optional user service condition](docs/decisions/0065-wallpaper-timer.md) waits for the desktop before a scheduled ai-wallpaper run. Each [background surface](docs/decisions/0034-wallpaper.md) belongs to one output and receives frame callbacks behind the application stack. A video commit schedules only that output. The input path and panel work area exclude the wallpaper.

In the installed session, [Super+L and Zamknúť](docs/decisions/0036-session-lock.md) immediately isolate the seat and replace the whole desktop scene with an opaque clear and private lock surfaces. The compositor checks completed page flips on every output before confirming the lock. The [locker](session/video/src/bin/amelie-lock/main.rs) plays its own copy of the selected wallpaper and verifies the current UID through PAM. The compositor retains the lock on client failure and restores focus only after authenticated unlock.

The [native panel](docs/decisions/0072-suspend-button.md) and [lock screen](docs/decisions/0075-suspend-from-lock.md) offer **Uspať**. On a locked seat the compositor withdraws keyboard focus and waits for the current client to confirm clearing partial input. The [suspend path](docs/decisions/0061-guarded-suspend.md) uses the same guard. The worker prepares a non-interactive logind request. Only the compositor can release it, once, after the current locker acknowledges the lock and every live output is protected. The guard stays in place on failure and after resuming.

A [system sleep monitor](docs/decisions/0077-system-sleep.md) enters the guard for any logind sleep preparation. It holds a bounded delay until the current guard has protected all active outputs. Only authentication matching the current keyboard focus can restore the desktop. Lid, dock and key policy stays with the system.

The [Iced theme](src/theme.rs) defines logical sizes, text roles, surface styles, motion and accent contrast. The [controls](src/controls.rs) share [keyboard and pointer actions](docs/decisions/0050-controls.md). Each surface owns its tab order. The [gallery](src/gallery.rs) runs independently of the desktop state. Its interactive mode can read the [same wallpaper samples](src/palette.rs) as the panel and Focus. [Fixed renders](docs/decisions/0049-gallery.md) bypass live inputs.

The preview and launcher render the same [Focus surface](src/ui/focus.rs). [Grid geometry](src/grid.rs) drives layout, arrow navigation and scrolling. A local [home ranking](src/catalog/home.rs) resolves pins and counts against visible XDG entries. [Context menus and drag targets](docs/decisions/0079-favorite-interactions.md) resolve a specific app, then [editing favorites](docs/decisions/0074-focus-pins.md) rechecks visibility and saves ordered IDs in the launcher. Preview edits last only for the life of the window. The [fixed field](docs/decisions/0051-focus-grid.md) searches the catalog and, in a compositor-launched Focus, [live windows](src/search.rs). Only explicit input enters the proposal flow.

The [private Focus channel](docs/decisions/0053-focus-search.md) carries window metadata and per-launcher handles. The [compositor](compositor/src/focus/preview.rs) resolves them against the live session. It draws permitted surface trees directly into visible card bounds, sharing the [Alt+Tab renderer](compositor/src/switcher.rs). The shell receives no preview pixels. Tab freezes the matching handles. A missing member invalidates the group until the user removes it.

## Target boundaries

| Owner | Responsibility |
| --- | --- |
| Smithay compositor | Own live windows, stacking, seat focus and outputs. Resolve handles at execution time. |
| Amélie UI | Render shared Iced controls, keyboard states, themes and motion. |
| Shell | Present Focus, panel, switcher, settings and prompts. Keep local search independent of provider latency. |
| Action dispatcher | Validate typed requests, authorize the caller, route to the owner and return observed results. |
| Optional agent | Translate explicit intent into proposals through a local or hosted provider. Run outside the compositor. |

The [amelie-actions crate](actions/src/lib.rs) defines the shared Rust contract. The [nested fixture](docs/decisions/0021-focus-fixture.md) and [optional Codex provider](docs/decisions/0023-focus-codex.md) share the same private channel per launcher. Only Focus talks to the model, asynchronously after a sharing review. Local discovery uses the manual dispatcher. A [structured provider answer](docs/decisions/0057-local-proposals.md) selects an operation and local search terms. The shell binds candidates to the snapshot taken when the user sent the request. Smithay resolves display preferences before review. [Conversation](docs/decisions/0058-focus-conversation.md) keeps questions and replies in the Focus process until reset or dismissal. Follow-ups review the exact transcript and use a plain text response path with no action parser. General IPC transport and provider SDKs remain open.

## Desktop action contract

| Operation | Inputs | Successful result |
| --- | --- | --- |
| ListApps | Authorized scope | Visible XDG IDs and local names |
| LaunchApp | Desktop file ID | GIO accepted the launch request |
| ListOutputs | Authorized scope | Session handles and names in layout order |
| ListWindows | Authorized scope | Session handles, app IDs and permitted titles |
| ActivateWindow | Window handle | Confirmed active handle and stacking change where needed |
| MoveWindowToOutput | Window and output handles | Confirmed destination |
| MaximizeWindow, MinimizeWindow | Window handle | Observed placement or hidden window |
| RestoreWindow | Window handle | Revealed previous placement or restored floating bounds |
| SnapLeft, SnapRight | Window handle | Observed left or right placement |

[Session handles](docs/decisions/0010-action-handles.md) expire with their objects. A title can help a person choose a window. It cannot authorize or uniquely identify a target.

1. Focus filters “fire” locally against permitted candidates. Enter activates a selected window or launches a selected app. Ctrl+N invokes an advertised new-window action. Tab can capture a group of live handles for a subsequent instruction. Never reselect by title. The contract below covers one target per operation. Group execution remains open.
2. A fixture planner first, then an optional provider, proposes a typed action. Only explicitly shared fields may cross the provider boundary. Prefer resolving opaque references locally.
3. The shell displays the exact target and permits cancellation. The dispatcher derives caller identity from the trusted entry point, checks the grant, session state and target lifetime, then consumes a one-use approval for the agent mutation.
4. The compositor performs the same operation as a manual activation. Report success only after focus and stacking agree. On stale target, denial or timeout show the actual state and allow a fresh selection. Never retry a mutation blindly.

The [resource owners](docs/decisions/0056-desktop-operations.md) recheck XDG visibility, seat state and live targets at execution. Each operation reports what its owner can confirm. The [shared launch path](src/catalog/actions.rs) resolves both ordinary launches and advertised actions by desktop file ID. A [manual relaunch](docs/decisions/0063-focus-relaunch.md) can restore a single minimized window after matching the service owner to the Wayland client. A client can commit new buffers after the compositor sets placement.

The [dispatcher](actions/src/dispatcher.rs) has separate manual and agent entry points. The shell controls discovery, title access and mutation independently. Apply the [approval lifecycle](docs/decisions/0012-approvals.md) at the point of execution.

For an [ordered plan](docs/decisions/0059-window-plans.md), the compositor expands local targets into exact steps and preserves the exclusive Focus surface while executing. Only the next mutation has an approval. A stop, failure or lost acknowledgment prevents further work.

The [fake desktop](actions/tests/desktop.rs) exercises the contract offline with `cargo test --locked -p amelie-actions`. It checks proposal names and targets, explicit selection among duplicate titles, focus and stacking, and stale handles after replacement or restart.

## Isolation and failure

The [document permission design](docs/decisions/0068-document-permissions.md) keeps search, local choice and opening in the trusted desktop. A planner can request one review. It receives no file handle, search result or authority to launch an app. Experiments use synthetic documents and a local model stub. Real document access stays disabled.

In the [nested exercise](README.md#try-the-offline-document-review), [Focus](src/recent.rs) asks Smithay to check the active seat before metadata access and again before launch. The [temporary collection](src/recent/documents.rs) owns a finite set of generated files and pins its directory. The one-use document grant travels alongside the dispatcher's app approval. The [shared launch path](src/catalog/actions.rs) rechecks the [recipient](src/catalog/sample.rs) against its original identity and hands one open descriptor to GIO. No filename is expanded into a command. Dismissing Focus releases the collection.

The [development provider](src/recent/planner.rs) is opt-in. The nested debug shell starts a cancellable offline process after reviewing the fixed question. A single bounded reply and a successful exit can advance only the current review. The [protocol test](scripts/codex-tools.py) checks the loopback requests before returning that reply. The ordinary account provider stays separate.

Treat model output, selected content and future MCP tool results as untrusted data. Deny unknown operations. Access to titles, files, clipboard, screenshots and external transmission needs separate scope. No ambient desktop capture. Expire pending requests on lock or revocation. Keep credentials, prompts, titles and document bodies out of diagnostics.

Test with a fake desktop and fake provider before a nested Wayland session. Cover rejection, replay, cancellation, provider failure and focus regressions. Real display hotplug and suspend require hardware evidence.
