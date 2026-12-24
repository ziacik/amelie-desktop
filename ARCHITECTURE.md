# Architecture

## Current prototype

Rust and Iced render the launcher and panel. The windowed preview is separate from the installed Hyprland session. Layer-shell hosts overlays. Session-specific bindings and helpers currently manage window activation, outputs and shortcuts. The README documents current commands.

## Target boundaries

| Owner | Responsibility |
| --- | --- |
| Smithay compositor | Own live windows, stacking, seat focus and outputs. Resolve handles at execution time. |
| Amélie UI | Render shared Iced controls, keyboard states, themes and motion. |
| Shell | Present Focus, panel, switcher, settings and prompts. Keep local search independent of provider latency. |
| Action dispatcher | Validate typed requests, authorize the caller, route to the owner and return observed results. |
| Optional agent | Translate explicit intent into proposals through a local or hosted provider. Run outside the compositor. |

These are responsibilities. Crate layout, IPC transport and provider SDKs remain open.

## First action contract

| Operation | Inputs | Successful result |
| --- | --- | --- |
| ListWindows | Authorized scope | Session handles and permitted metadata |
| ActivateWindow | Window handle | Confirmed active handle and stacking change where needed |
| MoveWindowToOutput | Window and output handles | Confirmed destination |

Handles expire with their objects. A title can help a person choose a window. It cannot authorize or uniquely identify a target.

1. Focus filters “fire” locally against permitted candidates. Enter activates the selected match. Tab can capture a group of live handles for a subsequent instruction. Never reselect by title. The contract below covers one target per operation. Group execution remains open.
2. A fixture planner first, then an optional provider, proposes a typed action. Only explicitly shared fields may cross the provider boundary. Prefer resolving opaque references locally.
3. The shell displays the exact target and permits cancellation. The dispatcher derives caller identity from the trusted entry point, checks the grant, session state and target lifetime, then consumes a one-use approval for the agent mutation.
4. The compositor performs the same operation as a manual activation. Report success only after focus and stacking agree. On stale target, denial or timeout show the actual state and allow a fresh selection. Never retry a mutation blindly.

## Isolation and failure

Treat model output, selected content and future MCP tool results as untrusted data. Deny unknown operations. Access to titles, files, clipboard, screenshots and external transmission needs separate scope. No ambient desktop capture. Expire pending requests on lock or revocation. Keep credentials, prompts, titles and document bodies out of diagnostics.

Test with a fake desktop and fake provider before a nested Wayland session. Cover rejection, replay, cancellation, provider failure and focus regressions. Real display hotplug and suspend require hardware evidence.
