# Working on Amélie

## Resume in a fresh conversation

1. Read [vision](VISION.md), [roadmap](ROADMAP.md), [architecture](ARCHITECTURE.md) and [decisions](docs/decisions/README.md). For UI work read [design](DESIGN.md) and inspect approved references.
2. Check current master, local changes, recent commits, open issues and active pull requests. Preserve unrelated edits. Verify code before relying on old chat summaries.
3. Follow the user's issue or priority. For “pokračuj podľa plánu”, use the roadmap order and pick the first open task with satisfied prerequisites. Check for work already underway. Reuse an existing issue before opening another.
4. State the expected outcome and how to test it. Flag unusually complex compositor or concurrency work before implementation if higher reasoning effort would help.

## Constraints

- Never use Sway, i3 or their components, including in tests, CI and fallback scripts. Legacy references are tracked in [#3](https://github.com/ziacik/amelie-desktop/issues/3). Inspect scripts before running them.
- Target native Wayland and Smithay only. Add no XWayland dependency.
- Route all Amélie app launches and advertised desktop actions through the [shared launch path](docs/decisions/0060-app-launch.md). Revalidate the desktop file ID and keep one place for an optional policy check before activation. Preserve ordinary launches without a sandbox backend.
- Keep shell text in Slovak. Use shared Iced controls and approved tokens. Preserve immediate offline operation.
- Keep model calls off the compositor thread. Validate proposals through the same desktop actions as manual controls. Never grant a model arbitrary command execution.
- Follow project formatting and rustfmt. Use tabs where supported by the file format and formatter. Keep Cargo.lock and treat warnings as errors.

## Finish or hand off

- Add regression coverage for fixes. Run `./scripts/check.sh` for code changes and relevant integration tests. Compare UI renders with references. For docs check links, issue IDs and the diff.
- Update docs and record changed decisions in a new ADR with rationale and consequences. Mark any superseded decision.
- Link the issue in the commit. Deliver to `master` under the user's instructions without force pushing. Check the published diff and CI status.
- Close only after acceptance criteria pass. For missing hardware evidence leave the issue open with `needs-testing`, exact reproduction steps and expected results. Record the commit, checks, blockers and next action on unfinished work. Keep secrets and personal context out of public issues.
