# Show Suspend on the native panel by default

Accepted · [#23](https://github.com/ziacik/amelie-desktop/issues/23) · Supersedes only the temporary opt-in in [ADR 0061](0061-guarded-suspend.md).

[ADR 0075](0075-suspend-from-lock.md) also offers the command while the desktop is locked.

[ADR 0077](0077-system-sleep.md) supersedes the separation of external sleep from locking. System lid policy remains independent.

## Rationale

Testing from a separate console hid the panel command from the people using the normal login entry. The owner chose to expose it during regular use while the physical wake-up checks remain open.

## Decision

[Start the private suspend channel](../../compositor/src/standalone.rs) before the installed desktop launches its panel. A restarted panel receives the same capability. Keep the command out of the preview, nested compositor and terminal diagnostic. Use the existing **Uspať** button or moon icon.

## Consequences

The [lock guard](../../compositor/src/lock/suspend.rs) still checks all active outputs and the current locker before a single non-interactive request. Failed checks keep the session locked and show a local warning. Screen lock, lid switches, power profiles and external suspend requests remain independent. [Physical suspend and resume](../../README.md#test-suspend-and-resume) still need evidence. The [isolated panel test](../../scripts/test-audio.sh) uses a missing system bus to verify both controls without suspending a machine.
