; Catalogr installer for Windows (Inno Setup 6).
; Installs for the current user only, so it needs no administrator prompt.
; Build: iscc /DAppVersion=0.1.0 packaging\windows\catalogr.iss

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#define Root "..\.."

[Setup]
AppId={{F3466BFE-27A7-4746-BB8C-151C4C0D5CE9}
AppName=Catalogr
AppVersion={#AppVersion}
AppVerName=Catalogr {#AppVersion}
AppPublisher=Antoine Rossi
AppPublisherURL=https://github.com/Antoinenz/Catalogr
AppUpdatesURL=https://github.com/Antoinenz/Catalogr/releases
DefaultDirName={localappdata}\Programs\Catalogr
DisableDirPage=auto
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#Root}\dist
OutputBaseFilename=catalogr-setup-windows-x86_64
SetupIconFile={#Root}\assets\icon.ico
UninstallDisplayIcon={app}\catalogr.exe
UninstallDisplayName=Catalogr
LicenseFile={#Root}\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no

[Files]
Source: "{#Root}\target\release\catalogr.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Catalogr"; Filename: "{app}\catalogr.exe"

[Run]
Filename: "{app}\catalogr.exe"; Description: "{cm:LaunchProgram,Catalogr}"; Flags: nowait postinstall
