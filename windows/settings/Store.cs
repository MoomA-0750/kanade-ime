using System.Text;

namespace Kanade.Settings;

/// <summary>
/// 設定・ユーザー辞書・スニペット（%APPDATA%\Kanade）。書式はエンジン（desktop/…/DesktopStore.kt）と同じで、
/// 書き換えるとエンジンが2秒以内に読み直す。項目を足すときは DesktopStore.kt と両方を直す
/// </summary>
public sealed class Store
{
    public static readonly string Dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Kanade");
    public static string SettingsFile => Path.Combine(Dir, "settings.properties");
    public static string UserDictionaryFile => Path.Combine(Dir, "user_dictionary.txt");
    public static string SnippetsFile => Path.Combine(Dir, "snippets.txt");

    public static readonly string DataDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Kanade", "data");

    public bool FullWidthSymbols { get; set; } = true;
    public bool LiveConversion { get; set; } = true;
    /// <summary>zenz の使い方（CORRECT は1位を確かめて直す・軽い、RERANK は候補を全部並べ替える・打つたびに重い）</summary>
    public string ZenzMode { get; set; } = "CORRECT";
    /// <summary>入力欄に入ったときのモード（LAST は前のまま、JAPANESE は日本語、ENGLISH は英字）</summary>
    public string StartMode { get; set; } = "LAST";
    /// <summary>アプリごとの打ち始め（AppRule の形）</summary>
    public string AppRules { get; set; } = "";
    public string Punctuation { get; set; } = "、。";
    public bool PairBrackets { get; set; } = true;
    /// <summary>: に続けて絵文字の名前を打つと絵文字を候補に出す（:rocket → 🚀）</summary>
    public bool EmojiShortcodes { get; set; } = true;
    /// <summary>絵文字の名前の入り口の文字（記号1文字）</summary>
    public string EmojiPrefix { get; set; } = ":";
    /// <summary>入り口の文字を2回続けたときだけ始める（::rocket）</summary>
    public bool EmojiPrefixTwice { get; set; }
    public HashSet<string> Toggles { get; set; } = new() { "RIGHT_ALT_TAP", "CTRL_SPACE", "F13" };
    /// <summary>入力中の Ctrl のキー（PC は Ctrl+U/I/O/P/T、MAC は macOS と同じ Ctrl+J/K/L/;）</summary>
    public string KeyStyle { get; set; } = "PC";
    public bool SpokenPunctuation { get; set; } = true;
    /// <summary>録音を始めた・終えたときに効果音を鳴らす</summary>
    public bool VoiceSounds { get; set; } = true;
    /// <summary>声のコマンド（送って・次へ・全部消して・止めて・取り消して）を受け取る</summary>
    public bool VoiceCommands { get; set; } = true;
    /// <summary>聞き続けるモードで、これだけ話さなければ終える（秒。0 なら終えない）</summary>
    public int ContinuousIdleSeconds { get; set; } = 60;
    public bool Learning { get; set; } = true;
    /// <summary>入力の記録（既定オフ）。残す日数・大きさ・制限するアプリは設定の画面では変えないので、読んだ値をそのまま書き戻す</summary>
    public bool InputLog { get; set; }
    public Dictionary<string, string> InputLogExtra { get; } = new();
    public bool LastJapanese { get; set; }
    public string VoiceFinal { get; set; } = VoiceModel.DefaultId;
    /// <summary>画面の文字の言語（auto・ja・en）</summary>
    public string UiLanguage { get; set; } = "auto";

