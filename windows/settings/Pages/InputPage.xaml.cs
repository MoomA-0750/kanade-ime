using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Kanade.Settings.Pages;

public sealed partial class InputPage : Page
{
    private readonly Store store = Store.Load();
    private bool loading = true;

    public InputPage()
    {
        InitializeComponent();
        Live.IsOn = store.LiveConversion;
        ZenzMode.SelectedItem = ZenzMode.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == store.ZenzMode) ?? ZenzMode.Items[0];
        StartMode.SelectedItem = StartMode.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == store.StartMode) ?? StartMode.Items[0];
        FullWidth.IsOn = store.FullWidthSymbols;
        Punctuation.SelectedItem = Punctuation.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == store.Punctuation) ?? Punctuation.Items[0];
        Brackets.IsOn = store.PairBrackets;
        EmojiNames.IsOn = store.EmojiShortcodes;
        EmojiPrefix.SelectedItem = EmojiPrefix.Items.Contains(store.EmojiPrefix) ? store.EmojiPrefix : ":";
        EmojiTwice.IsOn = store.EmojiPrefixTwice;
        KeyStyle.SelectedItem = KeyStyle.Items.OfType<ComboBoxItem>().FirstOrDefault(i => (string)i.Tag == store.KeyStyle) ?? KeyStyle.Items[0];
        RightAlt.IsOn = store.Toggles.Contains("RIGHT_ALT_TAP");
        CtrlSpace.IsOn = store.Toggles.Contains("CTRL_SPACE");
        F13.IsOn = store.Toggles.Contains("F13");
        Learning.IsOn = store.Learning;
        InputLogSwitch.IsOn = store.InputLog;
        ShowAppRules();
        loading = false;
    }

    /// <summary>アプリごとの打ち始めの一覧（1件が1行。行の中でモードの変更と削除）</summary>
    private void ShowAppRules()
    {
        var rules = AppRule.Parse(store.AppRules);
        AppRulesExpander.Items.Clear();
        foreach (var rule in rules)
        {
            var start = StartBox(rule.Start);
            start.SelectionChanged += (_, _) => SaveAppRules(AppRule.Parse(store.AppRules)
                .Select(r => r.App == rule.App && r.Title == rule.Title ? r with { Start = (string)((ComboBoxItem)start.SelectedItem).Tag } : r), false);
            var delete = new Button { Content = new FontIcon { Glyph = "\uE74D", FontSize = 16 } };
            ToolTipService.SetToolTip(delete, Res.Get("DialogDelete"));
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(delete, Res.Get("DialogDelete"));
            delete.Click += (_, _) => SaveAppRules(AppRule.Parse(store.AppRules).Where(r => !(r.App == rule.App && r.Title == rule.Title)), true);
            var controls = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
            controls.Children.Add(start);
            controls.Children.Add(delete);
            AppRulesExpander.Items.Add(new CommunityToolkit.WinUI.Controls.SettingsCard
            {
                Header = rule.App.Length > 0 ? rule.App : Res.Get("AppRuleAnyApp"),
                Description = rule.Title.Length == 0 ? ""
                    : rule.Title == AppRule.ClaudeCode ? Res.Get("AppRuleTitleClaude")
                    : string.Format(Res.Get("AppRuleTitleContainsValue"), rule.Title),
                Content = controls,
            });
        }
    }

    private static ComboBox StartBox(string start)
    {
        var box = new ComboBox { MinWidth = 140 };
        foreach (var (tag, key) in new[] { ("ENGLISH", "AppRuleEnglish"), ("JAPANESE", "AppRuleJapanese"), ("NONE", "AppRuleUnspecified") })
            box.Items.Add(new ComboBoxItem { Tag = tag, Content = Res.Get(key) });
        box.SelectedItem = box.Items.OfType<ComboBoxItem>().First(i => (string)i.Tag == start);
        return box;
    }

    private void SaveAppRules(IEnumerable<AppRule> rules, bool redraw)
    {
        store.AppRules = AppRule.Format(rules.ToList());
        store.Save();
        if (redraw) ShowAppRules();
    }

    private async void OnAddAppRule(object sender, RoutedEventArgs e)
    {
        var app = new ComboBox
        {
            Header = Res.Get("AppRuleApp"), IsEditable = true, PlaceholderText = Res.Get("AppRuleAnyApp"),
            HorizontalAlignment = HorizontalAlignment.Stretch,
        };
        foreach (var name in AppRule.KnownApps()) app.Items.Add(name);
        var kind = new ComboBox { Header = Res.Get("AppRuleWindowTitle"), HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (var (tag, key) in new[] { ("", "AppRuleUnspecified"), (AppRule.ClaudeCode, "AppRuleTitleClaude"), ("contains", "AppRuleTitleContains") })
            kind.Items.Add(new ComboBoxItem { Tag = tag, Content = Res.Get(key) });
        kind.SelectedIndex = 0;
        var text = new TextBox { Header = Res.Get("AppRuleText"), Visibility = Visibility.Collapsed };
        var start = StartBox("ENGLISH");
        start.Header = Res.Get("AppRuleStart");
        start.HorizontalAlignment = HorizontalAlignment.Stretch;

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Res.Get("AppRuleDialogTitle"),
            Content = new StackPanel { Spacing = 12, MinWidth = 360, Children = { app, kind, text, start } },
            PrimaryButtonText = Res.Get("AppRuleDialogAdd"),
            CloseButtonText = Res.Get("DialogCancel"),
            DefaultButton = ContentDialogButton.Primary,
        };
        string App() => (app.Text ?? "").Trim();
        string Title() => (string)((ComboBoxItem)kind.SelectedItem).Tag is var tag && tag == "contains" ? text.Text.Trim() : tag;
        void Validate()
        {
            var contains = (string)((ComboBoxItem)kind.SelectedItem).Tag == "contains";
            text.Visibility = contains ? Visibility.Visible : Visibility.Collapsed;
            dialog.IsPrimaryButtonEnabled = (App().Length > 0 || Title().Length > 0) && (!contains || Title().Length > 0);
        }
        app.SelectionChanged += (_, _) =>
        {
            if (app.SelectedItem is string name) app.Text = name;
            Validate();
        };
        app.TextSubmitted += (_, args) =>
        {
            app.Text = args.Text;
            args.Handled = true;
            Validate();
        };
        // 打っている途中の文字でも「追加」を押せるようにする（IsEditable の ComboBox は確定するまで Text が変わらない）
        app.Loaded += (_, _) =>
        {
            if (FindTextBox(app) is { } box) box.TextChanged += (_, _) => { app.Text = box.Text; Validate(); };
        };
        kind.SelectionChanged += (_, _) => Validate();
        text.TextChanged += (_, _) => Validate();
        Validate();
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
        var added = new AppRule(App(), Title(), (string)((ComboBoxItem)start.SelectedItem).Tag);
        // 同じアプリと条件の規則は置き換える
        SaveAppRules(AppRule.Parse(store.AppRules).Where(r => !(r.App == added.App && r.Title == added.Title)).Append(added), true);
    }

    private static TextBox? FindTextBox(DependencyObject root)
    {
        for (var i = 0; i < Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChildrenCount(root); i++)
        {
            var child = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetChild(root, i);
            if (child is TextBox box) return box;
            if (FindTextBox(child) is { } found) return found;
        }
        return null;
    }

    /// <summary>変えたらすぐ保存する（エンジンが2秒以内に読み直す）</summary>
    private void OnChanged(object sender, RoutedEventArgs e)
    {
        if (loading) return;
        store.LiveConversion = Live.IsOn;
        store.ZenzMode = (ZenzMode.SelectedItem as ComboBoxItem)?.Tag as string ?? "CORRECT";
        store.StartMode = (StartMode.SelectedItem as ComboBoxItem)?.Tag as string ?? "LAST";
        store.FullWidthSymbols = FullWidth.IsOn;
        store.Punctuation = (Punctuation.SelectedItem as ComboBoxItem)?.Tag as string ?? "、。";
        store.PairBrackets = Brackets.IsOn;
        store.EmojiShortcodes = EmojiNames.IsOn;
        store.EmojiPrefix = EmojiPrefix.SelectedItem as string ?? ":";
        store.EmojiPrefixTwice = EmojiTwice.IsOn;
        store.KeyStyle = (KeyStyle.SelectedItem as ComboBoxItem)?.Tag as string ?? "PC";
        store.Toggles = new HashSet<string>();
        if (RightAlt.IsOn) store.Toggles.Add("RIGHT_ALT_TAP");
        if (CtrlSpace.IsOn) store.Toggles.Add("CTRL_SPACE");
        if (F13.IsOn) store.Toggles.Add("F13");
        store.Learning = Learning.IsOn;
        store.InputLog = InputLogSwitch.IsOn;
        store.Save();
    }

    private async void OnClearLearning(object sender, RoutedEventArgs e)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Res.Get("ClearLearningDialogTitle"),
            Content = Res.Get("ClearLearningDialogContent"),
            PrimaryButtonText = Res.Get("ClearLearningDialogConfirm"),
            CloseButtonText = Res.Get("DialogCancel"),
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
        var (ok, message) = await Engine.RequestAsync("clear-learning");
        Message.Severity = ok ? InfoBarSeverity.Success : InfoBarSeverity.Error;
        Message.Message = message;
        Message.IsOpen = true;
    }

    private static string InputLogDir => Path.Combine(Store.Dir, "input-log");

    private void OnOpenInputLog(object sender, RoutedEventArgs e)
    {
        Directory.CreateDirectory(InputLogDir);
        System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("explorer.exe", $"\"{InputLogDir}\"") { UseShellExecute = true });
    }

    private async void OnClearInputLog(object sender, RoutedEventArgs e)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Res.Get("DeleteInputLogDialogTitle"),
            Content = Res.Get("DeleteInputLogDialogContent"),
            PrimaryButtonText = Res.Get("DialogDelete"),
            CloseButtonText = Res.Get("DialogCancel"),
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
        var (ok, message) = await Engine.RequestAsync("clear-input-log");
        // エンジンが動いていなければ、ファイルを直接消す
        if (!ok && Directory.Exists(InputLogDir))
        {
            foreach (var f in Directory.GetFiles(InputLogDir, "*.jsonl")) File.Delete(f);
            (ok, message) = (true, Res.Get("InputLogDeleted"));
        }
        Message.Severity = ok ? InfoBarSeverity.Success : InfoBarSeverity.Error;
        Message.Message = message;
        Message.IsOpen = true;
    }
}
