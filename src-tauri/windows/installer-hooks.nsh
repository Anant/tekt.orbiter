; Alpha.3 registered its NSIS install under the product name Orbit
; (HKCU\Software\Tekt\Orbit, files in %LOCALAPPDATA%\Orbit) and its MSI under
; DisplayName Orbit. The display name is now Orbiter, so a stock installer
; would not see either and would leave the old copy in place.
Var MigratingOrbitInstall

!macro NSIS_HOOK_PREINSTALL
  StrCpy $MigratingOrbitInstall 0

  ; The stock reinstall page only matches a WiX product named Orbiter.
  StrCpy $R7 0
  orbit_wix_loop:
    EnumRegKey $R6 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $R7
    StrCmp $R6 "" orbit_wix_done
    IntOp $R7 $R7 + 1
    ReadRegStr $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R6" "DisplayName"
    ReadRegStr $R5 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R6" "Publisher"
    StrCmp "$R4$R5" "Orbit${MANUFACTURER}" 0 orbit_wix_loop
    ReadRegStr $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R6" "UninstallString"
    ${StrCase} $R5 $R4 "L"
    ${StrLoc} $R3 $R5 "msiexec" ">"
    StrCmp $R3 0 0 orbit_wix_loop
    ClearErrors
    ExecWait '$R4' $R3
    ; 0 is removed. 3010 and 1641 are removed and a reboot is required.
    ; Anything else, including a cancelled prompt, would leave the old MSI beside the new install.
    ${If} ${Errors}
      Abort "The previous Orbit install could not be removed, so Orbiter was not installed beside it."
    ${EndIf}
    ${If} $R3 != 0
    ${AndIf} $R3 != 3010
    ${AndIf} $R3 != 1641
      Abort "The previous Orbit install was not removed, so Orbiter was not installed beside it."
    ${EndIf}
    Goto orbit_wix_done
  orbit_wix_done:

  ReadRegStr $R9 SHCTX "Software\${MANUFACTURER}\Orbiter" ""
  ${If} $R9 == ""
    ReadRegStr $R8 SHCTX "Software\${MANUFACTURER}\Orbit" ""
    ${If} $R8 != ""
      ${If} ${FileExists} "$R8\${MAINBINARYNAME}.exe"
      ${OrIf} ${FileExists} "$R8\Orbit.exe"
        StrCpy $INSTDIR $R8
        SetOutPath $INSTDIR
        StrCpy $MigratingOrbitInstall 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $MigratingOrbitInstall = 1
    ; Only the default alpha.3 folder is renamed. A directory the person chose
    ; stays where it is; the new registry key still points at it.
    ; SetOutPath also sets the process directory. Windows will not rename a
    ; directory the installer is still using, so leave it before the move.
    ; orbit.exe and Orbit.exe are the same file on a case-insensitive volume,
    ; so the installed program is not deleted under the old spelling.
    ${If} $INSTDIR == "$LOCALAPPDATA\Orbit"
      ; The template calls SetOutPath on $LOCALAPPDATA\Orbiter before this hook
      ; runs, which creates that folder. *.* matches "." and ".." there, so an
      ; empty folder must not be treated as an existing install. Remove it,
      ; then leave this process's directory before the rename.
      ${IfNot} ${FileExists} "$LOCALAPPDATA\Orbiter\${MAINBINARYNAME}.exe"
        RMDir "$LOCALAPPDATA\Orbiter"
        SetOutPath $TEMP
        ClearErrors
        Rename "$INSTDIR" "$LOCALAPPDATA\Orbiter"
        ${IfNot} ${Errors}
          StrCpy $INSTDIR "$LOCALAPPDATA\Orbiter"
          WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR
          WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
          WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
          WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
        ${EndIf}
        SetOutPath $INSTDIR
      ${EndIf}
    ${EndIf}

    DeleteRegKey SHCTX "Software\Microsoft\Windows\CurrentVersion\Uninstall\Orbit"
    DeleteRegKey SHCTX "Software\${MANUFACTURER}\Orbit"
    ReadRegStr $R6 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Orbit"
    ${If} $R6 != ""
      WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${PRODUCTNAME}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
      DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Orbit"
    ${EndIf}

    Delete "$SMPROGRAMS\Orbit.lnk"
    Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"

    StrCpy $R5 0
    ${If} ${FileExists} "$DESKTOP\Orbit.lnk"
      StrCpy $R5 1
    ${EndIf}
    ${If} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
      StrCpy $R5 1
    ${EndIf}
    ${If} $R5 = 1
      Delete "$DESKTOP\Orbit.lnk"
      Delete "$DESKTOP\${PRODUCTNAME}.lnk"
      CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    ${EndIf}
  ${EndIf}
!macroend
