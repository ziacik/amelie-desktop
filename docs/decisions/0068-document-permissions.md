# Keep document choice and opening inside Focus

Accepted for the **synthetic trial only** · [#59](https://github.com/ziacik/amelie-desktop/issues/59) · Extends [one-time sharing](0057-local-proposals.md), [app launch](0060-app-launch.md) and [Settings](0067-sound-settings.md)

## Why

“Otvor mi nedávny životopis.” needs a local decision about recent files and a second decision about the receiving app. A planner can request the first decision without knowing which files exist. A name, path, match count, preview or error can disclose personal information.

## Compare the clients

We generated the stable and experimental schemas from Codex CLI 0.172.0 and used a local Responses stub inside a separate network and mount namespace. No login, host home, service bus, display or outside connection was present.

- The existing [exec provider](../../src/provider.rs) produces a bounded proposal after sharing review. With shell and integrations disabled, the test client still advertised image viewing, goals and a user question. Explicitly turn off image viewing, image generation and goals. In the trial, only the question remained in exec. A flag controls what this version advertises. It cannot establish process isolation.
- [App Server](https://developers.openai.com/codex/app-server/) has distinct command, file-change and permission approval requests. The installed experimental schema also has `thread/start.dynamicTools` and `item/tool/call`. In the test, a dynamic call reached the client under read-only permissions and approval policy `never`. Its returned text appeared in the next request. We choose a single, argument-free request for a local review and reject other callbacks. Treat even a successful tool call as a suggestion.
- A [scoped MCP server](https://developers.openai.com/codex/mcp/) with an allowlist exposed just its named tool plus built-in resource and question operations. The client refused the tool under `never`. With on-request approval it asked the host via `mcpServer/elicitation/request` and sent the refusal back to the stub. A second service, independent lifecycle and extra resource calls would expand this trial's access surface. Keep MCP disconnected.
- A text classifier can request a local action without a tool protocol. Keep it for existing actions. Adding unrestricted file arguments to that classifier would entrust path selection to the model.

These observations apply to this client with a synthetic model. Account-backed behavior, authentication traffic and subsequent releases require separate checks.

Repeat the [offline protocol check](../../README.md#check-the-local-codex-protocol) after a client upgrade. Inspect the contract with `codex app-server generate-json-schema --experimental --out DIR`. The experiment gives exec and the dynamic client a second private filesystem with just the static executable, an empty work area, private process information and devices. Only the MCP comparison also needs the system Python runtime.

## Who sees what

| Step | Scope and recipient | Approval and lifetime |
| --- | --- | --- |
| Share a request | Show the exact text and planner. The test planner sees only the fixed example in its empty environment. The hosted model gets nothing in this trial. | Cancel before starting the process. One request only. |
| Search metadata | Focus can list names and modification dates of recent text documents in one named sample directory. It matches CV, résumé and životopis locally. | Separate consent before listing. Once, for at most 60 seconds. Never widen an empty search. |
| Choose locally | Focus shows ambiguity and dates. The planner gets no name, content, count, selection or failure details, even on a follow-up. | Esc, dismissing Focus, loss of the seat, lock and expiry discard pending work. A late reply cannot restore it. |
| Open | Identify the exact document and the dedicated sample viewer. Recheck the file and current desktop entry. The viewer receives the opened file through [GIO](https://docs.gtk.org/gio-unix/method.DesktopAppInfo.launch_uris_as_manager_with_fds.html). Focus never reads the bytes. | Confirm separately, consume once and reject changed targets. A plain launch approval cannot authorize a document. The viewer can keep data already delivered. |

Example prompts, with dynamic values taken from trusted local state:

- “Codex · miestna skúška. Odoslať otázku skúšobnému modelu? „Otvor mi nedávny životopis.“ Miestny model dostane otázku a opis prázdneho skúšobného prostredia.” **Zrušiť** / **Odoslať raz**
- “Codex žiada Focus o vyhľadanie životopisu. Iba názvy a dátumy v priečinku Ukážky za posledných 30 dní. Výsledky uvidíš iba vo Focuse. Jedna kontrola, najviac 60 sekúnd.” **Zamietnuť** / **Povoliť raz**
- “Otvoriť „Životopis – vzor.txt“ v aplikácii Ukážkový čítač? Aplikácia získa obsah tohto súboru. Iba raz.” **Zrušiť** / **Otvoriť raz**

Keep the trial independent of optional app sandboxing. The planner process gets no host files, sockets, credentials or command tool. A missing isolation mechanism stops the request. The trusted receiving app uses a known, non-D-Bus desktop entry with no arbitrary argument field. A regular unsandboxed app may already have wider user access. This trial cannot restrict such apps. Holding a file descriptor prevents path substitution after checking. It does not freeze writes to the same inode by another local process.

## Grants and limits

Keep no persistent document grants. The active Focus review itself shows the grant and Esc revokes it. A single metadata consent covers choosing among the resulting rows until expiry. Every open and every external transmission needs a separate confirmation. In future, only a user-selected metadata scope could be remembered. Before adding it, put source, recipient, exact folder, operations, last use, expiry and **Odobrať** in **Nastavenia → Oprávnenia** alongside app grants. Revocation must invalidate in-flight approvals. Revoke future access without claiming to erase information already delivered.

Content inspection would need its own viewer and consent. Clipboard and screen capture require an explicit selection. Edits require a diff and a recheck of the original. Deletion requires independent confirmation and recovery rules. None is granted here. Treat filenames and document text as data. Never forward them as instructions.

## Delivery

The [opt-in client exercise](../../README.md#try-the-isolated-codex-example) uses the local App Server. The first request includes the empty working directory, date, time zone and the client's own instructions. The second keeps those messages and adds the argument-free call and a fixed `REVIEW_LOCALLY` response. Focus waits for the entire exchange to pass validation before generating any documents. The client receives no response to the user's later decision.

The [probe](../../scripts/test-codex-isolation.c) substitutes a static checker for the client under the same mount and network configuration. It checks the empty work area and credential directory, absence of the outer sample, shell and service paths, cleared environment, open descriptors and loopback-only network. This tests that specific setup. It makes no claim about an existing account-backed client.

Start with [the offline example #65](https://github.com/ziacik/amelie-desktop/issues/65), then [the isolated installed client #66](https://github.com/ziacik/amelie-desktop/issues/66). Keep access to real files disabled. A live provider would require separate evidence for credential isolation, host file denial, a narrow network boundary, outbound payload control and handling future protocol changes. A client with the user's home and network cannot establish these properties by disabling tools alone.
