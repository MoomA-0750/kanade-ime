using System.Diagnostics;

namespace Kanade.Settings;

/// <summary>
/// アプリごとの打ち始め（SPEC 2-6）の規則。保存の形は core の AppRules.kt と同じ:
/// 規則を ; で区切り、中は app=…&amp;title=…&amp;start=…（値は %XX）
/// </summary>
public sealed record AppRule(string App, string Title, string Start)
{
    public const string ClaudeCode = "@claude-code";

    public static List<AppRule> Parse(string text)
    {
        var rules = new List<AppRule>();
        foreach (var item in text.Split(';', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
        {
            var f = new Dictionary<string, string>();
            foreach (var pair in item.Split('&'))
            {
                var eq = pair.IndexOf('=');
                if (eq >= 0) f[pair[..eq]] = Uri.UnescapeDataString(pair[(eq + 1)..]);
            }
            var app = f.GetValueOrDefault("app", "");
            var title = f.GetValueOrDefault("title", "");
            var start = f.GetValueOrDefault("start", "");
            if (start is "ENGLISH" or "JAPANESE" or "NONE" && (app.Length > 0 || title.Length > 0))
                rules.Add(new AppRule(app, title, start));
        }
        return rules;
    }

    public static string Format(IEnumerable<AppRule> rules) =>
        string.Join(";", rules.Select(r => $"app={Uri.EscapeDataString(r.App)}&title={Uri.EscapeDataString(r.Title)}&start={r.Start}"));

    /// <summary>追加の画面で選べるアプリ: 窓のあるプロセスと、Kanade で最近打ったアプリ（exe 名、小文字）</summary>
    public static List<string> KnownApps()
    {
        var apps = new SortedSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var p in Process.GetProcesses())
        {
            using (p)
            {
                if (p.MainWindowHandle != IntPtr.Zero && p.MainWindowTitle.Length > 0) apps.Add(p.ProcessName.ToLowerInvariant() + ".exe");
            }
        }
        var recent = Path.Combine(Store.Dir, "recent-apps.txt");
        if (File.Exists(recent))
            foreach (var line in File.ReadAllLines(recent))
                if (line.Trim().Length > 0) apps.Add(line.Trim());
        apps.Remove("kanade.settings.exe");
        return apps.ToList();
    }
}
