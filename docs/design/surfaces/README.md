# Desktop and Focus references

Approved visual direction for [#5](https://github.com/ziacik/amelie-desktop/issues/5) using the [visual system](../../../DESIGN.md). These stills extend the [Focus direction](../context/README.md). Approval covers settings, notifications, volume, the switcher and the presentation of AI responses. The example task and provider are illustrative.

## Desktop

| Sound settings, calendar reminder and volume | Window switcher |
| --- | --- |
| [![Sound settings](desktop.jpg)](desktop.jpg) | [![Second of three windows selected](switcher.jpg)](switcher.jpg) |

- Open Nastavenia, select Zvuk with the arrow keys and press Tab to reach the output list. The outline follows keyboard focus. A check and “Vybrané” identify the current device even while browsing another one. The panel names the active window.
- Press a volume key. Mirror the same 65% in the panel, settings and transient bottom display. The display takes no focus. The reminder at top right offers snooze, open and dismiss without interrupting typing. Recheck the composition against [bright](bright.jpg) and [dark](dark.jpg) backgrounds.
- From Poznámky, hold Alt and press Tab. The panel still names Poznámky. The outlined card with a check shows where releasing Alt will switch. Another Tab selects “Vlak do Žiliny”. Shift+Tab goes back. Esc keeps Poznámky active. Use title-only cards when a preview is unavailable or private.

## Compare two offers

| Review the exact text before sharing | Check the answer against both calculations |
| --- | --- |
| [![One-time sharing](share.jpg)](share.jpg) | [![Two-year costs](compare.jpg)](compare.jpg) |
| **Cancel before sending** | **AI disabled** |
| [![Back to editing](cancel.jpg)](cancel.jpg) | [![Local draft](offline.jpg)](offline.jpg) |

1. Paste two short excerpts into Focus and ask “Ktorá ponuka vyjde lacnejšie na 2 roky?” This concept uses only deliberately pasted text. Selecting a window grants no access to its contents.
2. Ctrl+Enter opens the review for the fictional hosted provider Oblak. Esc returns to editing without sending anything. “Odoslať raz” shares only the question and both visible excerpts. Review any follow-up separately.
3. Check the total including installation and the price change after six months. The answer explains why B costs €48 less despite its higher monthly price after the promotion.
4. With AI disabled, keep the text available locally and allow Esc back to [offline window search](../context/windows.jpg). Never switch providers automatically.

The excerpts are a design experiment. The first action API still covers windows only. This answer requires no desktop action approval.

## Reference conditions

1920 × 1080 at 1×, Adwaita Sans, Adwaita symbolic icons and the Firefox app icon. Synthetic content from the [idle desktop](../focus/c-panel.jpg) and [Focus results](../context/windows.jpg) on [Montmartre](../../../assets/montmartre.png), with DejaVu Serif in documents. Solid comparison backgrounds use #FAFAFA and #080B10. The switcher and settings are separate scenes. No provider, keyboard handler or compositor runs in these stills.
