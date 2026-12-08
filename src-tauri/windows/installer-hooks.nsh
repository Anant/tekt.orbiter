; Alpha.3 registered its NSIS install under the product name Orbit
; (HKCU\Software\Tekt\Orbit, files in %LOCALAPPDATA%\Orbit) and its MSI under
; DisplayName Orbit. The display name is now Orbiter, so a stock installer
; would not see either and would leave the old copy in place.
Var MigratingOrbitInstall

!macro NSIS_HOOK_PREINSTALL
  StrCpy $MigratingOrbitInstall 0

  ; The stock reinstall page only matches a WiX product named Orbiter.
  ; Alpha.3's UninstallString is "MsiExec.exe /I{ProductCode}", which opens
  ; maintenance mode: Finish can repair the old product and still return 0.
  ; Uninstall by product code instead. A cancel or any other failure must
  ; not continue, or the old MSI stays installed beside this one.
  ${If} ${RunningX64}
    StrCmp "${ARCH}" "x64" orbit_regview_64
    StrCmp "${ARCH}" "arm64" orbit_regview_64
    SetRegView 32
    Goto orbit_regview_done
    orbit_regview_64:
      SetRegView 64
    orbit_regview_done:
  ${EndIf}

  StrCpy $R7 0
  orbit_wix_loop:
    EnumRegKey $R6 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall" $R7
    StrCmp $R6 "" orbit_wix_done
    IntOp $R7 $R7 + 1
    ReadRegStr $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R6" "DisplayName"
    ReadRegStr $R5 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R6" "Publisher"
    StrCmp "$R4$R5" "Orbit${MANUFACTURER}" 0 orbit_wix_loop
    ClearErrors
    ReadRegDWORD $R4 HKLM "SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\$R6" "WindowsInstaller"
    ${If} ${Errors}
    ${OrIf} $R4 != 1
      Goto orbit_wix_loop
    ${EndIf}
    ; $R6 is the product code ({GUID}). /norestart keeps 1641 from rebooting
    ; in the middle of this install; 3010 still means Windows wants a reboot.
    StrCpy $R1 "/passive"
    ${If} $PassiveMode = 1
    ${OrIf} ${Silent}
      StrCpy $R1 "/quiet"
    ${EndIf}
    ClearErrors
    ExecWait 'msiexec.exe /x "$R6" $R1 /norestart' $R3
    ${If} ${Errors}
      Abort "The previous Orbit install could not be removed, so Orbiter was not installed beside it."
    ${EndIf}
    ${If} $R3 = 3010
    ${OrIf} $R3 = 1641
      SetRebootFlag true
    ${ElseIf} $R3 != 0
      Abort "The previous Orbit install was not removed (msiexec $R3), so Orbiter was not installed beside it."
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
        ; Files extract to $OUTDIR. The process directory must not stay on
        ; that folder: Windows will not rename a directory the installer is
        ; still using as its working directory.
        SetOutPath $INSTDIR
        System::Call 'kernel32::SetCurrentDirectory(t "$PLUGINSDIR")'
        StrCpy $MigratingOrbitInstall 1
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $MigratingOrbitInstall = 1
    ; Only the default alpha.3 folder is renamed. A directory the person chose
    ; stays where it is; the new registry key still points at it.
    ; orbit.exe and Orbit.exe are the same file on a case-insensitive volume,
    ; so the installed program is not deleted under the old spelling.
    ${If} $INSTDIR == "$LOCALAPPDATA\Orbit"
      ; The template calls SetOutPath on $LOCALAPPDATA\Orbiter before this hook
      ; runs, which creates that folder. *.* matches "." and ".." there, so an
      ; empty folder must not be treated as an existing install. Remove it,
      ; then leave both the output path and the working directory before the rename.
      ${IfNot} ${FileExists} "$LOCALAPPDATA\Orbiter\${MAINBINARYNAME}.exe"
        RMDir "$LOCALAPPDATA\Orbiter"
        SetOutPath $PLUGINSDIR
        System::Call 'kernel32::SetCurrentDirectory(t "$PLUGINSDIR")'
        ClearErrors
        Rename "$INSTDIR" "$LOCALAPPDATA\Orbiter"
        ${If} ${Errors}
          ; $PLUGINSDIR can still be held. $WINDIR is never the install folder.
          System::Call 'kernel32::SetCurrentDirectory(t "$WINDIR")'
          ClearErrors
          Rename "$INSTDIR" "$LOCALAPPDATA\Orbiter"
        ${EndIf}
        ${IfNot} ${Errors}
          StrCpy $INSTDIR "$LOCALAPPDATA\Orbiter"
          WriteRegStr SHCTX "${MANUPRODUCTKEY}" "" $INSTDIR
          WriteRegStr SHCTX "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
          WriteRegStr SHCTX "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
          WriteRegStr SHCTX "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
        ${Else}
          DetailPrint "Could not rename $INSTDIR to $LOCALAPPDATA\Orbiter. Orbiter stays in that folder."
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
