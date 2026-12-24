; Tauri copies the language files before building, so they cannot find the privacy
; policy texts on their own. This file is included from where it lies.
!define PRIVACY_DIR "${__FILEDIR__}\privacy"

; Must match PRIVACY_VERSION in src/commands/privacy.rs.
!define PRIVACY_VERSION "2026-12-23.3"

!define EDITOR_KEY "Software\Classes\*\shell\Selene.Edit"

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr HKCU "${EDITOR_KEY}" "" "$(editInSelene)"
  WriteRegStr HKCU "${EDITOR_KEY}" "Icon" '"$INSTDIR\${MAINBINARYNAME}.exe",0'
  WriteRegStr HKCU "${EDITOR_KEY}" "MultiSelectModel" "Single"
  WriteRegStr HKCU "${EDITOR_KEY}\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" --edit "%1"'
  ; The user agreed to the policy on the license page, so the launcher does not ask again.
  ; Updates run with /P and skip that page; then the launcher asks itself if the policy changed.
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
