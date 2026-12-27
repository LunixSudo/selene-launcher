; Tauri copies the language files before the build, so relative paths to the privacy policy
; break there. This hook stays in its original folder.
!define PRIVACY_DIR "${__FILEDIR__}\privacy"

; Keep this in sync with PRIVACY_VERSION in src/commands/privacy.rs.
!define PRIVACY_VERSION "2026-12-24"

!define EDITOR_KEY "Software\Classes\*\shell\Selene.Edit"

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "${EDITOR_KEY}" "" "$(editInSelene)"
  WriteRegStr HKCU "${EDITOR_KEY}" "Icon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "${EDITOR_KEY}" "MultiSelectModel" "Single"
  WriteRegStr HKCU "${EDITOR_KEY}\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --edit "%1"'
  ; Save acceptance from the license page so Selene won't ask twice. Updates run with /P and
  ; skip that page. Selene will ask on launch if the policy changed.
  ${If} $PassiveMode != 1
  ${AndIfNot} ${Silent}
    CreateDirectory "$APPDATA\SeleneLauncher"
    FileOpen $0 "$APPDATA\SeleneLauncher\privacy-accepted.txt" w
    FileWrite $0 "${PRIVACY_VERSION}"
    FileClose $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Push $0
  ReadRegStr $0 HKCU "${EDITOR_KEY}\command" ""
  ${If} $0 == '"$INSTDIR\${MAINBINARYNAME}.exe" --edit "%1"'
  ${AndIf} $UpdateMode <> 1
    DeleteRegKey HKCU "${EDITOR_KEY}"
  ${EndIf}
  Pop $0
!macroend
