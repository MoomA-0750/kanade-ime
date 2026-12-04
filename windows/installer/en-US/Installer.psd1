# インストーラー（install.ps1・uninstall.ps1）の文字（基準の英語）。鍵は ja-JP と同じにする（tools/check-strings.py が確かめる）
# {0} などは -f で入れる値
@{
    Installing = 'Installing Kanade to {0}'
    RegisterFailed = 'Could not register the DLL (regsvr32 {0})'
    Register32Failed = 'Could not register the 32-bit DLL (regsvr32 {0}). Kanade still works in 64-bit apps'
    SettingsShortcut = 'Kanade Settings.lnk'
    Installed = 'Installed. Choose Kanade with Win+Space (the engine starts with the first key)'
    FilesInUse = 'Some files are in use. Sign out and back in, then delete {0}'
    Uninstalled = 'Uninstalled'
}
