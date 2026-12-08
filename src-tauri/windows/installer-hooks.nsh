; Alpha.3 registered its install under the product name Orbit
; (HKCU\Software\Tekt\Orbit, files in %LOCALAPPDATA%\Orbit). The display
; name is now Orbiter, so a stock NSIS install would not see that key and
; would write a second copy. When the Orbiter key is empty, install into the
; Orbit directory, then rename that default folder to Orbiter once orbit.exe
; is no longer locked. The saved index is not in this folder.
Var MigratingOrbitInstall

!macro NSIS_HOOK_PREINSTALL
  StrCpy $MigratingOrbitInstall 0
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
    ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      Delete "$INSTDIR\Orbit.exe"
    ${EndIf}

    ; Only the default alpha.3 folder is renamed. A directory the person chose
    ; stays where it is; the new registry key still points at it.
    ${If} $INSTDIR == "$LOCALAPPDATA\Orbit"
      ${IfNot} ${FileExists} "$LOCALAPPDATA\Orbiter\*.*"
        ClearErrors
        Rename "$INSTDIR" "$LOCALAPPDATA\Orbiter"
        ${IfNot} ${Errors}
          StrCpy $INSTDIR "$LOCALAPPDATA\Orbiter"
          SetOutPath $INSTDIR
          WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR
          WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
          WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
          WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
        ${EndIf}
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
