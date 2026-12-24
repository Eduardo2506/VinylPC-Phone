#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{7A0B6B2E-3C1D-4E57-9C0A-5D2F8E41B7C3}
AppName=Vinyl
AppVersion={#Version}
AppVerName=Vinyl
AppPublisher=Eduardo2506
AppPublisherURL=https://github.com/Eduardo2506/VinylPC-Phone
DefaultDirName={localappdata}\Programs\Vinyl
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\..\dist
OutputBaseFilename=Instalar-Vinyl-{#Version}
SetupIconFile=..\assets\app-icons\icon.ico
UninstallDisplayIcon={app}\Vinyl.exe
UninstallDisplayName=Vinyl
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
RestartApplications=no

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktop"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\..\dist\Vinyl.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Vinyl"; Filename: "{app}\Vinyl.exe"
Name: "{autodesktop}\Vinyl"; Filename: "{app}\Vinyl.exe"; Tasks: desktop

[Run]
Filename: "{app}\Vinyl.exe"; Description: "{cm:LaunchProgram,Vinyl}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\Vinyl.old.exe"
