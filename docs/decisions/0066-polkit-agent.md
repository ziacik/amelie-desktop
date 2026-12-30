# Bind system authorization to the installed login session

Accepted · 2026-12-30 · [#64](https://github.com/ziacik/amelie-desktop/issues/64)

## Rationale

Pamac and Shelly delegate privileged operations to system services. Even with the authority installed, a graphical session needs a listener to ask the person at the keyboard. Running the application as root or weakening a system policy would give it more authority than it needs. The [screen lock](0036-session-lock.md) authenticates the current user for a different purpose. A polkit request can offer another account.

## Consequences

- The installed desktop starts one unprivileged [listener](../../session/polkit/agent.c) as a child. It resolves its own [login session](https://www.freedesktop.org/software/polkit/docs/latest/PolkitUnixSession.html) and registers a [PolkitAgentListener](https://www.freedesktop.org/software/polkit/docs/latest/PolkitAgentListener.html) on the system bus. Nested desktops and the console diagnostic never register. A missing authority or an existing agent leaves the desktop running. No fallback changes policy.
- Show a single request at a time. Offer only the Unix users supplied by the authority. Require a deliberate confirmation before starting [PolkitAgentSession](https://www.freedesktop.org/software/polkit/docs/latest/PolkitAgentSession.html). The authority decides policy and caching. The system helper performs authentication. Offer up to three explicit attempts within two minutes, subject to system limits.
- A [worker](../../compositor/src/authorization.rs) renders bounded metadata from a private pipe with the [shared Iced controls](../../src/authorization.rs). Reject a clipped action ID or account. Draw the card and mask dots only in the display pass. The card is never a window, Focus candidate, preview, capture or action. Keep the screen sharing stop button accessible.
- Withhold keyboard and pointer focus from clients. Send individual input events through a nonblocking pipe bound to the request and challenge. Only the listener assembles a response and it clears the buffer after use. Never put responses into arguments, logs, clipboard offers, model context or saved images.
- Cancel on lock, VT loss, output changes or logout. Reject requests on an inactive or locked seat. If the requester cancels or the listener disconnects during entry, intercept further typing until the person dismisses the notice. This avoids typing the rest into another app.
- A [private bus test](../../scripts/test-polkit.sh) substitutes the login lookup and authentication conversation only in its test executable. The optional Pamac test uses the installed client library with a private test daemon and checks that Esc results in a denial. The [installed check](../../README.md#check-system-authorization) requires a fresh login and an uncached request. Keep the package manager unprivileged and cancel before any transaction.
