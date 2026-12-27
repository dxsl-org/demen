#ifndef AppVersion
  #define AppVersion "0.0.4"
#endif
#ifndef ExePath
  #define ExePath "..\..\target\release\demen.exe"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

[Setup]
AppId={{8D7E4A9F-6B3C-4F1E-9A2D-5C8E7B1F4D30}}
AppName=Demen
AppVersion={#AppVersion}
AppVerName=Demen {#AppVersion}
AppPublisher=dxsl-org
AppPublisherURL=https://github.com/dxsl-org/demen
AppSupportURL=https://github.com/dxsl-org/demen/issues
AppUpdatesURL=https://github.com/dxsl-org/demen/releases
DefaultDirName={autopf}\Demen
DefaultGroupName=Demen
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
OutputDir={#OutputDir}
OutputBaseFilename=Demen-Setup-{#AppVersion}-windows-x86_64
SetupIconFile=demen.ico
UninstallDisplayIcon={app}\demen.exe

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "associate"; Description: "Associate .demen files with Demen"; GroupDescription: "File associations:"

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; Flags: ignoreversion
Source: "mau-bao-cao.demen"; DestDir: "{app}\samples"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE-MIT"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Demen"; Filename: "{app}\demen.exe"
Name: "{autoprograms}\Uninstall Demen"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Demen"; Filename: "{app}\demen.exe"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.demen"; ValueType: string; ValueName: ""; ValueData: "Demen.Document"; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\.demen\OpenWithProgids"; ValueType: string; ValueName: "Demen.Document"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Demen.Document"; ValueType: string; ValueName: ""; ValueData: "Demen Living Document"; Flags: uninsdeletekey; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Demen.Document\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\demen.exe,0"; Tasks: associate
Root: HKA; Subkey: "Software\Classes\Demen.Document\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\demen.exe"" ""%1"""; Tasks: associate

[Run]
Filename: "{app}\demen.exe"; Description: "{cm:LaunchProgram,Demen}"; Flags: nowait postinstall skipifsilent
