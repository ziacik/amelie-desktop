# Read system power and verify profile selection

Accepted · [#52](https://github.com/ziacik/amelie-desktop/issues/52) · Extends [ADR 0045](0045-battery.md) and [ADR 0067](0067-sound-settings.md)

## Rationale

An attached charger can coexist with a battery that is full or paused. A desktop computer can offer power profiles without a battery. The system can also change the selected profile independently of Settings.

## Decision

[Settings](../../src/settings/power.rs) reads the same first system battery as the panel. It reports external power from the online state of system supplies and keeps unknown values distinct from disconnected supplies. The two readings remain useful when the profile service is absent.

On page entry and periodically while visible, query the running [PowerProfiles service](https://upower.pages.freedesktop.org/power-profiles-daemon/gdbus-org.freedesktop.UPower.PowerProfiles.html). Fall back to the older `net.hadess.PowerProfiles` name when the current name is unavailable. Offer only advertised standard profiles. Distinguish an unavailable performance mode from a system that has reduced performance. Show a warning for application holds, which a manual change can release.

A click or explicit keyboard selection asks the [profile client](../../src/settings/power/profiles.rs) to recheck the service owner, choices, current profile, hold presence and limitations. Send a single property write to that owner. Keep the active marker on the last observed value until a fresh reading confirms the result. Bound each operation and read again on failure. Discard outdated responses on page changes. All of this runs outside the compositor.

## Consequences

The service owns policy, persistence and authorization. A concurrent change can still occur between a read and a write. Leaving the page cancels local work but cannot retract a request the service already received. Neither the panel's battery warning nor the lock and suspend controls depend on this page. Exercise [physical power changes](../../README.md#check-power-profiles) separately from the [private service tests](../../scripts/test-connections.sh).
