; Windows 用インストーラ。package.ps1 から呼ぶ。
; 管理者権限なしで、利用者ごとの場所に入れる。
; AppId は改名前 (RustPulsar) と同じ。変えると、更新ではなく二重に入る。

#ifndef AppVersion
  #error package.ps1 から実行してください
#endif
#define Root "..\.."

[Setup]
AppId={{B7C6E0B1-5D0B-4C55-9D0E-6A1F3C2E8D47}
AppName=GearStow
AppVersion={#AppVersion}
AppPublisher=jiramas64
AppPublisherURL=https://github.com/jiramas64/GearStow
DefaultDirName={autopf}\GearStow
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
ChangesEnvironment=yes
LicenseFile={#Root}\LICENSE
SetupIconFile={#Root}\assets\gearstow.ico
UninstallDisplayIcon={app}\gearstow-gui.exe
VersionInfoVersion={#AppVersion}
WizardStyle=modern
SolidCompression=yes
OutputDir={#Root}\dist
OutputBaseFilename=GearStow-{#AppVersion}-windows-x64-setup

[Languages]
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
ja.AddToPath=コマンド gearstow をターミナルから使えるようにする (PATH に追加)
en.AddToPath=Make the gearstow command available in terminals (add to PATH)
ja.Agent=Logitech M650 のボタンを割り当て直す常駐ツールも入れる (試作)
en.Agent=Also install the background tool that remaps Logitech M650 buttons (experimental, Japanese UI)
ja.AgentName=GearStow 常駐ツール
en.AgentName=GearStow Background Tool
ja.AgentBusy=常駐ツールを終了できませんでした。通知領域のアイコンから終了して、もう一度試してください。
en.AgentBusy=The background tool could not be closed. Exit it from its notification area icon and try again.

[Tasks]
Name: "agent"; Description: "{cm:Agent}"; Flags: unchecked
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "path"; Description: "{cm:AddToPath}"; Flags: unchecked

; 改名前の版から更新したときに残るもの
[InstallDelete]
Type: files; Name: "{app}\rpulsar.exe"
Type: files; Name: "{app}\rpulsar-gui.exe"
Type: files; Name: "{autoprograms}\RustPulsar.lnk"
Type: files; Name: "{autodesktop}\RustPulsar.lnk"
; 更新のときに、常駐ツールを入れないほうに変えた
Type: files; Name: "{app}\gearstow-tray.exe"; Tasks: not agent
Type: files; Name: "{app}\gearstow-agent.exe"; Tasks: not agent
Type: files; Name: "{autoprograms}\{cm:AgentName}.lnk"; Tasks: not agent

[Files]
Source: "{#Root}\target\release\gearstow.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\target\release\gearstow-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\target\release\gearstow-tray.exe"; DestDir: "{app}"; Flags: ignoreversion; Tasks: agent
Source: "{#Root}\target\release\gearstow-agent.exe"; DestDir: "{app}"; Flags: ignoreversion; Tasks: agent
Source: "{#Root}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\CHANGELOG.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\GearStow"; Filename: "{app}\gearstow-gui.exe"
Name: "{autodesktop}\GearStow"; Filename: "{app}\gearstow-gui.exe"; Tasks: desktopicon
Name: "{autoprograms}\{cm:AgentName}"; Filename: "{app}\gearstow-tray.exe"; Tasks: agent

[Run]
Filename: "{app}\gearstow-gui.exe"; Description: "{cm:LaunchProgram,GearStow}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\gearstow-tray.exe"; Description: "{cm:LaunchProgram,{cm:AgentName}}"; Flags: nowait postinstall skipifsilent unchecked; Tasks: agent; Check: not AgentWasRunning

[Code]
const
  EnvKey = 'Environment';
  { gearstow-tray.exe の終了コード }
  AgentStopped = 0;
  AgentFailed = 1;
  AgentNotRunning = 2;

var
  WasRunning: Boolean;

function AgentWasRunning: Boolean;
begin
  Result := WasRunning;
end;

{ 入っている常駐ツールを終わらせる。マウスを元に戻し終えるまで待つ }
function StopAgent(Params: string): Integer;
var
  Exe: string;
begin
  Result := AgentNotRunning;
  Exe := ExpandConstant('{app}\gearstow-tray.exe');
  if FileExists(Exe) and not Exec(Exe, Params, '', SW_HIDE, ewWaitUntilTerminated, Result) then
    Result := AgentFailed;
end;

{ 使用中のファイルを調べる前に呼ばれる }
function PrepareToInstall(var NeedsRestart: Boolean): string;
var
  Params: string;
begin
  Result := '';
  if WizardIsTaskSelected('agent') then
    Params := '--quit'
  else
    Params := '--uninstall';
  case StopAgent(Params) of
    AgentStopped: WasRunning := True;
    AgentFailed: Result := CustomMessage('AgentBusy');
  end;
end;

procedure AddToPath(Dir: string);
var
  Path: string;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Path) then
    Path := '';
  if Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';') > 0 then
    exit;
  if (Path <> '') and (Path[Length(Path)] <> ';') then
    Path := Path + ';';
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Path + Dir);
end;

procedure RemoveFromPath(Dir: string);
var
  Path: string;
  At: Integer;
begin
  if not RegQueryStringValue(HKCU, EnvKey, 'Path', Path) then
    exit;
  At := Pos(';' + Lowercase(Dir) + ';', ';' + Lowercase(Path) + ';');
  if At = 0 then
    exit;
  { 先頭に ; を足して探したので、At はそのまま Path の中での開始位置になる }
  Delete(Path, At, Length(Dir) + 1);
  if (At > Length(Path)) and (Path <> '') and (Path[Length(Path)] = ';') then
    Delete(Path, Length(Path), 1);
  RegWriteExpandStringValue(HKCU, EnvKey, 'Path', Path);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  { 更新の前に動いていたなら、新しいほうで再開する }
  if (CurStep = ssPostInstall) and WasRunning and WizardIsTaskSelected('agent') then
    Exec(ExpandConstant('{app}\gearstow-tray.exe'), '', '', SW_SHOWNORMAL, ewNoWait, Code);
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('path') then
    AddToPath(ExpandConstant('{app}'));
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    StopAgent('--uninstall');
  if CurUninstallStep = usPostUninstall then
    RemoveFromPath(ExpandConstant('{app}'));
end;
