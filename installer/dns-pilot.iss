#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#define AppName "DNS Pilot"
#define AppExe "dns-pilot.exe"
; Never change this ID: it is how an update finds the installed version.
#define AppGuid "{8F3C6A52-1D4E-4B7A-9C21-5E0A7B3D9F14}"

[Setup]
AppId={{#AppGuid}
AppName={#AppName}
AppVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#AppExe}
OutputDir=..\dist
OutputBaseFilename=DNSPilot-Setup-{#AppVersion}

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion

; my-dns.json holds the DNS entries the user added. The app creates it in {app}. It is
; deliberately not listed here or under [UninstallDelete], so updates never touch it.

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
; The checkbox on the last page. The installer is already elevated, so no second prompt.
Filename: "{app}\{#AppExe}"; Description: "Run {#AppName}"; Flags: nowait postinstall skipifsilent runascurrentuser

; After a self-update (silent), reopen the app.
Filename: "{app}\{#AppExe}"; Flags: nowait runascurrentuser; Check: RelaunchRequested

[UninstallDelete]
Type: filesandordirs; Name: "{app}\updates"

[Code]
function RelaunchRequested: Boolean;
begin
  Result := ExpandConstant('{param:relaunch|0}') = '1';
end;

const
  UninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#AppGuid}_is1';

{ Closes the app and fully removes the old version before copying the new one. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Command: String;
  Code: Integer;
begin
  Result := '';
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if RegQueryStringValue(HKLM, UninstallKey, 'UninstallString', Command) then
    if not Exec(RemoveQuotes(Command), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE,
      ewWaitUntilTerminated, Code) or (Code <> 0) then
      Result := 'Could not remove the previous version. Uninstall it and run setup again.';
end;
