; Chat Collection – Setup (Programm und/oder OBS-Plugin)
; Bauen: makensis -DVERSION=0.0.10 -DSTAGE=<Ordner mit den fertigen Dateien> ChatCollection.nsi
; STAGE enthält: ChatCollection.exe, server.exe, chat-collection.dll, icon.ico

Unicode true
!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef STAGE
  !define STAGE "stage"
!endif
!ifndef OUTFILE
  !define OUTFILE "ChatCollection-Setup-${VERSION}.exe"
!endif

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "Sections.nsh"

Name "Chat Collection ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\Chat Collection"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
BrandingText "Chat Collection ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Chat Collection"
VIAddVersionKey "FileDescription" "Chat Collection Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0"

!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\ChatCollection"
!define MUI_ICON "${STAGE}\icon.ico"
!define MUI_UNICON "${STAGE}\icon.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_FUNCTION StartProgram
!define MUI_FINISHPAGE_RUN_TEXT "Chat Collection jetzt starten"
!define MUI_FINISHPAGE_RUN_NOTCHECKED

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_PAGE_CUSTOMFUNCTION_PRE SkipDirIfNoProgram
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "German"

Var ObsDir
Var ObsMajor
Var DataDir

; ------------------------------------------------------------ Hilfsfunktionen
Function FindObs
  StrCpy $ObsDir ""
  StrCpy $ObsMajor 0
  SetRegView 64
  ReadRegStr $ObsDir HKLM "Software\OBS Studio" ""
  ${If} $ObsDir == ""
  ${OrIfNot} ${FileExists} "$ObsDir\bin\64bit\obs64.exe"
    StrCpy $ObsDir "$PROGRAMFILES64\obs-studio"
  ${EndIf}
  ${If} ${FileExists} "$ObsDir\bin\64bit\obs64.exe"
    GetDLLVersion "$ObsDir\bin\64bit\obs64.exe" $R0 $R1
    IntOp $ObsMajor $R0 >> 16
    IntOp $ObsMajor $ObsMajor & 0xFFFF
  ${Else}
    StrCpy $ObsDir ""
  ${EndIf}
FunctionEnd

!macro WaitClosed EXE TEXT
  ${Do}
    nsExec::ExecToStack 'cmd /c tasklist /fi "imagename eq ${EXE}" | find /i "${EXE}"'
    Pop $R0
    Pop $R1
    ${If} $R0 != 0
      ${Break}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${TEXT}" IDRETRY +2
    Abort
  ${Loop}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "Chat Collection braucht ein 64-Bit-Windows."
    Abort
  ${EndIf}
  SetShellVarContext current
  StrCpy $DataDir "$APPDATA\ChatCollection"
  Call FindObs
  ; Vorauswahl: Plugin, wenn OBS 33+ da ist, sonst das Programm
  ${If} $ObsMajor >= 33
    !insertmacro SelectSection 1
    !insertmacro UnselectSection 0
  ${Else}
    !insertmacro UnselectSection 1
    !insertmacro SelectSection 0
  ${EndIf}
FunctionEnd

Function SkipDirIfNoProgram
  ${IfNot} ${SectionIsSelected} 0
    Abort
  ${EndIf}
FunctionEnd

Function StartProgram
  ${If} ${SectionIsSelected} 0
    Exec '"$INSTDIR\ChatCollection.exe" --basis "$DataDir"'
  ${EndIf}
FunctionEnd

; ------------------------------------------------------------ Abschnitte
Section "Programm (eigenes Fenster)" SecProg
  !insertmacro WaitClosed "ChatCollection.exe" "Chat Collection läuft noch. Bitte das Programmfenster schließen und auf Wiederholen klicken."
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "${STAGE}\ChatCollection.exe"
  File "${STAGE}\icon.ico"
  SetOutPath "$INSTDIR\programm"
  File "${STAGE}\server.exe"
  CreateDirectory "$DataDir"
  CreateShortcut "$SMPROGRAMS\Chat Collection.lnk" "$INSTDIR\ChatCollection.exe" '--basis "$DataDir"' "$INSTDIR\icon.ico"
  CreateShortcut "$SMPROGRAMS\Chat Collection Hilfe.lnk" "$INSTDIR\ChatCollection.exe" '--basis "$DataDir" --seite /hilfe' "$INSTDIR\icon.ico"
  WriteRegStr HKLM "${UNINST_KEY}" "Programm" "1"
