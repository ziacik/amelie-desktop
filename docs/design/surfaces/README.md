# Desktop and Focus review

Design proposals for [#5](https://github.com/ziacik/amelie-desktop/issues/5) using the [visual system](../../../DESIGN.md). These are static references for review. The [approved Focus direction](../context/README.md) remains unchanged.

## Desktop

| Sound settings, calendar reminder and volume | Window switcher |
| --- | --- |
| [![Sound settings](desktop.jpg)](desktop.jpg) | [![Second of three windows selected](switcher.jpg)](switcher.jpg) |

- Open Nastavenia, select Zvuk with the arrow keys and press Tab to reach the output list. The outline follows keyboard focus. A check and “Vybrané” identify the current device even while browsing another one. The panel names the active window.
- Press a volume key. Mirror the same 65% in the panel, settings and transient bottom display. The display takes no focus. The reminder at top right offers snooze, open and dismiss without interrupting typing. Recheck the composition against [bright](bright.jpg) and [dark](dark.jpg) backgrounds.
- From Poznámky, hold Alt and press Tab. The panel still names Poznámky. The outlined card with a check shows where releasing Alt will switch. Another Tab selects “Vlak do Žiliny”. Shift+Tab goes back. Esc keeps Poznámky active. Use title-only cards when a preview is unavailable or private.

## One window, two separate approvals

| 1 · Review outgoing text | 2 · Review the proposed move |
| --- | --- |
| [![One-time sharing](share.jpg)](share.jpg) | [![Target and destination](approve.jpg)](approve.jpg) |
| **Esc after sharing** | **Direct local command with AI off** |
| [![Move cancelled](cancel.jpg)](cancel.jpg) | [![Offline preview](offline.jpg)](offline.jpg) |

1. Press Super and type “Výstava” to narrow the [Firefox results](../context/windows.jpg) to one window. Tab attaches that window. Type “Presuň na druhý monitor”. The local preview works with AI disabled. Enter on “Presunúť okno” requests the move. Esc cancels.
2. To compare, start again with a hosted provider enabled. Ctrl+Enter opens the sharing review. Esc here returns to editing without sending anything. “Odoslať raz” sends only the displayed instruction to the fictional provider Oblak. The window selection stays local. The proposal can refer to the selected window and second display without receiving their identifiers.
3. After the proposal arrives, require a fresh confirmation. Ignore key repeat from the sharing step. Esc cancels the move and acknowledges the earlier transmission. Enter on “Presunúť okno” applies only to the displayed window and destination. Report success only after observing the new location.
4. [Disconnect the destination before confirmation](stale.jpg). Remove the move action. Enter now opens the monitor picker. If the window closes, clear the proposal and ask for a new selection, even if another window has the same title.

## Reference conditions

1920 × 1080 at 1×, Adwaita Sans, Adwaita symbolic icons and the Firefox app icon. Synthetic content from the [idle desktop](../focus/c-panel.jpg) and [Focus results](../context/windows.jpg) on [Montmartre](../../../assets/montmartre.png), with DejaVu Serif in documents. Solid comparison backgrounds use #FAFAFA and #080B10. The switcher and settings are separate scenes. No provider, keyboard handler or compositor runs in these stills.
