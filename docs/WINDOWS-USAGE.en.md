# Using Kanade on Windows

Kanade brings the input of the Android app (live conversion, zenz reranking and voice input) to Windows. The keys work the same as in the Android app.

## Install and uninstall

- Extract `Kanade-windows-x64.zip` and run `powershell -ExecutionPolicy Bypass -File install.ps1` in PowerShell as administrator
  - The program goes to `C:\Program Files\Kanade`, dictionaries and models to `%LOCALAPPDATA%\Kanade\data`, and settings, the user dictionary and learning to `%APPDATA%\Kanade`
  - Kanade is added to the Japanese keyboards (Microsoft IME stays. To remove it, open Settings → Time & language → Language & region → Japanese → Keyboards)
  - The engine starts when you sign in. If it is not running, the first key starts it (letters stay unconverted for a second or two)
- After installing a new version, apps that are already open keep the old one; apps you open afterwards use the new one. The right-click menu of あ/A on the taskbar runs inside the taskbar (Explorer), so it stays old until you sign in again
- Uninstall: `powershell -ExecutionPolicy Bypass -File "C:\Program Files\Kanade\uninstall.ps1"` (add `-Purge` to delete settings and dictionaries too)

## Typing

- Choose Kanade with Win+Space
- Japanese on/off: tap Right Alt, Ctrl+Space, Henkan (on) / Muhenkan (off), or Hankaku/Zenkaku. "あ" or "A" appears near the cursor when you switch
- The input indicator on the taskbar (where Microsoft IME shows it) shows "あ" or "A". Left-click to switch, right-click for a menu with settings and more
- Type in romaji and the converted text appears as you type (live conversion). Press Enter to commit
- Press Space to convert, then pick from the candidate window with Space, ↑↓, number keys or a click. ←→ moves between segments and Shift+←→ changes where they split
- Reconversion: select text in an app and press Ctrl+Shift+R, Henkan, or Space (Space only when Japanese is on). Ctrl+Shift+R and Space work when the selection contains kana or kanji, and only while Kanade is the active keyboard. Esc restores the original. Up to 40 characters. Nothing happens in password fields or apps that don't expose the selection
- F6–F10 (or Ctrl+U/I/O/P/T) convert to hiragana, katakana, half-width katakana, full-width letters and half-width letters. Set "Ctrl keys while typing" to "Same as macOS" to use Ctrl+J, K, L and ; instead (hiragana, katakana, full-width and half-width letters)
- Type `:` and an emoji's English name to pick a matching emoji (`:rocket` → 🚀). Enter, a number or the closing `:` inserts it; Esc turns it back into ordinary typing (see "Emoji by name" in `docs/USAGE.en.md`)
- Hold F12 to record and release it to type the sentence with punctuation (choose the model in settings; the default is whisper small). Text appears near the cursor while you speak

## Settings

Open them from the right-click menu of the taskbar input indicator or from "Kanade Settings" in the Start menu:

- Input: live conversion, zenz mode, full width, punctuation, bracket pairs, emoji by name, keys to switch, learning (and clearing it)
- Voice input: spoken punctuation, the model for the final text (parakeet, ReazonSpeech, SenseVoice, whisper small/kotoba/turbo: download, delete, use), microphone settings
- User dictionary and snippets: add, edit and delete in a list, or edit everything as text
- Backup and restore: import a file exported from another Kanade (Android, Windows, Linux or Mac), export a file any Kanade can import, open the settings folder and the log
- Kanade follows the Windows display language: Japanese when Windows is in Japanese, English otherwise. This applies to this window, the taskbar menu and the installer
- Changes take effect right away

## Starting mode by app

In Settings → Input → Starting mode by app, choose English or Japanese for each app. The mode is set only when you switch to the app; modes you change afterwards are kept.
Rules can also require a window title. For example, "windowsterminal.exe → English" plus "Any app, Claude Code → Japanese" starts a terminal in English and switches to Japanese when Claude Code is running in it.
With herdr, add `{terminal_title}` to herdr's `window_title` (the default doesn't pass the inner title through).

## Not yet supported

- Continuous listening mode
- In apps using the older input framework (IMM), clicking a candidate commits the candidate that was selected instead
- In apps using the older input framework (IMM), snippets do not work while Japanese is off