    public static Store Load()
    {
        var s = new Store();
        if (!File.Exists(SettingsFile)) return s;
        foreach (var raw in File.ReadAllLines(SettingsFile, Encoding.UTF8))
        {
            var line = raw.Trim();
            if (line.Length == 0 || line.StartsWith('#')) continue;
            var eq = line.IndexOf('=');
            if (eq < 0) continue;
            var key = line[..eq].Trim();
            var value = line[(eq + 1)..].Trim();
            bool Bool(bool fallback) => bool.TryParse(value, out var b) ? b : fallback;
            switch (key)
            {
                case "full_width_symbols": s.FullWidthSymbols = Bool(s.FullWidthSymbols); break;
                case "live_conversion": s.LiveConversion = Bool(s.LiveConversion); break;
                case "zenz_mode": if (value.ToUpperInvariant() is "CORRECT" or "RERANK") s.ZenzMode = value.ToUpperInvariant(); break;
                case "punctuation": if (value.Length == 2) s.Punctuation = value; break;
                case "pair_brackets": s.PairBrackets = Bool(s.PairBrackets); break;
                case "emoji_shortcodes": s.EmojiShortcodes = Bool(s.EmojiShortcodes); break;
                case "emoji_prefix": if (value.Length == 1) s.EmojiPrefix = value; break;
                case "emoji_prefix_twice": s.EmojiPrefixTwice = Bool(s.EmojiPrefixTwice); break;
                case "start_mode": if (value.ToUpperInvariant() is "LAST" or "JAPANESE" or "ENGLISH") s.StartMode = value.ToUpperInvariant(); break;
                case "app_rules": s.AppRules = value; break;
                case "key_style": if (value.ToUpperInvariant() is "PC" or "MAC") s.KeyStyle = value.ToUpperInvariant(); break;
                case "toggle_triggers": s.Toggles = value.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries).ToHashSet(); break;
                case "spoken_punctuation": s.SpokenPunctuation = Bool(s.SpokenPunctuation); break;
                case "voice_sounds": s.VoiceSounds = Bool(s.VoiceSounds); break;
                case "voice_commands": s.VoiceCommands = Bool(s.VoiceCommands); break;
                case "continuous_idle_seconds": if (int.TryParse(value, out var idle) && idle is 0 or 30 or 60 or 120) s.ContinuousIdleSeconds = idle; break;
                case "learning": s.Learning = Bool(s.Learning); break;
                case "input_log": s.InputLog = Bool(s.InputLog); break;
                case "input_log_days" or "input_log_max_mb" or "input_log_limited_apps": s.InputLogExtra[key] = value; break;
                case "last_japanese": s.LastJapanese = Bool(s.LastJapanese); break;
                case "ui_language": if (value is "auto" or "ja" or "en") s.UiLanguage = value; break;
                case "voice_final": if (VoiceModel.All.Any(m => m.Id == value)) s.VoiceFinal = value; break;
            }
        }
        return s;
    }

    /// <summary>エンジンと同じ書き方で書く（前回の日本語のオン/オフはエンジンが書いたものを読み直して残す）</summary>
    public void Save()
    {
        LastJapanese = Load().LastJapanese;
        string B(bool b) => b ? "true" : "false";
        var order = new[] { "RIGHT_ALT_TAP", "CTRL_SPACE", "F13" };
        var text = new StringBuilder()
            .AppendLine("# Kanade（Windows 版）の設定。保存するとすぐ反映されます")
            .AppendLine("# 日本語入力中の数字・記号・大文字を全角にする")
            .AppendLine($"full_width_symbols={B(FullWidthSymbols)}")
            .AppendLine("# 打鍵ごとに変換結果を出す（ライブ変換）")
            .AppendLine($"live_conversion={B(LiveConversion)}")
            .AppendLine("# zenz の使い方（CORRECT は1位を確かめて直す・軽い、RERANK は候補を全部並べ替える・打つたびに重い）")
            .AppendLine($"zenz_mode={ZenzMode}")
            .AppendLine("# 入力欄に入ったときのモード（LAST は前のまま、JAPANESE は日本語、ENGLISH は英字から始める）")
            .AppendLine($"start_mode={StartMode}")
            .AppendLine("# アプリごとの打ち始め（設定の画面で変える）")
            .AppendLine($"app_rules={AppRules}")
            .AppendLine("# 句読点（、。 ，． 、． ，。 のどれか）")
            .AppendLine($"punctuation={Punctuation}")
            .AppendLine("# 開き括弧を打ったら閉じ括弧も入れ、カーソルを中に置く")
            .AppendLine($"pair_brackets={B(PairBrackets)}")
            .AppendLine("# : に続けて絵文字の名前を打つと絵文字を候補に出す（:rocket → 🚀）")
            .AppendLine($"emoji_shortcodes={B(EmojiShortcodes)}")
            .AppendLine("# 絵文字の名前の入り口の文字（: ; / @ ! など、記号1文字）")
            .AppendLine($"emoji_prefix={EmojiPrefix}")
            .AppendLine("# 入り口の文字を2回続けて打ったときだけ絵文字の名前にする（::rocket）")
            .AppendLine($"emoji_prefix_twice={B(EmojiPrefixTwice)}")
            .AppendLine("# 日本語のオン/オフに使うキー（RIGHT_ALT_TAP・CTRL_SPACE・F13 をカンマ区切りで。変換/無変換・半角/全角はいつでも使える）")
            .AppendLine($"toggle_triggers={string.Join(",", order.Where(Toggles.Contains))}")
            .AppendLine("# 入力中の Ctrl のキー（PC は Ctrl+U/I/O/P/T でひらがな・カタカナ・半角カナ・全角英数・半角英数、MAC は macOS と同じ Ctrl+J/K/L/; でひらがな・カタカナ・全角英字・半角英字。F6〜F10 はどちらでも使える）")
            .AppendLine($"key_style={KeyStyle}")
            .AppendLine("# 音声入力で「まる」「てん」などを句読点にする")
            .AppendLine($"spoken_punctuation={B(SpokenPunctuation)}")
            .AppendLine("# 録音を始めた・終えたときに効果音を鳴らす")
            .AppendLine($"voice_sounds={B(VoiceSounds)}")
            .AppendLine("# 声のコマンド（送って・次へ・全部消して・止めて・取り消して）を受け取る")
            .AppendLine($"voice_commands={B(VoiceCommands)}")
            .AppendLine("# 聞き続けるモード（録音キーを短く押す）で、これだけ話さなければ終える秒数（30・60・120。0 なら終えない）")
            .AppendLine($"continuous_idle_seconds={ContinuousIdleSeconds}")
            .AppendLine("# 音声入力の確定の文を作るモデル（parakeet・reazon・sensevoice・whisper-small・whisper-kotoba・whisper-turbo）")
            .AppendLine($"voice_final={VoiceFinal}")
            .AppendLine("# 選んだ変換を覚えて次から先に出す")
            .AppendLine($"learning={B(Learning)}")
            .AppendLine("# 入力の記録（本人用。入力した文を、この PC の中の input-log に日ごとに残す）")
            .AppendLine($"input_log={B(InputLog)}")
            .Append(string.Concat(InputLogExtra.Select(kv => $"{kv.Key}={kv.Value}\n")))
            .AppendLine("# 以前の表示の言語の設定（今は使わない。画面の言語は Windows の表示言語に従う。ほかの版との読み書きのために残す）")
            .AppendLine($"ui_language={UiLanguage}")
            .AppendLine("# 前回の日本語のオン/オフ（エンジンが書く）")
            .AppendLine($"last_japanese={B(LastJapanese)}")
            .ToString();
        WriteText(SettingsFile, text);
    }

    /// <summary>消えないように、一時ファイルに書いてから置き換える</summary>
    public static void WriteText(string path, string text)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        var tmp = path + ".tmp";
        File.WriteAllText(tmp, text, new UTF8Encoding(false));
        File.Move(tmp, path, overwrite: true);
    }

    public static string ReadText(string path) => File.Exists(path) ? File.ReadAllText(path, Encoding.UTF8) : "";
}

