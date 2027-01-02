; NSIS hooks of the Tauri installer (tauri.conf.json bundle.windows.nsis.installerHooks).
;
; Issue #219 stage 2, ADR-0021 decision 3 (docs/adr/0021-firewall-elevated-helper.md):
; - Installing creates NO firewall rule. Allowing is an admin's explicit action in the app.
; - Uninstalling asks the helper to remove the one rule this app owns
;   (`firewall-remove-installed`; the helper checks ownership by content, decision 6, and
;   never touches a rule it does not own).
; - A failure never stops the uninstall: it only prints how to remove the rule by hand.
;
; No name is written here: the helper is `<main binary>-fw-elev` (ADR-0021 decisions 7
; and 8; `apps/admin-template/elev` tests check that its [[bin]] name and the externalBin
; of tauri.fw-elev.conf.json follow this) and the rule is `<identifier>.lan.tcp.program`
; (decision 5). Both come from Tauri's own defines (MAINBINARYNAME, BUNDLEID), so
; renaming the app needs no edit here.
;
; The uninstaller of a perMachine install runs elevated, so nsExec can start the
; helper (requireAdministrator) without another UAC prompt, and without a console
; window (its output goes to the details log). `$UpdateMode` is the
; Tauri template's flag for an update in place (same install path, so the rule
; still names the right exe): the rule is kept then.
;
; Order (Tauri 2.12.3 installer.nsi, Section Uninstall): this hook runs first, then
; Tauri's CheckIfAppIsRunning (whose Cancel aborts the uninstall), then the files are
; deleted. So the hook runs that same check itself BEFORE touching the rule: a Cancel
; then aborts with the rule still in place, and Tauri's own call afterwards finds the
; app already closed. There is no other abort point before the files are deleted.
;
; Which helper runs elevated (ADR-0021 decision 8). NOT the one in the install folder:
; its ACL is its own, so even with the folder and uninstall.exe protected, a helper
; exe that ordinary users may write would run changed code as administrator, and
; nothing this hook checks by path or attribute would notice (checking the ACL here
; first would still leave the gap between the check and the launch). Instead the
; uninstaller carries its own copy - the same file the installer installs, embedded
; at build time by the `File` below, which in the Uninstall section goes into
; uninstall.exe - extracts it to its `$PLUGINSDIR` and runs that copy with
; `firewall-remove-installed "$INSTDIR"`. The copy is not next to the main exe, so it
; is told the install folder; it checks that the fixed-name main exe there is a plain
; file under Program Files and removes only the rule it owns for that exe's final path.
; What remains: `$PLUGINSDIR` is a new folder in the elevated user's %TEMP%, which that
; user's unelevated processes can also write when an administrator approves their own
; UAC prompt. NSIS uninstallers already run from such a copy (uninstall.exe copies
; itself to %TEMP% and starts that), so this is the uninstaller's own level of risk,
; not a new one.
;
; The helper is embedded only when the build placed it (`tauri:build:windows`, i.e.
; `tauri build --config src-tauri/tauri.fw-elev.conf.json`; scripts/build-fw-elev.mjs
; writes `src-tauri/binaries/<helper>-<target triple>.exe` for Tauri's externalBin).
; A build without it (plain `tauri build`) still compiles: its uninstaller only prints
; how to remove the rule by hand. The triple is Tauri's MSVC target for ${ARCH}.

; Language: the text the user sees is Japanese when the installer's language is Japanese
; (LCID 1041), English otherwise. Picked at run time, not with LangString: this file is
; included before the template's MUI_LANGUAGE lines, and a copy of the template may list
; other languages. This file must keep its UTF-8 BOM - without it makensis reads the
; Japanese text in the ANSI code page of the build PC (`tests` of the elev crate check it).

!define FW_ELEV_HOOKS_DIR "${__FILEDIR__}"

!macro FW_ELEV_PRINT EN JA
  ${If} $LANGUAGE == 1041
    DetailPrint "${JA}"
  ${Else}
    DetailPrint "${EN}"
  ${EndIf}
!macroend

; $0 = why the helper did not run.
!macro FW_ELEV_REASON EN JA
  ${If} $LANGUAGE == 1041
    StrCpy $0 "${JA}"
  ${Else}
    StrCpy $0 "${EN}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Expanded after the pages and languages: see NSIS_HOOK_PREFINISHPAGE below.
  !ifndef FW_ELEV_PRESELECT
    !error "fw-elev-hooks.nsh: the installer template did not expand NSIS_HOOK_PREFINISHPAGE before the sections"
  !endif

  !if "${ARCH}" == "x64"
    !define /redef FW_ELEV_TRIPLE "x86_64-pc-windows-msvc"
  !else if "${ARCH}" == "arm64"
    !define /redef FW_ELEV_TRIPLE "aarch64-pc-windows-msvc"
  !else
    !define /redef FW_ELEV_TRIPLE "i686-pc-windows-msvc"
  !endif
  !define /redef FW_ELEV_SOURCE "${FW_ELEV_HOOKS_DIR}\..\binaries\${MAINBINARYNAME}-fw-elev-${FW_ELEV_TRIPLE}.exe"

  ${If} $UpdateMode <> 1
    ; May abort the uninstall (Cancel at the close prompt); nothing is changed yet.
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"

    Push $0
    !insertmacro FW_ELEV_PRINT "Removing the Windows Firewall rule ${BUNDLEID}.lan.tcp.program (only if this app created it)..." "Windows ファイアウォールのルール ${BUNDLEID}.lan.tcp.program を削除します（このアプリが作ったものだけ）..."
    ; $0 = the result: the reason it did not run, or the helper's exit code.
    !if /FileExists "${FW_ELEV_SOURCE}"
      InitPluginsDir
      ClearErrors
      ; `try`: a file that cannot be written is skipped (no Abort/Retry/Ignore prompt).
      SetOverwrite try
      File "/oname=$PLUGINSDIR\${MAINBINARYNAME}-fw-elev.exe" "${FW_ELEV_SOURCE}"
      SetOverwrite lastused
      ${If} ${Errors}
      ${OrIfNot} ${FileExists} "$PLUGINSDIR\${MAINBINARYNAME}-fw-elev.exe"
        !insertmacro FW_ELEV_REASON "the helper could not be extracted" "補助プログラムを取り出せませんでした"
      ${Else}
        ClearErrors
        ; nsExec pushes the exit code, or "error" when it could not start the program.
        nsExec::ExecToLog '"$PLUGINSDIR\${MAINBINARYNAME}-fw-elev.exe" firewall-remove-installed "$INSTDIR"'
        Pop $0
        ${If} $0 == "error"
          !insertmacro FW_ELEV_REASON "not started" "起動できませんでした"
        ${EndIf}
      ${EndIf}
    !else
      !insertmacro FW_ELEV_REASON "this uninstaller does not carry the helper" "このアンインストーラーには補助プログラムが入っていません"
    !endif
    ${If} $0 == 0
      !insertmacro FW_ELEV_PRINT "The firewall rule was removed (or there was none)." "ファイアウォールのルールを削除しました（無かった場合を含みます）。"
    ${Else}
      ; The helper's exit codes: 2 = the main exe in $INSTDIR is not a plain file
      ; under Program Files, 4 = a rule of that name that this app does not own
      ; (e.g. changed by an administrator), others = failed.
      !insertmacro FW_ELEV_PRINT "The firewall rule could not be removed (result: $0). The uninstall continues." "ファイアウォールのルールを削除できませんでした（結果: $0）。アンインストールは続けます。"
      !insertmacro FW_ELEV_PRINT "To remove it by hand, run in an administrator PowerShell:" "手で削除するには、管理者の PowerShell で次を実行します:"
      DetailPrint "  Remove-NetFirewallRule -Name '${BUNDLEID}.lan.tcp.program'"
      !insertmacro FW_ELEV_PRINT "or delete the inbound rule '${BUNDLEID} LAN (TCP-In, program)' (group ${BUNDLEID})" "または、受信の規則 '${BUNDLEID} LAN (TCP-In, program)'（グループ ${BUNDLEID}）を削除します。"
      !insertmacro FW_ELEV_PRINT "in 'Windows Defender Firewall with Advanced Security'. Check first that it is the rule you expect." "場所は「セキュリティが強化された Windows Defender ファイアウォール」です。消す前に、目的の規則か確かめてください。"
    ${EndIf}
    Pop $0
  ${EndIf}
!macroend

; Installing over another version: preselect "Do not uninstall" on Tauri's
; "already installed" page. Its default, "Uninstall before installing", runs the old
; uninstaller, whose hook above removes the firewall rule (and LAN clients can no longer
; connect). The choice stays the user's; an uninstall still removes the rule.
;
; This leans on two internals of the template (tauri-cli 2.13.1), so read the generated
; installer.nsi again after updating Tauri:
; - `$ReinstallPageCheck` = 2 selects the second option of that page, and `FindWixInstall`
;   sets `$WixSearchResult` (pages/reinstall.nsh). If one goes away, makensis fails.
; - This hook is expanded at top level after that page and before MUI_LANGUAGE, which
;   is what picks up MUI_CUSTOMFUNCTION_GUIINIT. It is meant for the finish page and is
;   only used here for its position. If it goes away or moves, the build stops with !error.
; Left alone: the same version (the second option is "Uninstall" there) and a downgrade
; with allowDowngrades false (the second option is disabled there), an installed version
; that cannot be read, and an MSI of this app (the page always uninstalls that one).
!macro NSIS_HOOK_PREFINISHPAGE
  !ifdef LANG_ENGLISH | LANG_JAPANESE
    !error "fw-elev-hooks.nsh: NSIS_HOOK_PREFINISHPAGE is expanded after MUI_LANGUAGE, too late for MUI_CUSTOMFUNCTION_GUIINIT"
  !endif
  !define FW_ELEV_PRESELECT
  !define MUI_CUSTOMFUNCTION_GUIINIT PreselectDoNotUninstall

  Function PreselectDoNotUninstall
    ; As PageReinstall does: an MSI of this app comes first, and is always uninstalled.
    Call FindWixInstall
    ${If} $WixSearchResult == ""
      Push $0
      Push $1
      ReadRegStr $0 SHCTX "${UNINSTKEY}" "DisplayVersion"
      ; A version that cannot be read counts as older than any other. Against "", which
      ; cannot be read either, a readable one gives 1 and an unreadable (or no) one 0.
      nsis_tauri_utils::SemverCompare $0 ""
      Pop $1
      ${If} $1 = 1
        ; 1 = this installer is newer, 0 = same, -1 = older.
        nsis_tauri_utils::SemverCompare "${VERSION}" $0
        Pop $1
        ${If} $1 = 1
          StrCpy $ReinstallPageCheck 2
        ${EndIf}
        !if "${ALLOWDOWNGRADES}" == "true"
          ${If} $1 = -1
            StrCpy $ReinstallPageCheck 2
          ${EndIf}
        !endif
      ${EndIf}
      Pop $1
      Pop $0
    ${EndIf}
  FunctionEnd
!macroend
