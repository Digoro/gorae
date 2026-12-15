; Gorae 설치기 (Inno Setup 7). scripts\build-installer.ps1 이 아래 정의값을 넘겨서 컴파일한다.
;   /DAppVersion=0.1.0 /DSourceExe=... /DRootfsTar=... /DCliDir=... /DThirdParty=... /DIconFile=... /DOutDir=...
;   (선택) /DWebView2Exe=...  WebView2 런타임 오프라인 설치기. 주면 런타임이 없는 PC에서 설치 중에 설치한다.
;
; 사용자 단위 설치(관리자 권한 불필요). 설치 폴더 구성
;   {app}\gorae.exe, gorae-rootfs.tar, THIRD_PARTY.md, licenses\*, bin\docker.exe, bin\cli-plugins\*
; 설치 마지막에 `gorae.exe --setup ...`으로 데이터 위치·자동 시작·docker 연동을 적용한다(src-tauri/src/cli.rs).
; WSL2는 설치하지 않는다(안내만). 엔진 데이터(WSL 배포판)는 설치 폴더가 아니라 고른 위치에 첫 실행 때 만들어진다.

#ifndef AppVersion
  #error AppVersion 이 필요합니다 (scripts\build-installer.ps1 로 빌드하세요)
#endif

[Setup]
AppId={{6B0C5E0A-4D0F-4C34-9B7B-5E0D7C2A91F3}
AppName=Gorae
AppVersion={#AppVersion}
AppPublisher=Gorae
DefaultDirName={localappdata}\Programs\Gorae
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir={#OutDir}
OutputBaseFilename=Gorae-Setup-{#AppVersion}
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\gorae.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
UsePreviousTasks=yes
CloseApplications=no
RestartApplications=no

[Languages]
Name: "korean"; MessagesFile: "compiler:Languages\Korean.isl"

[Tasks]
Name: "integrate"; Description: "터미널에서 docker 명령 사용 (환경 변수 DOCKER_HOST, PATH, docker context 설정)"; GroupDescription: "추가 작업:"
Name: "autostart"; Description: "Windows에 로그인할 때 Gorae를 트레이에서 자동으로 시작"; GroupDescription: "추가 작업:"; Flags: unchecked
Name: "desktopicon"; Description: "바탕 화면에 바로 가기 만들기"; GroupDescription: "추가 작업:"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "gorae.exe"; Flags: ignoreversion
Source: "{#RootfsTar}"; DestDir: "{app}"; DestName: "gorae-rootfs.tar"; Flags: ignoreversion
Source: "{#CliDir}\*"; DestDir: "{app}\bin"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#ThirdParty}"; DestDir: "{app}"; DestName: "THIRD_PARTY.md"; Flags: ignoreversion
Source: "{#LicensesDir}\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
#ifdef WebView2Exe
Source: "{#WebView2Exe}"; DestDir: "{tmp}"; Flags: dontcopy
#endif

[Icons]
Name: "{userprograms}\Gorae"; Filename: "{app}\gorae.exe"
Name: "{userdesktop}\Gorae"; Filename: "{app}\gorae.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\gorae.exe"; Description: "Gorae 실행"; Flags: nowait postinstall skipifsilent

[Code]
const
  MIN_FREE_BYTES = 5000000000;   { 엔진 데이터를 두기에 너무 좁은 드라이브(앱의 첫 실행 화면과 같은 기준) }
  GB = 1000000000;
  MAX_DRIVES = 8;
  WEBVIEW2_CLIENT = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  APP_MUTEX = 'Gorae-AppMutex';

function GetDriveTypeW(RootPathName: String): UINT; external 'GetDriveTypeW@kernel32.dll stdcall';

var
  DataPage: TWizardPage;
  DriveRadios: array of TNewRadioButton;
  DrivePaths: array of String;
  DriveFree: array of Int64;
  DriveIsSystem: array of Boolean;
  PathEdit: TNewEdit;
  InfoLabel: TNewStaticText;
  DataPath: String;
  DataPageUsed: Boolean;

{ ---------- 공통 ---------- }

function FormatFree(Bytes: Int64): String;
begin
  if Bytes >= GB then
    Result := Format('%d.%d GB', [Bytes div GB, ((Bytes * 10) div GB) mod 10])
  else
    Result := Format('%d MB', [Bytes div 1000000]);
end;

function IsDirEmpty(const Dir: String): Boolean;
var
  R: TFindRec;
begin
  Result := True;
  if FindFirst(AddBackslash(Dir) + '*', R) then
  try
    repeat
      if (R.Name <> '.') and (R.Name <> '..') then
      begin
        Result := False;
        Break;
      end;
    until not FindNext(R);
  finally
    FindClose(R);
  end;
end;

function ConfigFile: String;
begin
  Result := ExpandConstant('{userappdata}\gorae\config.toml');
end;

{ 이미 위치를 골라 둔 설치(업그레이드·재설치)인지 }
function HasChosenDataDir: Boolean;
var
  Text: AnsiString;
begin
  Result := FileExists(ConfigFile) and LoadStringFromFile(ConfigFile, Text) and (Pos('data_dir', String(Text)) > 0);
end;

{ ---------- WebView2 런타임 ---------- }

function WebView2Installed: Boolean;
var
  V: String;
begin
  Result := (RegQueryStringValue(HKLM32, WEBVIEW2_CLIENT, 'pv', V) or RegQueryStringValue(HKCU, WEBVIEW2_CLIENT, 'pv', V))
            and (V <> '') and (V <> '0.0.0.0');
end;

{ ---------- 실행 중인 Gorae 끝내기 (업그레이드·제거 전) ---------- }

function StopRunningGorae(const Exe: String): Boolean;
var
  Code, I: Integer;
begin
  Result := True;
  if not CheckForMutexes(APP_MUTEX) then Exit;
  if FileExists(Exe) then Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  { 엔진을 정상 종료(컨테이너 정지)하는 데 몇 초 걸린다. 최대 60초 기다린다. }
  for I := 1 to 120 do
  begin
    if not CheckForMutexes(APP_MUTEX) then Exit;
    Sleep(500);
  end;
  Result := not CheckForMutexes(APP_MUTEX);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if not StopRunningGorae(ExpandConstant('{app}\gorae.exe')) then
    Result := 'Gorae가 실행 중이라 끝낼 수 없습니다. 트레이의 Gorae 아이콘에서 "종료"를 누른 뒤 다시 시도하세요.';
end;

function InitializeUninstall: Boolean;
begin
  Result := True;
  if not StopRunningGorae(ExpandConstant('{app}\gorae.exe')) then
  begin
    MsgBox('Gorae가 실행 중이라 끝낼 수 없습니다. 트레이의 Gorae 아이콘에서 "종료"를 누른 뒤 다시 시도하세요.', mbError, MB_OK);
    Result := False;
  end;
end;

{ ---------- 데이터 위치 선택 페이지 (시안 Installer.dc.html) ---------- }

procedure UpdateInfo;
var
  I, Sel: Integer;
  L: String;
begin
  PathEdit.Text := DataPath;
  Sel := -1;
  for I := 0 to GetArrayLength(DriveRadios) - 1 do
  begin
    DriveRadios[I].Checked := CompareText(DrivePaths[I], DataPath) = 0;
    if DriveRadios[I].Checked then Sel := I;
  end;
  L := Uppercase(Copy(DataPath, 1, 2));
  for I := 0 to GetArrayLength(DriveRadios) - 1 do
    if Uppercase(Copy(DrivePaths[I], 1, 2)) = L then Sel := I;
  if Sel < 0 then
  begin
    InfoLabel.Caption := '';
    Exit;
  end;
  if DriveIsSystem[Sel] then
  begin
    InfoLabel.Font.Color := $1A6BB4;
    InfoLabel.Caption := L + ' 드라이브 여유 공간이 ' + FormatFree(DriveFree[Sel]) + '입니다. 이미지가 쌓이면 빠르게 줄어드니 다른 드라이브를 권장합니다.';
  end else
  begin
    InfoLabel.Font.Color := $3C8A15;
    InfoLabel.Caption := '여유 공간이 충분합니다.';
  end;
end;

procedure DriveRadioClick(Sender: TObject);
var
  I: Integer;
begin
  for I := 0 to GetArrayLength(DriveRadios) - 1 do
    if DriveRadios[I] = Sender then DataPath := DrivePaths[I];
  UpdateInfo;
end;

procedure BrowseClick(Sender: TObject);
var
  Dir: String;
begin
  Dir := DataPath;
  if BrowseForFolder('Docker 엔진 데이터를 저장할 폴더를 선택하세요', Dir, True) then
  begin
    DataPath := RemoveBackslashUnlessRoot(Dir);
    UpdateInfo;
  end;
end;

procedure CreateDataPage;
var
  Idx: Integer;
  Letter: Char;
  Root, SysLetter: String;
  Free, Total: Int64;
  N, Top: Integer;
  R: TNewRadioButton;
  Browse: TNewButton;
  Hint: TNewStaticText;
begin
  DataPage := CreateCustomPage(wpSelectTasks, 'Docker 엔진 저장 위치',
    'Docker 엔진이 저장될 위치를 선택하세요');
  SysLetter := Uppercase(Copy(ExpandConstant('{localappdata}'), 1, 2));
  N := 0;
  Top := 0;
  for Idx := Ord('C') to Ord('Z') do
  begin
    Letter := Chr(Idx);
    Root := Letter + ':\';
    if (N < MAX_DRIVES) and DirExists(Root) and (GetDriveTypeW(Root) = 3) and GetSpaceOnDisk64(Root, Free, Total) then
    begin
      SetArrayLength(DriveRadios, N + 1);
      SetArrayLength(DrivePaths, N + 1);
      SetArrayLength(DriveFree, N + 1);
      SetArrayLength(DriveIsSystem, N + 1);
      DriveIsSystem[N] := (Letter + ':') = SysLetter;
      if DriveIsSystem[N] then
        DrivePaths[N] := ExpandConstant('{localappdata}\gorae\wsl')
      else
        DrivePaths[N] := Letter + ':\gorae\wsl';
      DriveFree[N] := Free;
      R := TNewRadioButton.Create(DataPage);
      R.Parent := DataPage.Surface;
      R.Left := 0;
      R.Top := Top;
      R.Width := DataPage.SurfaceWidth;
      R.Height := ScaleY(22);
      R.Caption := DrivePaths[N] + '    (여유 ' + FormatFree(Free) + ')';
      if Free < MIN_FREE_BYTES then
      begin
        R.Caption := R.Caption + ' - 공간 부족 (5 GB 이상 필요)';
        R.Enabled := False;
      end;
      R.OnClick := @DriveRadioClick;
      DriveRadios[N] := R;
      Top := Top + ScaleY(26);
      N := N + 1;
    end;
  end;

  PathEdit := TNewEdit.Create(DataPage);
  PathEdit.Parent := DataPage.Surface;
  PathEdit.Left := 0;
  PathEdit.Top := Top + ScaleY(8);
  PathEdit.Width := DataPage.SurfaceWidth - ScaleX(100);
  PathEdit.ReadOnly := True;

  Browse := TNewButton.Create(DataPage);
  Browse.Parent := DataPage.Surface;
  Browse.Left := PathEdit.Width + ScaleX(8);
  Browse.Top := PathEdit.Top - 1;
  Browse.Width := ScaleX(92);
  Browse.Height := PathEdit.Height + 2;
  Browse.Caption := '찾아보기...';
  Browse.OnClick := @BrowseClick;

  InfoLabel := TNewStaticText.Create(DataPage);
  InfoLabel.Parent := DataPage.Surface;
  InfoLabel.Left := 0;
  InfoLabel.Top := PathEdit.Top + PathEdit.Height + ScaleY(10);
  InfoLabel.Width := DataPage.SurfaceWidth;
  InfoLabel.AutoSize := False;
  InfoLabel.WordWrap := True;
  InfoLabel.Height := ScaleY(34);

  Hint := TNewStaticText.Create(DataPage);
  Hint.Parent := DataPage.Surface;
  Hint.Left := 0;
  Hint.Top := InfoLabel.Top + InfoLabel.Height + ScaleY(8);
  Hint.Width := DataPage.SurfaceWidth;
  Hint.AutoSize := False;
  Hint.WordWrap := True;
  Hint.Height := ScaleY(60);
  Hint.Caption := 'Gorae 프로그램은 %LOCALAPPDATA%\Programs\Gorae에 설치됩니다. 엔진 데이터는 선택한 위치에 ext4.vhdx 한 파일로 저장됩니다. ' +
    '설치 후에도 설정에서 위치를 옮길 수 있고, 지운 이미지의 공간은 설정의 ''디스크 정리''로 돌려받을 수 있습니다. 비어 있거나 아직 없는 폴더를 고르세요.';
end;

procedure InitializeWizard;
begin
  DataPath := ExpandConstant('{param:DATADIR|}');   { 자동 설치(/SILENT): /DATADIR=D:\gorae\wsl }
  CreateDataPage;
  DataPageUsed := not HasChosenDataDir;
  if DataPath = '' then
    DataPath := ExpandConstant('{localappdata}\gorae\wsl');
  UpdateInfo;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := False;
  if (DataPage <> nil) and (PageID = DataPage.ID) then
    Result := not DataPageUsed;   { 이미 위치를 골라 둔 설치는 묻지 않는다(데이터는 그대로) }
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  I: Integer;
begin
  Result := True;
  if (DataPage <> nil) and (CurPageID = DataPage.ID) then
  begin
    if (Length(DataPath) < 3) or (DataPath[2] <> ':') then
    begin
      MsgBox('드라이브 문자가 있는 폴더(예: D:\gorae\wsl)를 선택하세요.', mbError, MB_OK);
      Result := False;
    end else if DirExists(DataPath) and not IsDirEmpty(DataPath) then
    begin
      MsgBox('비어 있지 않은 폴더입니다. 비어 있거나 아직 없는 폴더를 선택하세요:' + #13#10 + DataPath, mbError, MB_OK);
      Result := False;
    end else
    begin
      for I := 0 to GetArrayLength(DriveRadios) - 1 do
        if (Uppercase(Copy(DrivePaths[I], 1, 2)) = Uppercase(Copy(DataPath, 1, 2))) and (DriveFree[I] < MIN_FREE_BYTES) then
        begin
          MsgBox('선택한 드라이브의 여유 공간이 부족합니다 (5 GB 이상 필요).', mbError, MB_OK);
          Result := False;
        end;
    end;
  end;
end;

{ ---------- 설치 마무리 ---------- }

function SetupArgs: String;
begin
  Result := '--setup';
  if DataPageUsed then Result := Result + ' --data-dir "' + DataPath + '"';
  if WizardIsTaskSelected('autostart') then Result := Result + ' --autostart';
  if WizardIsTaskSelected('integrate') then Result := Result + ' --integrate';
end;

procedure InstallWebView2IfNeeded;
var
  Code: Integer;
  Started: Boolean;
  Why: String;
begin
  if WebView2Installed then Exit;
  Code := -1;
  Why := '';
#ifdef WebView2Exe
  WizardForm.StatusLabel.Caption := 'WebView2 런타임을 설치하는 중...';
  ExtractTemporaryFile('MicrosoftEdgeWebView2RuntimeInstallerX64.exe');
  Started := Exec(ExpandConstant('{tmp}\MicrosoftEdgeWebView2RuntimeInstallerX64.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Log('WebView2 설치기 실행: started=' + IntToStr(Ord(Started)) + ' 종료 코드=' + IntToStr(Code));
  if not Started then
    Why := '설치기를 실행하지 못했습니다(백신이나 회사 정책이 막았을 수 있습니다).'
  else if Code <> 0 then
    Why := '설치기가 오류로 끝났습니다(종료 코드 ' + IntToStr(Code) + '). 관리자 권한이 필요하거나 회사 정책이 설치를 막았을 수 있습니다.';
#else
  Why := '이 설치 파일에는 WebView2 설치기가 들어 있지 않습니다.';
#endif
  if not WebView2Installed then
    SuppressibleMsgBox('Microsoft Edge WebView2 런타임이 없어서 Gorae 화면이 뜨지 않습니다.' + #13#10 + Why + #13#10#13#10 +
      '관리자 권한으로 "Evergreen Standalone Installer"를 설치한 뒤 Gorae를 실행하세요:' + #13#10 +
      'https://developer.microsoft.com/microsoft-edge/webview2' + #13#10 +
      '회사 PC에서 막혀 있으면 IT 담당자에게 WebView2 런타임 설치를 요청하세요. (엔진 자체는 화면과 상관없이 동작합니다.)',
      mbInformation, MB_OK, IDOK);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    InstallWebView2IfNeeded;

    WizardForm.StatusLabel.Caption := '설정을 적용하는 중...';
    if not Exec(ExpandConstant('{app}\gorae.exe'), SetupArgs, '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      SuppressibleMsgBox('일부 설정을 적용하지 못했습니다. Gorae를 실행한 뒤 설정 화면에서 다시 지정할 수 있습니다.' + #13#10 +
        '(자세한 내용: %LOCALAPPDATA%\gorae\logs)', mbInformation, MB_OK, IDOK);

    Log('wsl.exe: sys=' + IntToStr(Ord(FileExists(ExpandConstant('{sys}\wsl.exe')))) + ' win-System32=' + IntToStr(Ord(FileExists(ExpandConstant('{win}\System32\wsl.exe')))) + ' Sysnative=' + IntToStr(Ord(FileExists(ExpandConstant('{win}\Sysnative\wsl.exe')))));
    if not (FileExists(ExpandConstant('{sys}\wsl.exe')) or FileExists(ExpandConstant('{win}\System32\wsl.exe')) or FileExists(ExpandConstant('{win}\Sysnative\wsl.exe'))) then
      SuppressibleMsgBox('이 PC에는 WSL이 설치되어 있지 않습니다. Gorae는 WSL2가 필요합니다.' + #13#10 +
        '관리자 PowerShell에서 "wsl --install --no-distribution"을 실행하고 PC를 다시 시작하세요. ' +
        '인터넷이 없는 PC에서는 WSL 설치 파일(msi)을 따로 준비해야 합니다. Gorae를 처음 실행하면 같은 안내가 표시됩니다.',
        mbInformation, MB_OK, IDOK);
  end;
end;

{ ---------- 제거 ---------- }

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
  Args: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    Args := '--uninstall-cleanup';
    { 자동 제거(/SILENT)에서는 데이터를 지우지 않는다. 대화형에서만 묻고, 기본은 "아니오"(보존). }
    if (not UninstallSilent) and
       (MsgBox('엔진 데이터(받아 둔 이미지, 컨테이너, 볼륨)도 함께 삭제할까요?' + #13#10 +
               '"아니오"를 누르면 데이터는 그대로 남고, 나중에 다시 설치하면 이어서 쓸 수 있습니다.',
               mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES) then
      Args := Args + ' --remove-data';
    Exec(ExpandConstant('{app}\gorae.exe'), Args, '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;
