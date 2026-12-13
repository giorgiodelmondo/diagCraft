; DiagCraft installer (Inno Setup 6.3 or later). Built by packaging\windows\package.ps1, which passes
;   /DAppVersion=x.y.z   /DStageDir=<staged files>   /DOutputDir=<dist>
;
; Installs for all users in Program Files\DiagCraft (needs elevation). HKA maps to HKLM.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef StageDir
  #define StageDir "..\..\dist\stage\diagcraft"
#endif
#ifndef OutputDir
  #define OutputDir "..\..\dist"
#endif

#define AppName "DiagCraft"
#define AppExe "diagcraft.exe"
#define ProgId "DiagCraft.Drawing"
#define VisioProgId "DiagCraft.VisioDrawing"
#define LegacyProgId "DiagCraft.LegacyDrawing"

[Setup]
AppId={{9C3E5B2A-71D4-4F0B-A6E8-3D2C9F41B7E5}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=DiagCraft contributors
AppComments=Diagram editor
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
WizardStyle=modern
SetupIconFile=..\icons\diagcraft.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName} {#AppVersion}
ChangesAssociations=yes
CloseApplications=yes
LicenseFile={#StageDir}\LICENSE-MIT
OutputDir={#OutputDir}
OutputBaseFilename=diagcraft-{#AppVersion}-win64-setup
Compression=lzma2/ultra64
SolidCompression=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[CustomMessages]
english.AssocDrawing=Open .diagcraft drawings with DiagCraft
italian.AssocDrawing=Apri i disegni .diagcraft con DiagCraft
english.AssocVisio=Add DiagCraft to "Open with" for .vsdx, .vsdm, .vstx and .ldgt files
italian.AssocVisio=Aggiungi DiagCraft ad "Apri con" per i file .vsdx, .vsdm, .vstx e .ldgt
english.FileAssoc=File associations:
italian.FileAssoc=Associazioni file:
english.DrawingType=DiagCraft Drawing
italian.DrawingType=Disegno DiagCraft
english.VisioType=Visio Drawing (DiagCraft)
italian.VisioType=Disegno Visio (DiagCraft)
english.LegacyType=lDiagrams Drawing (DiagCraft)
italian.LegacyType=Disegno lDiagrams (DiagCraft)

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "assocdrawing"; Description: "{cm:AssocDrawing}"; GroupDescription: "{cm:FileAssoc}"
Name: "assocvisio"; Description: "{cm:AssocVisio}"; GroupDescription: "{cm:FileAssoc}"

[InstallDelete]
; The built-in libraries and bundled scripts are replaced as a whole on upgrade.
Type: filesandordirs; Name: "{app}\libs"
Type: filesandordirs; Name: "{app}\scripts"
Type: filesandordirs; Name: "{app}\docs"

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; Comment: "Diagram editor"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; "start diagcraft" / Win+R
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExe}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExe}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"

; Application registration (Open with list, Default apps)
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".diagcraft"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".ldgt"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".vsdx"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".vsdm"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\Applications\{#AppExe}\SupportedTypes"; ValueType: string; ValueName: ".vstx"; ValueData: ""

; .diagcraft -> DiagCraft.Drawing (the default)
Root: HKA; Subkey: "Software\Classes\{#ProgId}"; ValueType: string; ValueName: ""; ValueData: "{cm:DrawingType}"; Flags: uninsdeletekey; Tasks: assocdrawing
Root: HKA; Subkey: "Software\Classes\{#ProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: assocdrawing
Root: HKA; Subkey: "Software\Classes\{#ProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: assocdrawing
Root: HKA; Subkey: "Software\Classes\.diagcraft"; ValueType: string; ValueName: ""; ValueData: "{#ProgId}"; Flags: uninsdeletevalue; Tasks: assocdrawing
Root: HKA; Subkey: "Software\Classes\.diagcraft"; ValueType: string; ValueName: "Content Type"; ValueData: "application/x-diagcraft"; Flags: uninsdeletevalue; Tasks: assocdrawing
Root: HKA; Subkey: "Software\Classes\.diagcraft\OpenWithProgids"; ValueType: string; ValueName: "{#ProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocdrawing

; Visio and lDiagrams files: only an "Open with" entry, never the default.
Root: HKA; Subkey: "Software\Classes\{#VisioProgId}"; ValueType: string; ValueName: ""; ValueData: "{cm:VisioType}"; Flags: uninsdeletekey; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\{#VisioProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\{#VisioProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\.vsdx\OpenWithProgids"; ValueType: string; ValueName: "{#VisioProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\.vsdm\OpenWithProgids"; ValueType: string; ValueName: "{#VisioProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\.vstx\OpenWithProgids"; ValueType: string; ValueName: "{#VisioProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\{#LegacyProgId}"; ValueType: string; ValueName: ""; ValueData: "{cm:LegacyType}"; Flags: uninsdeletekey; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\{#LegacyProgId}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExe},0"; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\{#LegacyProgId}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Tasks: assocvisio
Root: HKA; Subkey: "Software\Classes\.ldgt\OpenWithProgids"; ValueType: string; ValueName: "{#LegacyProgId}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: assocvisio

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

; User data (settings, user libraries and scripts, the API key in Credential Manager) is left in
; place on uninstall.
