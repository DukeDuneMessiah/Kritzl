[Setup]
AppId=ch.kritzel.desktop
AppName=Kritzl
AppVersion={#ReleaseVersion}
AppPublisher=Kritzl
AppPublisherURL=https://github.com/DukeDuneMessiah/Kritzl
DefaultDirName={localappdata}\Programs\Kritzl
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=yes
RestartApplications=no
UninstallDisplayIcon={app}\Kritzl.exe
SetupIconFile=kritzl.ico
OutputDir=..\..\release
OutputBaseFilename=Kritzl-Setup
WizardStyle=modern
Compression=lzma2

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\..\release\kritzl-windows-x64.exe"; DestDir: "{app}"; DestName: "Kritzl.exe"; Flags: ignoreversion

; Up to 0.8.0 the app was called Kritzel. Updates stay in the folder of the old installation.
[InstallDelete]
Type: files; Name: "{app}\Kritzel.exe"
Type: files; Name: "{userprograms}\Kritzel.lnk"
Type: files; Name: "{userdesktop}\Kritzel.lnk"

[Icons]
Name: "{userprograms}\Kritzl"; Filename: "{app}\Kritzl.exe"
Name: "{userdesktop}\Kritzl"; Filename: "{app}\Kritzl.exe"; Tasks: desktopicon
