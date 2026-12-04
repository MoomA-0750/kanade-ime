# Kanade（Windows 版）を外す。管理者の PowerShell で実行する
#   powershell -ExecutionPolicy Bypass -File "C:\Program Files\Kanade\uninstall.ps1" [-Purge]
# -Purge を付けると、設定・ユーザー辞書・学習（%APPDATA%\Kanade）と辞書・モデル（%LOCALAPPDATA%\Kanade）も消す
#requires -RunAsAdministrator
param([switch]$Purge)
$ErrorActionPreference = 'Continue'
$dest = Join-Path $env:ProgramFiles 'Kanade'
$tip = '0411:{92CD23E6-D514-4099-84D0-81969040EE41}{92A70E2C-B06A-4AD4-B6CB-7B6DF9CED95E}'
$en = (Get-UICulture).TwoLetterISOLanguageName -ne 'ja'
function T($ja, $english) { if ($en) { $english } else { $ja } }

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
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' Kanade -ErrorAction SilentlyContinue
Get-Process Kanade.Settings -ErrorAction SilentlyContinue | Stop-Process -Force
$programs = [Environment]::GetFolderPath('CommonPrograms')
Remove-Item (Join-Path $programs 'Kanade の設定.lnk'), (Join-Path $programs 'Kanade Settings.lnk') -ErrorAction SilentlyContinue
Remove-Item -Recurse 'HKCU:\Software\Kanade' -ErrorAction SilentlyContinue

# 使っているアプリが DLL を読み込んだままだと消せない。消せなかったものは再起動のあとに消す
Remove-Item -Recurse -Force $dest -ErrorAction SilentlyContinue
if (Test-Path $dest) {
    Write-Host (T "一部のファイルは使用中のため削除できませんでした。サインインし直したあとに $dest を削除してください" "Some files are in use. Sign out and back in, then delete $dest")
}
if ($Purge) {
    Remove-Item -Recurse -Force (Join-Path $env:APPDATA 'Kanade') -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force (Join-Path $env:LOCALAPPDATA 'Kanade') -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force (Join-Path $env:USERPROFILE '.kanade') -ErrorAction SilentlyContinue
}
Write-Host (T 'アンインストールしました' 'Uninstalled')