SectionEnd

Section "OBS-Plugin (braucht OBS 33+)" SecPlug
  ${If} $ObsDir != ""
  ${AndIf} $ObsMajor > 0
  ${AndIf} $ObsMajor < 33
    MessageBox MB_ICONEXCLAMATION "Gefunden: OBS $ObsMajor. Das Plugin braucht OBS 33 oder neuer und wird übersprungen. Bitte OBS aktualisieren oder das Programm verwenden."
    Goto plugEnd
  ${EndIf}
  !insertmacro WaitClosed "obs64.exe" "OBS läuft noch. Bitte OBS schließen und auf Wiederholen klicken."
  ReadEnvStr $R9 "ProgramData"
  StrCpy $R9 "$R9\obs-studio\plugins\chat-collection"
  ; alte Version am veralteten Ort im OBS-Programmordner entfernen
  ${If} $ObsDir != ""
    Delete "$ObsDir\obs-plugins\64bit\chat-collection.dll"
    RMDir /r "$ObsDir\data\obs-plugins\chat-collection"
  ${EndIf}
  RMDir /r "$R9"
  SetOutPath "$R9"
  File "${STAGE}\chat-collection.dll"
  SetOutPath "$R9\data"
  File "${STAGE}\ChatCollection.exe"
  SetOutPath "$R9\data\programm"
  File "${STAGE}\server.exe"
  WriteRegStr HKLM "${UNINST_KEY}" "Plugin" "$R9"
  plugEnd:
SectionEnd

Section "Verknüpfung auf dem Desktop" SecDesk
  ${If} ${SectionIsSelected} ${SecProg}
    SetShellVarContext current
    CreateShortcut "$DESKTOP\Chat Collection.lnk" "$INSTDIR\ChatCollection.exe" '--basis "$DataDir"' "$INSTDIR\icon.ico"
  ${EndIf}
SectionEnd

Section "-Abschluss"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Deinstallieren.exe"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "Chat Collection"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "areadox"
  WriteRegStr HKLM "${UNINST_KEY}" "URLInfoAbout" "https://github.com/areadox/streamer-hilfen"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\Deinstallieren.exe"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Deinstallieren.exe"'
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
  DetailPrint "Deine Daten liegen in $DataDir"
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecProg} "Eigenes Fenster, läuft mit jeder OBS-Version. Startmenü-Eintrag „Chat Collection“."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecPlug} "Startet und endet mit OBS, Einträge unter Werkzeuge, Dock wird angelegt. Braucht OBS 33 oder neuer."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesk} "Desktop-Verknüpfung für das Programm."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ------------------------------------------------------------ Deinstallation
Section "Uninstall"
  !insertmacro WaitClosed "obs64.exe" "OBS läuft noch. Bitte OBS schließen und auf Wiederholen klicken."
  !insertmacro WaitClosed "ChatCollection.exe" "Chat Collection läuft noch. Bitte schließen und auf Wiederholen klicken."
  SetShellVarContext current
  ReadRegStr $R9 HKLM "${UNINST_KEY}" "Plugin"
  ${If} $R9 != ""
    RMDir /r "$R9"
  ${EndIf}
  Delete "$SMPROGRAMS\Chat Collection.lnk"
  Delete "$SMPROGRAMS\Chat Collection Hilfe.lnk"
  Delete "$DESKTOP\Chat Collection.lnk"
  Delete "$INSTDIR\ChatCollection.exe"
  Delete "$INSTDIR\icon.ico"
  RMDir /r "$INSTDIR\programm"
  Delete "$INSTDIR\Deinstallieren.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "${UNINST_KEY}"
  MessageBox MB_ICONINFORMATION "Chat Collection wurde entfernt. Deine Daten (Einstellungen, Sammelitems, Sammlungen) liegen weiter in $APPDATA\ChatCollection."
SectionEnd
