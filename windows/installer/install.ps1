# Kanade（Windows 版）を入れる。管理者の PowerShell で、このファイルのあるフォルダ（配布物の Kanade フォルダ）から実行する
#   powershell -ExecutionPolicy Bypass -File install.ps1
# 本体は C:\Program Files\Kanade、辞書・モデルは %LOCALAPPDATA%\Kanade\data、設定は %APPDATA%\Kanade（消さない）
#requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
$src = $PSScriptRoot
$dest = Join-Path $env:ProgramFiles 'Kanade'
$clsid = '{92CD23E6-D514-4099-84D0-81969040EE41}'
$tip = "0411:$clsid{92A70E2C-B06A-4AD4-B6CB-7B6DF9CED95E}"

# 出す文字は Windows の表示言語に合わせる（<言語>\Installer.psd1。日本語でなければ英語）
$S = $null
Import-LocalizedData -BindingVariable S -FileName Installer.psd1 -ErrorAction SilentlyContinue
if (-not $S) { Import-LocalizedData -BindingVariable S -FileName Installer.psd1 -UICulture en-US }

Write-Host ($S.Installing -f $dest)

# 動いているエンジンを止める（ネイティブの DLL を置き換えられるように）
# Windows PowerShell 5 の Get-Process は CommandLine を持たないので、CIM でコマンドラインを見る
Get-CimInstance Win32_Process -Filter "name='java.exe' or name='javaw.exe'" | Where-Object { $_.CommandLine -like '*dev.mooma.kanade.desktop.MainKt*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Get-CimInstance Win32_Process -Filter "name='kanade-engine.exe'" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 500

# エンジンは配布物の中身で決まる: bin\kanade-engine.exe があれば Rust 版、無ければ Kotlin 版（runtime と lib）
$rust = Test-Path (Join-Path $src 'bin\kanade-engine.exe')

New-Item -ItemType Directory -Force $dest | Out-Null
foreach ($dir in 'runtime', 'lib', 'bin', 'native', 'settings') {
    $target = Join-Path $dest $dir
    if (Test-Path $target) { Remove-Item -Recurse -Force $target }
    $source = Join-Path $src $dir
    if (Test-Path $source) { Copy-Item -Recurse $source $target }
}
Copy-Item (Join-Path $src 'uninstall.ps1') $dest -Force
# アンインストールの文字
foreach ($culture in 'en-US', 'ja-JP') { Copy-Item -Recurse -Force (Join-Path $src $culture) $dest }
Copy-Item (Join-Path $src 'THIRD-PARTY.md') $dest -Force -ErrorAction SilentlyContinue

# TSF の DLL は、使っているアプリが読み込んだままだと上書きできないので、毎回別の名前で置いて登録し直す（古いものは使われなくなってから消す）
$tsfDir = Join-Path $dest 'tsf'
New-Item -ItemType Directory -Force $tsfDir | Out-Null
$dll = Join-Path $tsfDir ('kanade_tsf-' + (Get-Date -Format 'yyyyMMddHHmmss') + '.dll')
Copy-Item (Join-Path $src 'tsf\kanade_tsf.dll') $dll
$p = Start-Process regsvr32 -ArgumentList '/s', "`"$dll`"" -Wait -PassThru
if ($p.ExitCode -ne 0) { throw ($S.RegisterFailed -f $p.ExitCode) }
Get-ChildItem $tsfDir -Filter 'kanade_tsf-*.dll' | Where-Object { $_.FullName -ne $dll } | ForEach-Object { Remove-Item $_.FullName -ErrorAction SilentlyContinue }
# 32bit のアプリ用（32bit の regsvr32 で登録する）
$x86Src = Join-Path $src 'tsf\x86\kanade_tsf.dll'
if (Test-Path $x86Src) {
    $x86Dir = Join-Path $tsfDir 'x86'
    New-Item -ItemType Directory -Force $x86Dir | Out-Null
    $x86 = Join-Path $x86Dir ('kanade_tsf-' + (Get-Date -Format 'yyyyMMddHHmmss') + '.dll')
    Copy-Item $x86Src $x86
    $p = Start-Process (Join-Path $env:windir 'SysWOW64\regsvr32.exe') -ArgumentList '/s', "`"$x86`"" -Wait -PassThru
    if ($p.ExitCode -ne 0) { Write-Warning ($S.Register32Failed -f $p.ExitCode) }
    Get-ChildItem $x86Dir -Filter 'kanade_tsf-*.dll' | Where-Object { $_.FullName -ne $x86 } | ForEach-Object { Remove-Item $_.FullName -ErrorAction SilentlyContinue }
}

# 辞書・zenz（ユーザーごと）。音声のモデルは配布物にあれば写す（なければ後から置く）
$data = Join-Path $env:LOCALAPPDATA 'Kanade\data'
New-Item -ItemType Directory -Force $data | Out-Null
Copy-Item -Recurse -Force (Join-Path $src 'data\*') $data

# エンジンの起動の命令（DLL がつながらないときに使う）と、ログオン時の起動
if ($rust) {
    # 設定の画面・ネイティブの場所は、エンジンが自分の場所から決める
    $command = "`"$(Join-Path $dest 'bin\kanade-engine.exe')`" serve"
} else {
    $java = Join-Path $dest 'runtime\bin\javaw.exe'
    $command = "`"$java`" -Xmx512m -Dfile.encoding=UTF-8 -Dstderr.encoding=UTF-8 -Dkanade.native=`"$dest\native`" -Dkanade.settings=`"$dest\settings\Kanade.Settings.exe`" -cp `"$dest\lib\*`" dev.mooma.kanade.desktop.MainKt serve"
}
New-Item -Force 'HKCU:\Software\Kanade' | Out-Null
Set-ItemProperty 'HKCU:\Software\Kanade' EngineCommand $command
Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' Kanade $command

# スタートメニューの「Kanade の設定」
$programs = [Environment]::GetFolderPath('CommonPrograms')
Remove-Item (Join-Path $programs 'Kanade の設定.lnk'), (Join-Path $programs 'Kanade Settings.lnk') -ErrorAction SilentlyContinue
$shortcut = Join-Path $programs $S.SettingsShortcut
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut($shortcut)
$link.TargetPath = Join-Path $dest 'settings\Kanade.Settings.exe'
$link.WorkingDirectory = Join-Path $dest 'settings'
$link.Save()

# 日本語のキーボードの一覧に足す（MS-IME は残す。外すのは設定アプリから）
$list = Get-WinUserLanguageList
$ja = $list | Where-Object LanguageTag -eq 'ja'
if (-not $ja) {
    $list.Add('ja')
    $ja = $list | Where-Object LanguageTag -eq 'ja'
}
if ($ja.InputMethodTips -notcontains $tip) {
    $ja.InputMethodTips.Add($tip)
    Set-WinUserLanguageList $list -Force
}

Write-Host $S.Installed
