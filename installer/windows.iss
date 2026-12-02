#ifndef MyAppVersion
#define MyAppVersion "1.0.0"
#endif

[Setup]
AppId={{6E2A9C41-6C1B-4F63-9E4E-2B7A58D9C104}
AppName=Converting Wizard
AppVersion={#MyAppVersion}
AppVerName=Converting Wizard {#MyAppVersion}
AppPublisher=WildschweinF
AppPublisherURL=https://github.com/WildschweinF72/Converting-Wizard
AppSupportURL=https://github.com/WildschweinF72/Converting-Wizard/issues
DefaultDirName={autopf}\Converting Wizard
DefaultGroupName=Converting Wizard
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=Converting-Wizard-{#MyAppVersion}-Setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName=Converting Wizard
UninstallDisplayIcon={app}\Converting Wizard.exe
SetupIconFile=..\icon\converting-wizard.ico

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Optional:"; Flags: unchecked

[Files]
Source: "..\dist\Converting Wizard.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Converting Wizard"; Filename: "{app}\Converting Wizard.exe"
Name: "{group}\Uninstall Converting Wizard"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Converting Wizard"; Filename: "{app}\Converting Wizard.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\Converting Wizard.exe"; Description: "Launch Converting Wizard"; Flags: nowait postinstall skipifsilent
