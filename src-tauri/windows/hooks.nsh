!define MUI_FINISHPAGE_SHOWREADME_NOTCHECKED

!macro DeleteAppAtOnce
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\iqleb-app.exe", i 0x10000, i 7, p 0, i 3, i 0, p 0) i .r0'
  System::Call 'kernel32::SetFileInformationByHandle(i r0, i 21, *i 3, i 4)'
  System::Call 'kernel32::CloseHandle(i r0)'
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro DeleteAppAtOnce
  ${If} ${FileExists} "$INSTDIR\iqleb-app.exe"
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
    ${For} $1 1 10
      !insertmacro DeleteAppAtOnce
      ${IfNot} ${FileExists} "$INSTDIR\iqleb-app.exe"
        ${Break}
      ${EndIf}
      Sleep 500
    ${Next}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  Push $0
  nsExec::ExecToLog '"$INSTDIR\iqleb-app.exe" register-context-menu'
  Pop $0
  ${If} $0 != 0
    DetailPrint "iqleb-app.exe register-context-menu exited with $0; if Convert with Iqleb is missing from the menu after the next start of Iqleb, run this installer again."
  ${EndIf}
  nsExec::ExecToLog '"$INSTDIR\iqleb-app.exe" add-to-path'
  Pop $0
  ${If} $0 != 0
    DetailPrint "iqleb-app.exe add-to-path exited with $0; a new terminal does not find iqleb until $INSTDIR is in your PATH."
  ${EndIf}
  ${If} $UpdateMode <> 1
    ${If} ${Silent}
    ${OrIf} $PassiveMode = 1
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
  ${EndIf}
  Pop $0
!macroend

!macro RunWithRetries command
  ${For} $1 1 10
    nsExec::ExecToLog '${command}'
    Pop $0
    ${If} $0 == 0
    ${OrIfNot} ${FileExists} "$INSTDIR\iqleb-app.exe"
      ${Break}
    ${EndIf}
    Sleep 500
  ${Next}
  ${If} $0 != 0
    DetailPrint '${command} exited with $0.'
  ${EndIf}
!macroend

!macro DeleteWithRetries file
  ${For} $1 1 10
    Delete "${file}"
    ${IfNot} ${FileExists} "${file}"
      ${Break}
    ${EndIf}
    Sleep 500
  ${Next}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsis_tauri_utils::FindProcess "${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 <> 0
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\iqleb-app.exe", i 0x10000, i 7, p 0, i 3, i 0, p 0) i .r0'
    System::Call 'kernel32::CloseHandle(i r0)'
  ${EndIf}
  ${If} $0 = 0
  ${OrIf} $0 = -1
    !insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"
  ${EndIf}
  Push $0
  Push $1
  !insertmacro RunWithRetries '"$INSTDIR\iqleb-app.exe" unregister-context-menu'
  ${If} $0 != 0
  ${AndIf} ${FileExists} "$INSTDIR\iqleb-app.exe"
  ${AndIf} $UpdateMode <> 1
    ${If} ${Silent}
    ${OrIf} $EXEDIR != $INSTDIR
      Abort "$(unableToUninstall)"
    ${EndIf}
  ${EndIf}
  ${If} $UpdateMode <> 1
    !insertmacro RunWithRetries '"$INSTDIR\iqleb-app.exe" remove-from-path'
    ${If} $0 != 0
      DetailPrint "Remove $INSTDIR from your PATH by hand."
    ${EndIf}
  ${EndIf}
  !insertmacro DeleteWithRetries "$INSTDIR\iqleb-app.exe"
  !insertmacro DeleteWithRetries "$INSTDIR\iqleb_shell_ext.dll"
  ${If} ${FileExists} "$INSTDIR\iqleb_shell_ext.dll"
  ${AndIf} $UpdateMode <> 1
    ${If} ${Silent}
    ${OrIf} $EXEDIR != $INSTDIR
      System::Call 'kernel32::MoveFileExW(w "$INSTDIR\iqleb_shell_ext.dll", p 0, i 4) i .r1'
      ${If} $1 = 0
        DetailPrint "iqleb_shell_ext.dll is still loaded by Explorer and its deletion could not be scheduled; delete $INSTDIR\iqleb_shell_ext.dll after the next restart."
      ${Else}
        SetRebootFlag true
        DetailPrint "iqleb_shell_ext.dll is still loaded by Explorer; Windows deletes it at the next restart."
      ${EndIf}
    ${EndIf}
  ${EndIf}
  Pop $1
  Pop $0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ${If} ${Silent}
    ${OrIf} $EXEDIR != $INSTDIR
      RMDir /REBOOTOK "$INSTDIR"
    ${EndIf}
  ${EndIf}
!macroend
