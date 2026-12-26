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
; The app runs elevated, so it must live where only administrators can write.
DisableDirPage=yes
UsePreviousAppDir=no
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

{ Brings the user's files from an install in another folder. Nothing there is run. }
function CarryOver(const OldDir, Name: String): Boolean;
var
  Source, Target: String;
begin
  Source := AddBackslash(OldDir) + Name;
  Target := ExpandConstant('{app}\') + Name;
  Result := not FileExists(Source) or FileExists(Target) or CopyFile(Source, Target, True);
end;

{ Closes the app; the new files then replace the old ones in place. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  OldDir, AppDir: String;
  Code: Integer;
begin
  Result := '';
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if not RegQueryStringValue(HKLM, UninstallKey, 'InstallLocation', OldDir) or (OldDir = '') then
    exit;
  AppDir := ExpandConstant('{app}');
  if CompareText(AddBackslash(OldDir), AddBackslash(AppDir)) = 0 then
    exit;
  if not ForceDirectories(AppDir) or not CarryOver(OldDir, 'my-dns.json')
    or not CarryOver(OldDir, 'dns-list.json') or not CarryOver(OldDir, 'settings.json') then
    Result := 'Could not copy your DNS list and settings from ' + OldDir + '.';
end;
