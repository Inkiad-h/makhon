; Makhon installer (Inno Setup 6). Built by build.ps1, which passes the version and folders:
;   ISCC /DAppVersion=0.1.2 /DArch=x64 /DSourceDir=..\dist\Makhon /DOutputDir=..\dist installer\makhon.iss
;
; The window (one page, like the Windows 11 App Installer) is in window.iss.
; Per-user install into %LOCALAPPDATA%\Programs\Makhon: no admin rights, no UAC prompt.
; makhon.exe adds its own "start with Windows" entry when it runs; uninstalling removes it.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
; x64 or arm64. The x64 setup also runs on ARM64 Windows 11 (emulated).
#ifndef Arch
  #define Arch "x64"
#endif
#if Arch == "arm64"
  #define Architectures "arm64"
  #define Suffix "-arm64"
#else
  #define Architectures "x64compatible"
  #define Suffix ""
#endif
#ifndef SourceDir
  #define SourceDir "..\dist\Makhon"
#endif
#ifndef OutputDir
  #define OutputDir "..\dist"
#endif

#define AppGuid "6F0C2E7A-8B9B-4C5E-9E2B-4D61A3B7C0F1"

[Setup]
AppId={{{#AppGuid}}
AppName=Makhon
AppVersion={#AppVersion}
AppVerName=Makhon {#AppVersion}
AppPublisher=Indiscreet.studio
AppPublisherURL=https://indiscreet.studio/
AppSupportURL=https://github.com/Inkiad-h/makhon/issues
AppUpdatesURL=https://github.com/Inkiad-h/makhon/releases
AppCopyright=Copyright (c) 2026 Inkiad Haider. MIT License.
VersionInfoVersion={#AppVersion}
VersionInfoCompany=Indiscreet.studio
VersionInfoDescription=Makhon setup
DefaultDirName={autopf}\Makhon
DisableProgramGroupPage=yes
DisableWelcomePage=yes
DisableDirPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed={#Architectures}
ArchitecturesInstallIn64BitMode={#Architectures}
MinVersion=10.0.19041
OutputDir={#OutputDir}
OutputBaseFilename=Makhon-{#AppVersion}{#Suffix}-Setup
SetupIconFile=..\assets\makhon.ico
WizardSmallImageFile=..\assets\makhon.png
UninstallDisplayIcon={app}\makhon.exe
UninstallDisplayName=Makhon
WizardStyle=modern dynamic
Compression=lzma2/ultra64
SolidCompression=yes
CloseApplications=no

[Tasks]
Name: desktopicon; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[InstallDelete]
; Files left by an older version that this one no longer ships.
Type: filesandordirs; Name: "{app}\settings"

[Icons]
Name: "{autoprograms}\Makhon"; Filename: "{app}\makhon.exe"; Comment: "Smooth scrolling for every Windows app"
Name: "{autodesktop}\Makhon"; Filename: "{app}\makhon.exe"; Tasks: desktopicon

[Registry]
; Not written here: only removed on uninstall (makhon.exe adds it itself).
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "Makhon"; ValueType: none; Flags: uninsdeletevalue

[UninstallDelete]
; Downloaded updates. Settings (and their backups) stay unless the question below says otherwise.
Type: filesandordirs; Name: "{localappdata}\Makhon\updates"

#include "window.iss"

[Code]
// Ask any running Makhon (engine and settings window) to close, and wait for it.
procedure CloseMakhon(Exe: String);
var
  Code, I: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM Makhon.Settings.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if FileExists(Exe) then
    Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 50 do
  begin
    if FindWindowByClassName('Makhon.Core') = 0 then Break;
    Sleep(100);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  // The new makhon.exe can stop any running copy, wherever it was started from.
  ExtractTemporaryFile('makhon.exe');
  CloseMakhon(ExpandConstant('{tmp}\makhon.exe'));
  if FindWindowByClassName('Makhon.Core') <> 0 then
    Result := 'Makhon is still running. Quit it from its tray icon, then try again.'
  else
    Result := '';
  Problem := Result;
end;

procedure InitializeWizard();
begin
  BuildWindow;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  // The one page is the wizard's Ready page. With "Launch when ready" on, finishing needs no page.
  Result := (PageID = wpSelectTasks) or ((PageID = wpFinished) and LaunchAfter);
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  WindowPageChanged(CurPageID);
end;

procedure CurInstallProgressChanged(CurProgress, MaxProgress: Integer);
begin
  WindowProgress(CurProgress, MaxProgress);
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  // Nothing has happened yet, so just close. Stopping halfway still asks.
  if CurPageID <> wpInstalling then Confirm := False;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if (CurStep = ssDone) and LaunchAfter and not WizardSilent then
    ExecAsOriginalUser(ExpandConstant('{app}\makhon.exe'), '', ExpandConstant('{app}'), SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure DeinitializeSetup();
begin
  CloseWindowPainting;
end;

function InitializeUninstall(): Boolean;
begin
  CloseMakhon(ExpandConstant('{app}\makhon.exe'));
  Result := True;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if (CurUninstallStep = usPostUninstall) and not UninstallSilent then
    if MsgBox('Also remove your Makhon settings?' #13#10#13#10 +
              'Keep them if you plan to install Makhon again.',
              mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
    begin
      DelTree(ExpandConstant('{userappdata}\Makhon'), True, True, True);
      DelTree(ExpandConstant('{localappdata}\Makhon'), True, True, True);
    end;
end;
