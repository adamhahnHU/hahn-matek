; Hungarian strings for the custom pages of Tauri's NSIS installer template.
; Tauri ships no Hungarian translation for these keys, so without this file the
; reinstall-choice radio buttons and the "create desktop shortcut" checkbox on
; the finish page render with empty labels. Keep the key set in sync with
; tauri-bundler's languages/English.nsh when upgrading @tauri-apps/cli.
; ${PRODUCTNAME} is used instead of {{product_name}}: custom language files are
; copied verbatim, not run through the template engine.
LangString addOrReinstall ${LANG_HUNGARIAN} "Összetevők hozzáadása vagy újratelepítése"
LangString alreadyInstalled ${LANG_HUNGARIAN} "Már telepítve van"
LangString alreadyInstalledLong ${LANG_HUNGARIAN} "A(z) ${PRODUCTNAME} ${VERSION} már telepítve van. Válassza ki, mit szeretne tenni, majd kattintson a Tovább gombra."
LangString appRunning ${LANG_HUNGARIAN} "A(z) ${PRODUCTNAME} jelenleg fut. Zárja be, majd próbálja újra."
LangString noPermissionToCloseApp ${LANG_HUNGARIAN} "Nincs jogosultság a(z) ${PRODUCTNAME} bezárásához. Zárja be kézzel, majd próbálja újra."
LangString appRunningOkKill ${LANG_HUNGARIAN} "A(z) ${PRODUCTNAME} jelenleg fut.$\nAz OK gombra kattintva a telepítő bezárja."
LangString chooseMaintenanceOption ${LANG_HUNGARIAN} "Válassza ki, milyen karbantartást szeretne végezni."
LangString chooseHowToInstall ${LANG_HUNGARIAN} "Válassza ki, hogyan szeretné telepíteni a(z) ${PRODUCTNAME} programot."
LangString createDesktop ${LANG_HUNGARIAN} "Parancsikon létrehozása az asztalon"
LangString dontUninstall ${LANG_HUNGARIAN} "Telepítés eltávolítás nélkül"
LangString dontUninstallDowngrade ${LANG_HUNGARIAN} "Telepítés eltávolítás nélkül (régebbi verzióra csak a jelenlegi eltávolítása után lehet visszatérni)"
LangString failedToKillApp ${LANG_HUNGARIAN} "Nem sikerült bezárni a(z) ${PRODUCTNAME} programot. Zárja be kézzel, majd próbálja újra."
LangString installingWebview2 ${LANG_HUNGARIAN} "A WebView2 telepítése..."
LangString newerVersionInstalled ${LANG_HUNGARIAN} "A(z) ${PRODUCTNAME} egy újabb verziója már telepítve van. Régebbi verzió telepítése nem ajánlott; ha mégis erre van szüksége, előbb távolítsa el a jelenlegi verziót. Válassza ki, mit szeretne tenni, majd kattintson a Tovább gombra."
LangString older ${LANG_HUNGARIAN} "régebbi"
LangString olderOrUnknownVersionInstalled ${LANG_HUNGARIAN} "A gépen a(z) ${PRODUCTNAME} egy $ExistingVersionKind verziója van telepítve. Ajánlott a jelenlegi verziót a telepítés előtt eltávolítani. Válassza ki, mit szeretne tenni, majd kattintson a Tovább gombra."
LangString silentDowngrades ${LANG_HUNGARIAN} "Ez a telepítő nem engedi régebbi verzió telepítését csendes módban. Indítsa el a telepítőt a szokásos, ablakos módban.$\n"
LangString unableToUninstall ${LANG_HUNGARIAN} "Az eltávolítás nem sikerült."
LangString uninstallApp ${LANG_HUNGARIAN} "A(z) ${PRODUCTNAME} eltávolítása"
LangString uninstallBeforeInstalling ${LANG_HUNGARIAN} "A jelenlegi verzió eltávolítása a telepítés előtt"
LangString unknown ${LANG_HUNGARIAN} "ismeretlen"
LangString webview2AbortError ${LANG_HUNGARIAN} "A WebView2 telepítése nem sikerült, pedig a program nem működik nélküle. Indítsa újra a telepítőt."
LangString webview2DownloadError ${LANG_HUNGARIAN} "Hiba: a WebView2 letöltése nem sikerült ($Webview2DownloadResult)."
LangString webview2DownloadSuccess ${LANG_HUNGARIAN} "A WebView2 telepítője sikeresen letöltődött."
LangString webview2Downloading ${LANG_HUNGARIAN} "A WebView2 telepítőjének letöltése..."
LangString webview2InstallError ${LANG_HUNGARIAN} "Hiba: a WebView2 telepítése nem sikerült (hibakód: $Webview2InstallExitCode)."
LangString webview2InstallSuccess ${LANG_HUNGARIAN} "A WebView2 telepítése sikerült."
LangString deleteAppData ${LANG_HUNGARIAN} "A program adatainak törlése"
