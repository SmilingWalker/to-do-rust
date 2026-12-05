; Installer for 待办清单, built by scripts\package.ps1 when Inno Setup 6 is installed:
;   ISCC.exe installer.iss /DVersion=0.1.0
; The app is a single exe and keeps its data next to itself (or wherever the
; user points it), so the installer only has to put the exe and the license
; text somewhere and offer a shortcut.

#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppName=待办清单
AppVersion={#Version}
AppPublisher=todo-app
DefaultDirName={autopf}\todo-app
DefaultGroupName=待办清单
UninstallDisplayIcon={app}\todo-app.exe
OutputDir=..\dist
OutputBaseFilename=todo-app-{#Version}-setup
Compression=lzma2
SolidCompression=yes
; The per-user Run key is all the app needs to start at login.
PrivilegesRequired=lowest
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "chinesesimp"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "autostart"; Description: "开机自动启动"; GroupDescription: "其他："
Name: "desktopicon"; Description: "在桌面上放一个快捷方式"; GroupDescription: "其他："

[Files]
Source: "..\target\release\todo-app.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\待办清单"; Filename: "{app}\todo-app.exe"
Name: "{group}\卸载 待办清单"; Filename: "{uninstallexe}"
Name: "{autodesktop}\待办清单"; Filename: "{app}\todo-app.exe"; Tasks: desktopicon

; The same value the app writes itself (platform\autostart.rs), so the setting
; in the app and the installer do not fight.
[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "todo-app"; ValueData: """{app}\todo-app.exe"" --autostart"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\todo-app.exe"; Description: "运行 待办清单"; Flags: nowait postinstall skipifsilent

; Data is left in place on uninstall: it is the user's, and they may reinstall.
[UninstallDelete]
