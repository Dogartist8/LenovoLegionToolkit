; Installer for the Rust port. Installs beside the C# app and shares its settings.
; Build: ISCC /DAppVersion=0.1.0 /DSourceDir=<folder with the three programs> installer.iss

#ifndef AppVersion
  #error Pass /DAppVersion
#endif
#ifndef SourceDir
  #error Pass /DSourceDir
#endif

#define AppName "Lenovo Legion Toolkit (Rust preview)"
#define AppURL "https://github.com/Dogartist8/LenovoLegionToolkit"

[Setup]
AppId={{8E0B4B52-3C1F-4E0D-9E57-6B6A1D3F7C21}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Dogartist8
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
VersionInfoVersion={#AppVersion}
; The app can run as administrator, so other programs must not be able to replace its files.
PrivilegesRequired=admin
DefaultDirName={autopf}\LenovoLegionToolkitRust
DisableDirPage=yes
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
Compression=lzma2/ultra64
LZMANumFastBytes=273
LZMAUseSeparateProcess=yes
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\InnoDependencies\Images\setup_icon.ico
WizardSmallImageFile=..\InnoDependencies\Images\logo.png
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\app.ico
OutputDir={#SourceDir}
OutputBaseFilename=LenovoLegionToolkit-rust-v{#AppVersion}-setup

[Tasks]
Name: desktopicon; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\llt-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\llt-rs.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\legion-kb-rgb.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\InnoDependencies\Images\setup_icon.ico"; DestDir: "{app}"; DestName: "app.ico"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion
Source: "L5P-Keyboard-RGB\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-L5P-Keyboard-RGB"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\llt-gui.exe"; IconFilename: "{app}\app.ico"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\llt-gui.exe"; IconFilename: "{app}\app.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\llt-gui.exe"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