/// <summary>ユーザー辞書・スニペットの1件（ファイルの [Line] 行目）。書式は1行に「キー 値」（Android 版と同じ）</summary>
public sealed record PairEntry(int Line, string Key, string Value)
{
    public string ValueForList => Value.Replace("\\n", " ⏎ ");

    public static List<PairEntry> Parse(string text)
    {
        var list = new List<PairEntry>();
        var lines = text.Split('\n');
        for (var i = 0; i < lines.Length; i++)
        {
            var line = lines[i].TrimEnd('\r');
            if (line.Length == 0 || line.StartsWith('#')) continue;
            var sep = line.IndexOfAny(new[] { ' ', '\t' });
            if (sep <= 0) continue;
            var value = line[(sep + 1)..].Trim();
            if (value.Length == 0) continue;
            list.Add(new PairEntry(i, line[..sep], value));
        }
        return list;
    }

    /// <summary>[entry] の行を [line] に置き換える（entry が null なら末尾に足す、line が null なら消す）。ほかの行（コメントなど）は残す</summary>
    public static void Write(string path, PairEntry? entry, string? line)
    {
        var lines = Store.ReadText(path).Replace("\r\n", "\n").Split('\n').ToList();
        if (lines.Count > 0 && lines[^1] == "") lines.RemoveAt(lines.Count - 1);
        if (entry == null) { if (line != null) lines.Add(line); }
        else if (line == null) lines.RemoveAt(entry.Line);
        else lines[entry.Line] = line;
        Store.WriteText(path, string.Join("\n", lines) + "\n");
    }
}
