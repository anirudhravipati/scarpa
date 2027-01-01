; Scarpa per-user NSIS installer (no admin rights; unsigned unless an Authenticode hook signs it).
;
; Layout: the flat update payload (binaries + examples/) is installed into
; `$LOCALAPPDATA\Programs\Scarpa\bin` so it matches the updater's Layout::FlatBin
; (`<install_root>/bin` swapped with `bin.previous`); the portable ZIP stays a flat
; update payload at its archive root. The uninstaller stays at `$INSTDIR\Uninstall.exe`
; (outside bin/) so an update swap never moves or removes it.
;
; Compile with:
;   makensis /DVERSION=0.1.0 /DPAYLOAD=C:\path\payload /DOUTFILE=C:\path\Scarpa-0.1.0-windows-x64-setup.exe installer.nsi
Unicode true
SetCompressor /SOLID lzma

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef PAYLOAD
  !error "PAYLOAD must be defined (staged flat payload directory)"
!endif
!ifndef OUTFILE
  !define OUTFILE "Scarpa-setup.exe"
!endif

Name "Scarpa ${VERSION}"
OutFile "${OUTFILE}"
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Scarpa"
InstallDirRegKey HKCU "Software\Scarpa" "InstallDir"
ShowInstDetails show
ShowUninstDetails show

Page components
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "Scarpa (required)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR\bin"
  File /r "${PAYLOAD}\*.*"

  WriteRegStr HKCU "Software\Scarpa" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa" "DisplayName" "Scarpa"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa" "NoRepair" 1
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\Scarpa"
  CreateShortCut "$SMPROGRAMS\Scarpa\Scarpa.lnk" "$INSTDIR\bin\scarpa-ui.exe"
SectionEnd

Section /o ".scarpa file association" SecAssoc
  WriteRegStr HKCU "Software\Classes\.scarpa" "" "Scarpa.Plan"
  WriteRegStr HKCU "Software\Classes\Scarpa.Plan" "" "Scarpa Plan"
  WriteRegStr HKCU "Software\Classes\Scarpa.Plan\DefaultIcon" "" "$INSTDIR\bin\scarpa-ui.exe,0"
  WriteRegStr HKCU "Software\Classes\Scarpa.Plan\shell\open\command" "" '"$INSTDIR\bin\scarpa-ui.exe" "%1"'
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Scarpa\Scarpa.lnk"
  RMDir "$SMPROGRAMS\Scarpa"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Scarpa"
  DeleteRegKey HKCU "Software\Scarpa"
  ; Only remove the association keys this installer may have created.
  ReadRegStr $0 HKCU "Software\Classes\.scarpa" ""
  StrCmp $0 "Scarpa.Plan" 0 +2
    DeleteRegKey HKCU "Software\Classes\.scarpa"
  ReadRegStr $0 HKCU "Software\Classes\Scarpa.Plan\shell\open\command" ""
  StrCmp $0 '"$INSTDIR\bin\scarpa-ui.exe" "%1"' 0 +2
    DeleteRegKey HKCU "Software\Classes\Scarpa.Plan"
  ; Remove the bin payload and any updater swap siblings (bin.previous, bin.next, ...).
  ; User plans, settings, models and .scarpa-agent/.scarpa-bridge data live outside $INSTDIR and are never touched.
  RMDir /r "$INSTDIR"
SectionEnd
