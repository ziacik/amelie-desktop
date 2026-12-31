# Manage connections in Settings through NetworkManager and BlueZ

Accepted · [#50](https://github.com/ziacik/amelie-desktop/issues/50) · Extends [ADR 0067](0067-sound-settings.md)

## Rationale

NetworkManager owns profiles and routing. BlueZ owns pairing and discovery. An extra system agent or a shell command taking a password would create unnecessary authority or expose credentials. A normal Settings window can hold the user interaction and communicate with both services over the system bus, independently of Focus and the compositor.

## Decision

[Connection pages](../../src/settings/connections.rs) read the selected service on entry, periodically while idle and after a write. Pin its unique bus owner. Invalidate callbacks when leaving a page or changing the available targets. Recheck the owner, current device and requested action before applying a choice. Navigation, opening a review and cancelling it make no changes. Scan is explicit. All other changes require a separate confirmation. The UI shows observed state and bounds its waits.

### Networks

[NetworkManager](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.html) supplies connectivity and active connection objects. [Wi-Fi](../../src/settings/connections/wifi.rs) uses [access points reported by the adapter](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.Device.Wireless.html). Group each adapter's visible networks by name and security. Prefer its active access point, then the strongest signal. Include the adapter, object path, address, original SSID bytes and security in a pending join. Omit hidden, non-UTF-8 and misleading control-character names.

Read [GetSettings](https://networkmanager.dev/docs/api/latest/gdbus-org.freedesktop.NetworkManager.Settings.Connection.html) for candidate profiles without requesting secrets. Reuse an eligible profile by path and UUID. For a new open, OWE, WPA personal or SAE network, pass [typed settings](https://networkmanager.dev/docs/api/latest/nm-settings-dbus.html) directly to `AddAndActivateConnection2`. Limit the profile to the current account, disable autoconnect and request `persist=volatile`. Disconnecting discards this profile. A failed password should not turn into a permanent saved choice. Enterprise networks need a configured profile.

Use a secure Iced field and a redacted message type. Clear the last owned secret when dropped. The UI toolkit and D-Bus library can make temporary copies. No credential appears in command arguments, logging, desktop action messages or application files. A successful activation must match the new active connection on the selected interface.

### Bluetooth

Use the first powered [adapter](https://bluez.readthedocs.io/en/latest/adapter-api/) in object path order, falling back to the first adapter. Start discovery on its own connection for up to 20 seconds. Stop only that discovery session. Leaving the page releases the connection. Bind [device actions](https://bluez.readthedocs.io/en/latest/device-api/) to the adapter, device object, address and display name. Show paired and connected state separately.

Register a temporary [DisplayYesNo agent](https://bluez.readthedocs.io/en/latest/agent-api/) on the connection that calls `Pair`. Neither request default-agent status nor set trust. Check sender and device on every challenge. Compare a six-digit code locally, display a code for entry on the remote device or require explicit authorization for a code-free request. Each question starts on **Zrušiť**. A previous response cannot acknowledge a new question. Reject PIN entry on the computer and unrelated service authorization. Cancel and drop outstanding approvals on dismissal or timeout. Only the local Settings window can answer.

## Consequences

The [private exercise](../../scripts/test-connections.sh) can verify the bus contracts, rejection, masked input, cancellation and rendered state without operating hardware. The [physical checks](../../README.md#check-network-and-bluetooth) cover real routing, radio policy and pairing. A changed device or service may require a new selection. An operation already accepted by the service can still finish after a timeout. Settings reads the resulting state. Like other normal windows, visible receiver names and pairing codes can appear in screenshots or screen sharing.
