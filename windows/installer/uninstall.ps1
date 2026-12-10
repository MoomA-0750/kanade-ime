# Kanade（Windows 版）を外す。管理者の PowerShell で実行する
#   powershell -ExecutionPolicy Bypass -File "C:\Program Files\Kanade\uninstall.ps1" [-Purge]
# -Purge を付けると、設定・ユーザー辞書・学習（%APPDATA%\Kanade）と辞書・モデル（%LOCALAPPDATA%\Kanade）も消す
#requires -RunAsAdministrator
param([switch]$Purge)
$ErrorActionPreference = 'Continue'
$dest = Join-Path $env:ProgramFiles 'Kanade'
$tip = '0411:{92CD23E6-D514-4099-84D0-81969040EE41}{92A70E2C-B06A-4AD4-B6CB-7B6DF9CED95E}'
# 出す文字は Windows の表示言語に合わせる（<言語>\Installer.psd1。日本語でなければ英語）
$S = $null
Import-LocalizedData -BindingVariable S -FileName Installer.psd1 -ErrorAction SilentlyContinue
if (-not $S) { Import-LocalizedData -BindingVariable S -FileName Installer.psd1 -UICulture en-US }

$list = Get-WinUserLanguageList
$ja = $list | Where-Object LanguageTag -eq 'ja'
if ($ja -and $ja.InputMethodTips -contains $tip) {
    [void]$ja.InputMethodTips.Remove($tip)
    Set-WinUserLanguageList $list -Force
}
Get-ChildItem (Join-Path $dest 'tsf\x86') -Filter 'kanade_tsf-*.dll' -ErrorAction SilentlyContinue | ForEach-Object {
    Start-Process (Join-Path $env:windir 'SysWOW64\regsvr32.exe') -ArgumentList '/s', '/u', "`"$($_.FullName)`"" -Wait
}
Get-ChildItem (Join-Path $dest 'tsf') -Filter 'kanade_tsf-*.dll' -ErrorAction SilentlyContinue | ForEach-Object {
    Start-Process regsvr32 -ArgumentList '/s', '/u', "`"$($_.FullName)`"" -Wait
}
# Windows PowerShell 5 の Get-Process は CommandLine を持たないので、CIM でコマンドラインを見る
Get-CimInstance Win32_Process -Filter "name='java.exe' or name='javaw.exe'" | Where-Object { $_.CommandLine -like '*dev.mooma.kanade.desktop.MainKt*' } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Get-CimInstance Win32_Process -Filter "name='kanade-engine.exe'" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' Kanade -ErrorAction SilentlyContinue
Get-Process Kanade.Settings -ErrorAction SilentlyContinue | Stop-Process -Force
$programs = [Environment]::GetFolderPath('CommonPrograms')
Remove-Item (Join-Path $programs 'Kanade の設定.lnk'), (Join-Path $programs 'Kanade Settings.lnk') -ErrorAction SilentlyContinue
Remove-Item -Recurse 'HKCU:\Software\Kanade' -ErrorAction SilentlyContinue

# 使っているアプリが DLL を読み込んだままだと消せない。消せなかったものは再起動のあとに消す
Remove-Item -Recurse -Force $dest -ErrorAction SilentlyContinue
if (Test-Path $dest) {
    Write-Host ($S.FilesInUse -f $dest)
}
if ($Purge) {
    Remove-Item -Recurse -Force (Join-Path $env:APPDATA 'Kanade') -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force (Join-Path $env:LOCALAPPDATA 'Kanade') -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force (Join-Path $env:USERPROFILE '.kanade') -ErrorAction SilentlyContinue
}
Write-Host $S.Uninstalled
