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

## A desktop you can rewrite

Imagine asking in Focus, “Keď podržím Alt a stlačím Tab, ukáž mi všetky okná tak, ako sú rozložené na monitoroch. Medzi nimi sa chcem pohybovať šípkami.”

You would own a local Git fork of the full Amélie source tree. You could edit any part yourself or ask an AI to propose a patch. For this request, you could change how the compositor draws windows and handles input without waiting for a setting or a plugin API.

Review the change and let Amélie rebuild and test it in isolation while you keep working. Try the result in a [nested desktop](README.md#run-the-nested-compositor). If you like it, approve that build and restart your session when you're ready. Your version should keep working offline with AI disabled.

Keep the last working build available even if the new desktop fails to start. When Amélie releases an update, you should be able to bring it into your fork, review how it interacts with your changes and try the combined version before switching.

## Later experiments

Drop several documents on an edge shelf and compare only those files. Restore a named workspace from a user-saved snapshot. Turn a display preference into an editable rule. Each experiment needs a visible scope and a way to forget saved state.

See the [roadmap](ROADMAP.md) for scheduled work.
