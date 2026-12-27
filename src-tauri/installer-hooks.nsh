; Added to the installer that Tauri writes.

; Tauri's uninstaller keeps the key that says where Track is, unless the person also chooses to delete the app's data.
; Other programs read that key to find the command-line runner (docs/command-line.md), so it goes with Track.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
  ${EndIf}
!macroend
