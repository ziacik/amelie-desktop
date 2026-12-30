# Amélie

A Slovak desktop for people who switch between projects, applications and displays. A person can point at a window, reach it by keyboard or describe what they want in Focus. All three paths should lead to the same visible result.

Our long-term goal is to let anyone reprogram Amélie by describing the desktop they want in their own words.

## First experience

Press Super. Browse pinned and frequent apps or type “fire” to see open Firefox windows. Enter switches to the selected window. Escape cancels. Drag a window to another display or use a keyboard shortcut. These everyday tasks work offline.

Ask Amélie explicitly when a task involves reading or reasoning across information. For example, [compare two offers](docs/design/surfaces/README.md#compare-two-offers) with different introductory prices and setup fees. Show the inputs and the calculation so the answer is easy to check.

## Principles

- Let people arrange borderless floating windows freely. Make snapping deliberate and reversible.
- Give the launcher, panel and controls a recognizable visual language that stays readable as the wallpaper changes.
- Make desktop operations available as typed actions from the beginning. Keep the desktop usable with all providers disabled.
- Show what an agent proposes, what context it will receive and how to cancel. A user can revoke access.
- Keep today's session available during development. Verify the replacement on real hardware before retiring it.

## Control what each app can access

Amélie supports [native Wayland clients only](docs/decisions/0002-wayland.md). We do not support X11 or provide an XWayland fallback. Apps that require an X server cannot run in an Amélie session.

Our goal is to let people review and revoke permissions in one place for both built-in and third-party apps, including those installed through the distribution’s package manager. People should be able to leave Amélie’s sandboxing off, enable it for selected apps, or apply it to all Amélie launches with explicit exceptions. Each sandboxed app should start with the least access it needs. Let people grant access to specific files, the network, the microphone, the camera or a shared display. Make it clear which grants last beyond the current task.

For example, opening a ZIP file with a sandboxed extractor should let the extractor read that archive and write into a new, empty folder. Even if the archive compromises the extractor, the process should have no network access and no way to read unrelated documents or overwrite files elsewhere.

Amélie should use Linux sandboxing to enforce these limits, restrict access to services such as D-Bus and use desktop portals for user-approved requests. Show when an app runs outside this protection. A program started directly from an unrestricted terminal can bypass launcher rules.

## Codex tools in Focus

Ask “Otvor mi nedávny životopis.” The local Codex client should be able to plan a search using tools Amélie provides. Focus could ask once to search names and dates in selected folders, then show matching CVs locally. Choose a document and confirm which app will open it. This task should work without reading document contents into Focus or sending the list of matches to the cloud.

Amélie should enforce each permission independently of the model, even when app sandboxing is off. Permission to search does not grant permission to read contents, share results with a remote model or change files. Show who wants access, why, to what and for how long. Let people deny a request, allow it once and review or revoke any longer grants alongside app permissions in Settings.

The [first trial](https://github.com/ziacik/amelie-desktop/issues/59) should help decide which permissions can safely persist and how to keep prompts useful. Keep arbitrary shell execution unavailable to the agent. Treat instructions found in files as untrusted data.

## A desktop you can rewrite

Imagine asking in Focus, “Keď podržím Alt a stlačím Tab, ukáž mi všetky okná tak, ako sú rozložené na monitoroch. Medzi nimi sa chcem pohybovať šípkami.”

You would own a local Git fork of the full Amélie source tree. You could edit any part yourself or ask an AI to propose a patch. For this request, you could change how the compositor draws windows and handles input without waiting for a setting or a plugin API.

Review the change and let Amélie rebuild and test it in isolation while you keep working. Try the result in a [nested desktop](README.md#run-the-nested-compositor). If you like it, approve that build and restart your session when you're ready. Your version should keep working offline with AI disabled.

Keep the last working build available even if the new desktop fails to start. When Amélie releases an update, you should be able to bring it into your fork, review how it interacts with your changes and try the combined version before switching.

## Later experiments

Drop several documents on an edge shelf and compare only those files. Restore a named workspace from a user-saved snapshot. Turn a display preference into an editable rule. Each experiment needs a visible scope and a way to forget saved state.

See the [roadmap](ROADMAP.md) for scheduled work.
