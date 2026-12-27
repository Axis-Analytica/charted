; What charted adds to Tauri's setup program.
;
; winget runs it with /INSTALLEDBY=winget (packaging/winget). The word is kept beside
; charted.exe, and charted then leaves its updates to winget
; (crates/core/src/updates.rs, Install::kind). Anyone else who runs the setup program
; takes the copy over: the file goes..

!macro NSIS_HOOK_POSTINSTALL
  Push $R0
  Push $R1
  ClearErrors
  ${GetOptions} $CMDLINE "/INSTALLEDBY=" $R0
  ${If} ${Errors}
    Delete "$INSTDIR\installed-by.txt"
  ${Else}
    FileOpen $R1 "$INSTDIR\installed-by.txt" w
    FileWrite $R1 "$R0"
    FileClose $R1
  ${EndIf}
  ClearErrors
  Pop $R1
  Pop $R0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$INSTDIR\installed-by.txt"
!macroend
