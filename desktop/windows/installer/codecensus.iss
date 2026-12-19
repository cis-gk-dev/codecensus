; Inno Setup script for the codecensus desktop app. Build it with
; build-installer.ps1, which stages the Flutter Release folder and passes:
;   /DAppVersion=<codecensus version>  /DAppVersionNumeric=<major.minor.patch.0>
;   /DSourceDir=<staged app folder>
;   /DOutputDir=<folder for the setup exe>
#ifndef AppVersion
  #error AppVersion is required (build-installer.ps1 passes it)
#endif
#ifndef AppVersionNumeric
  #error AppVersionNumeric is required (build-installer.ps1 passes it)
#endif
#ifndef SourceDir
  #error SourceDir is required (build-installer.ps1 passes it)
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif

[Setup]
AppId={{7B3D2733-BA2F-4EDB-A564-7D734EC89F99}
AppName=Codecensus
AppVersion={#AppVersion}
AppPublisher=codecensus
; The installer's own Windows version resource. SignPath Foundation requires
; the product name and one product version in every signed file, so it carries
; the same version as the app and the scanner (docs/code-signing-policy.md).
VersionInfoVersion={#AppVersionNumeric}
VersionInfoTextVersion={#AppVersion}
VersionInfoProductName=Codecensus
VersionInfoProductVersion={#AppVersionNumeric}
VersionInfoProductTextVersion={#AppVersion}
VersionInfoDescription=Codecensus Setup
DefaultDirName={autopf}\codecensus
DefaultGroupName=codecensus
DisableProgramGroupPage=yes
; Installs for the current user without administrator rights. The user can
; still choose an all-users install from the privilege dialog, and IT can pass
; /ALLUSERS to the silent install.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=codecensus-desktop-setup-{#AppVersion}-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\codecensus_desktop.exe
CloseApplications=yes

[Languages]
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Files]
; The whole Flutter Release folder: the app, its engine and data, the app-local
; Visual C++ runtime DLLs, and codecensus.exe (the scanner the app runs).
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: recursesubdirs createallsubdirs ignoreversion

[Icons]
Name: "{autoprograms}\Codecensus"; Filename: "{app}\codecensus_desktop.exe"

[Run]
Filename: "{app}\codecensus_desktop.exe"; Description: "{cm:LaunchProgram,Codecensus}"; Flags: nowait postinstall skipifsilent
