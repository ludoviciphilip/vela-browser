#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif

[Setup]
AppId={{8E9B7D1A-4D5A-4B5E-A287-41F94D33E001}
AppName=Vela Browser
AppVersion={#MyAppVersion}
AppPublisher=Vela Browser
AppPublisherURL=https://github.com/ludoviciphilip/vela-browser
AppSupportURL=https://github.com/ludoviciphilip/vela-browser/issues
DefaultDirName={localappdata}\Vela Browser
DefaultGroupName=Vela Browser
PrivilegesRequired=lowest
AllowNoIcons=yes
LicenseFile=..\..\LICENSE
SetupIconFile=..\..\assets\icons\vela.ico
UninstallDisplayIcon={app}\vela.exe
OutputDir=..\..\dist
OutputBaseFilename=vela-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "..\..\target\release\vela.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\icons\vela.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Vela Browser"; Filename: "{app}\vela.exe"; IconFilename: "{app}\vela.ico"
Name: "{group}\Uninstall Vela Browser"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Vela Browser"; Filename: "{app}\vela.exe"; IconFilename: "{app}\vela.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\vela.exe"; Description: "{cm:LaunchProgram,Vela Browser}"; Flags: nowait postinstall skipifsilent
