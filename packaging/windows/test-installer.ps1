# インストーラを実際に動かして確かめる。GitHub Actions 用。
# 使っている PC で実行すると、入っている GearStow を消してしまうので動かさない。

param([Parameter(Mandatory)][string]$Setup)

$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'GitHub Actions でだけ実行してください' }

$dir = Join-Path $env:RUNNER_TEMP 'gearstow-test'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$config = "$env:APPDATA\GearStow\agent.json"

function Assert-That([bool]$Condition, [string]$What) {
    if (-not $Condition) { throw "確認に失敗: $What" }
    Write-Host "OK: $What"
}

function Install-Setup([string]$Tasks) {
    # -Wait は、インストーラが起動した常駐ツールの終了まで待ってしまう
    $p = Start-Process $Setup "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /DIR=`"$dir`" /TASKS=`"$Tasks`"" -PassThru
    $null = $p.Handle
    if (-not $p.WaitForExit(120000)) { throw 'インストールが終わらない' }
    if ($p.ExitCode -ne 0) { throw "インストールに失敗: $($p.ExitCode)" }
}

function Get-Tray { @(Get-Process gearstow-tray -ErrorAction SilentlyContinue) }

function Wait-Until([scriptblock]$Condition, [string]$What) {
    for ($i = 0; $i -lt 60 -and -not (& $Condition); $i++) { Start-Sleep -Milliseconds 500 }
    Assert-That (& $Condition) $What
}

function Start-Tray {
    Start-Process "$dir\gearstow-tray.exe"
    # 設定ファイルは、ウィンドウを作る前にできる
    Wait-Until { (Get-Tray).Count -eq 1 -and (Test-Path $config) } '常駐ツールが動いている'
    Start-Sleep 2
}

Install-Setup ''
& "$dir\gearstow.exe" --version
Assert-That ($LASTEXITCODE -eq 0) 'コマンドが動く'
Assert-That (-not (Test-Path "$dir\gearstow-tray.exe")) '選ばなければ、常駐ツールは入らない'

Install-Setup 'agent'
Assert-That (Test-Path "$dir\gearstow-tray.exe") '選ぶと、常駐ツールが入る'
Assert-That ((Get-Tray).Count -eq 0) '入れただけでは動き出さない'

Start-Tray
$before = (Get-Tray)[0].Id
Install-Setup 'agent'
Wait-Until { (Get-Tray).Count -eq 1 -and (Get-Tray)[0].Id -ne $before } '更新のあと、常駐ツールが再開する'
Start-Sleep 2

if (-not (Test-Path $run)) { New-Item $run | Out-Null }
Set-ItemProperty $run GearStow "`"$dir\gearstow-tray.exe`""
Install-Setup ''
Assert-That ((Get-Tray).Count -eq 0) '選ばずに更新すると、常駐ツールが終わる'
Assert-That (-not (Test-Path "$dir\gearstow-tray.exe")) '選ばずに更新すると、常駐ツールが消える'
Assert-That ($null -eq (Get-ItemProperty $run).GearStow) '選ばずに更新すると、自動起動の登録も消える'

Install-Setup 'agent'
Set-ItemProperty $run GearStow "`"$dir\gearstow-tray.exe`""
Start-Tray
Start-Process "$dir\unins000.exe" '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait
Wait-Until { -not (Test-Path $dir) } 'アンインストールで、フォルダーごと消える'
Assert-That ((Get-Tray).Count -eq 0) 'アンインストールで、常駐ツールが終わる'
Assert-That ($null -eq (Get-ItemProperty $run).GearStow) 'アンインストールで、自動起動の登録も消える'
Assert-That (Test-Path $config) '設定ファイルは残る'
