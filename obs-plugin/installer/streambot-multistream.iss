; Windows-Installer für das OBS-Plugin „Simulat-Streamer Multistream“ (Inno Setup 6).
; Wird von .github/workflows/obs-plugin.yaml gebaut:
;   ISCC /DVersion=1.0.0 /DQuelle=<release\RelWithDebInfo> streambot-multistream.iss

#ifndef Version
  #define Version "1.0.0"
#endif
#ifndef Quelle
  #define Quelle "..\release\RelWithDebInfo"
#endif

[Setup]
AppId={{6C1F3A52-8E1B-4C0E-9B7D-5A2F0C3E9D41}
AppName=Simulat-Streamer Multistream (OBS-Plugin)
AppVersion={#Version}
AppPublisher=areadox
AppPublisherURL=https://github.com/areadox/simulat-streamer
AppSupportURL=https://github.com/areadox/simulat-streamer/issues
AppCopyright=Copyright (C) 2026 areadox
DefaultDirName={commonappdata}\obs-studio\plugins\streambot-multistream
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=.
OutputBaseFilename=streambot-multistream-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName=Simulat-Streamer Multistream (OBS-Plugin)

[Languages]
Name: "de"; MessagesFile: "compiler:Languages\German.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Files]
Source: "{#Quelle}\streambot-multistream\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Messages]
de.FinishedLabel=Das Plugin ist installiert. Starte OBS und speichere danach im Simulat-Streamer-Tab „Multistream“ einmal, damit das Plugin seine Einstellungen bekommt.
en.FinishedLabel=The plugin is installed. Start OBS and then save once in the “Multistream” tab of Simulat-Streamer so that the plugin receives its settings.

[CustomMessages]
de.ObsLaeuft=OBS läuft noch. Bitte OBS schließen und dann auf OK klicken.
en.ObsLaeuft=OBS is still running. Please close OBS and then click OK.

[Code]
function ObsLaeuft(): Boolean;
var
  Wmi, Ergebnis: Variant;
begin
  Result := False;
  try
    Wmi := CreateOleObject('WbemScripting.SWbemLocator');
    Ergebnis := Wmi.ConnectServer('.', 'root\CIMV2').ExecQuery(
      'SELECT Name FROM Win32_Process WHERE Name="obs64.exe" OR Name="obs.exe"');
    Result := Ergebnis.Count > 0;
  except
    Result := False;
  end;
end;

function ObsGeschlossen(): Boolean;
begin
  Result := True;
  while ObsLaeuft() do
  begin
    if MsgBox(CustomMessage('ObsLaeuft'),
              mbInformation, MB_OKCANCEL) = IDCANCEL then
    begin
      Result := False;
      Exit;
    end;
  end;
end;

function InitializeSetup(): Boolean;
begin
  Result := ObsGeschlossen();
end;

function InitializeUninstall(): Boolean;
begin
  Result := ObsGeschlossen();
end;
