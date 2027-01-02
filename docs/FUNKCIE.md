# Čo už Amélie vie

Prehľad vývojovej verzie na vetve `master`. Aktualizácia zdrojového kódu nemení spustenú plochu. Nové súčasti relácie sa prejavia po [inštalácii a novom prihlásení](../README.md#sign-in-to-amelie). Odkazy vedú na postupy, podľa ktorých sa dá správanie overiť.

## Posledné zmeny

| Funkcia | Ako ju vyskúšať | Stav |
| --- | --- | --- |
| [Pripínanie a poradie aplikácií](../README.md#check-focus-favorites) · #74, #62 | Stlač Super, klikni na aplikáciu pravým tlačidlom a vyber **Pripnúť** alebo **Odopnúť**. Klávesnicou použi Shift+F10 a Enter. | Potiahni ikonu do **Pripnuté**. Čiara ukáže miesto vloženia aj pri presúvaní siedmich ikon. Esc presun zruší. Focus si pamätá aj prázdny zoznam. |
| [Ikony aplikácií](../README.md#test-the-d2-launcher-and-panel) · #75 | Stlač Super a vyhľadaj Teams. | Ak máš Papirus, v tmavom Focuse uvidíš ikonu Teams z Papirus-Dark aj v mriežke. Bez témy ostane dostupná vlastná ikona aplikácie alebo jej začiatočné písmeno. |
| [Podčiarknutie vo Focuse](../README.md#test-the-d2-launcher-and-panel) · #73 | Po stlačení Super prejdi myšou nad ikonu aplikácie. | Čiara sedí pod názvom aj pri dvoch riadkoch. Výber klávesnicou ostáva na pôvodnej aplikácii. |
| [Zámok pri uspatí systému](../README.md#test-system-initiated-sleep) · #69 | Ak máš uspatie pri zatvorení veka nastavené v systéme, po prebudení má zostať obrazovka zamknutá. | Amélie požiada o krátky odklad na zakrytie okien. Jeho dĺžku obmedzuje systém. Správanie skutočného veka ešte čaká na skúšku. |
| [Čítanie oznámení](../README.md#check-notifications) · #68 | Prejdi myšou nad oznámenie. Kým je kurzor kdekoľvek na karte, máš čas správu dočítať aj kliknúť na tlačidlo. | Po odchode kurzora dobehne zvyšný čas. Písať môžeš ďalej do pôvodného okna. |
| [Uspať zo zámku](../README.md#test-suspend-and-resume) · #67 | Po **Super+L** klikni na mesiačik vpravo hore alebo stlač **Tab → Enter**. Keď naň ukážeš, zobrazí sa **Uspať**. | Rozpísané heslo sa vymaže. Po prebudení ostane plocha zamknutá a môžeš ju znova uspať. Skúška na notebooku zostáva otvorená. |
| [Napájanie](../README.md#check-power-profiles) · #52 | **Nastavenia → Napájanie** zobrazí batériu, pripojenie nabíjačky a dostupné profily. Klikni na profil alebo použi Tab, šípky a Enter. | Značku **Aktívny** presunie až po potvrdení zmeny systémom. Čítanie overené na notebooku, prepínanie na skúšobnej službe. |
| [Uspatie](../README.md#test-suspend-and-resume) · #23 | V hornom paneli klikni na **Uspať** medzi zámkom a odhlásením. Na úzkej obrazovke je tam mesiačik. | Po novom prihlásení je voľba dostupná bez prepínača. Amélie pred uspaním overí zámok na všetkých monitoroch. Uspatie aj prebudenie prebehli na notebooku. Zostáva skúška zámku pri zmene monitorov. |
| [Oznámenia](../README.md#check-notifications) · #51 | Pri písaní môžeš kartu zavrieť, odložiť o päť minút alebo vybrať akciu aplikácie. | Overené s GTK a libnotify. Karta sa neukáže na zamknutej ploche, snímke ani v zdieľanom obraze. |
| [Miracast](../README.md#check-miracast-projection) · #60 | **Nastavenia → Premietanie → Hľadať**. Počas 20 sekúnd sa prijímače zobrazujú priebežne. Vyber TV, skontroluj adresu a potvrď monitor. Premietanie zastavíš na spodku monitora alebo v Nastaveniach. | Overené s virtuálnym prijímačom. Zvuk ostáva v počítači, Wi-Fi sa môže prerušiť. Zostáva skúška so skutočnou TV. |
| [Bluetooth](../README.md#check-network-and-bluetooth) · #50 | **Nastavenia → Bluetooth → Hľadať**. Vyber zariadenie, skontroluj adresu a pri párovaní porovnaj kód. | Overené na testovacej službe. Skúška so skutočným zariadením zostáva otvorená. |
| [Sieť a Wi-Fi](../README.md#check-network-and-bluetooth) · #50 | V **Nastavenia → Sieť** otvor známu sieť alebo zadaj heslo dočasného pripojenia. Kliknutím na pripojenú sieť otvoríš možnosť odpojiť sa. | Uložené profily zostávajú zachované. Nový dočasný profil po odpojení zanikne. Zostáva skúška pripojenia cez skutočný adaptér. |
| [Izolovaný Codex](../README.md#try-the-isolated-codex-example) · #59, #66 | Spusti `./scripts/try-recent.sh --codex`, stlač F7 a Ctrl+Enter. Skontroluj otázku a vyber **Odoslať raz**. | Skutočný klient a miestna simulácia modelu. Bez prihlásenia, internetu a prístupu k osobným súborom. |
| [Výber životopisu](../README.md#try-the-offline-document-review) · #65 | Spusti `./scripts/try-recent.sh`, stlač F7 a Ctrl+Enter. Povoľ vyhľadanie názvov, vyber súbor a potvrď čítač. | Samostatná ukážka s pevnou odpoveďou. Používa iba vygenerované súbory. |
| [Zvuk a mikrofón](../README.md#check-sound-settings) · #49 | Na paneli otvor ozubené koliesko → **Zvuk**. Výstup aj mikrofón majú vlastný výber zariadenia, hlasitosť a stíšenie. | Overené na štyroch virtuálnych zariadeniach. Zostáva skúška s hardvérom. |
| [Systémové oprávnenia](../README.md#check-system-authorization) · #64 | Pri požiadavke cez polkit skontroluj účet a akciu. Esc žiadosť zruší. Dialóg sa nezdieľa s obrazovkou. | Skúška s Pamacom a testovacím overením prešla. Zostáva kontrola v reálnej relácii vrátane Shelly. |
| [Denná tapeta](../README.md#check-the-daily-wallpaper) · #56 | Služba pri zmeškanom behu počká na prihlásenie do Amélie. Po ďalšom plánovanom behu skontroluj zmenu aj pohyb videa. | Voliteľná úprava používateľskej služby. |
| [Pamac vo Focuse](../README.md#find-pamac-in-focus) · #63 | Super → `pamac-manager` alebo `pamac`. | Opravené vyhľadanie aj pri chýbajúcom základnom preklade kľúčových slov. |
| [Obnovenie správcu súborov](../README.md#test-reopening-files) · #55 | Minimalizuj jediné okno Súborov a otvor aplikáciu znova cez Focus. | Overené s Nautilom. Ctrl+N zostáva samostatnou voľbou pre nové okno. |
| [Zdieľanie monitora](../README.md#test-screen-sharing) · #48 | V aplikácii spusti zdieľanie, vyber monitor a klikni na **Zdieľať**. Dole ho zastavíš. Vyskúšaj aj [lokálnu stránku](../scripts/test-cast.html). | Overené s portálom, PipeWire a Firefoxom. Zostáva reálny hovor. Po aktualizácii môže byť potrebný [reštart portálu](../README.md#test-screen-sharing). |

## Focus a ovládanie plochy

| Čo chceš urobiť | Postup |
| --- | --- |
| [Spustiť aplikáciu alebo nájsť okno](../README.md#test-local-window-search) | Stlač a pusť Super. Píš názov aplikácie alebo okna aj bez diakritiky. Šípky a Enter vyberú výsledok. Tab pri prázdnom poli otvorí celý zoznam. |
| [Opýtať sa alebo zadať pokyn](../README.md#test-desktop-proposals) | Ctrl+Enter otvorí kontrolu textu. **Odoslať raz** kontaktuje Codex cez prihlásený účet a čerpá jeho limit. Bežné vyhľadávanie ostáva miestne. |
| [Rozložiť viac okien](../README.md#test-a-window-plan) | Skús „Daj vedľa seba Firefox a editor“. Skontroluj kroky a potvrď ich. Esc zastaví zostávajúce kroky. |
| [Prepnúť okno](../README.md#test-the-window-switcher) | Podrž Alt a stláčaj Tab. Pustením Alt výber potvrdíš, Esc ho zruší. |
| [Presunúť okno alebo zmeniť veľkosť](../README.md#test-native-move-and-resize) | Podrž Super a ťahaj ľavým alebo pravým tlačidlom myši. |
| [Zachytiť obrazovku](../README.md#test-screenshots) | Print skopíruje celú plochu. Shift+Print otvorí výber oblasti, okna alebo monitora. Tab zmení režim. |
| [Prepnúť klávesnicu](../README.md#test-slovak-input) | Super+medzerník alebo klik na US/SK v paneli. |
| [Ukázať plochu](../README.md#test-show-desktop) alebo [zamknúť reláciu](../README.md#test-the-screen-lock) | Super+D skryje okná. Super+L zamkne plochu. |

## Čo nasleduje

- Zrkadlenie monitora cez Google Cast (#71), skúška práce bez minimalizácie (#72) a prepínanie spustených aplikácií v hornom paneli (#61).
- Vyhľadávanie s preklepmi (#58).
- Meranie výkonu a spotreby (#53), pracovné nástroje (#54) a návrh ovládania AI tapiet z Focusu (#57).

[Podrobný plán](../ROADMAP.md) · [Čo ešte čaká na skúšku v reálnej relácii](https://github.com/ziacik/amelie-desktop/labels/needs-testing)
