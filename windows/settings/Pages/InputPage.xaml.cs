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
        DisplayLanguage.SelectedItem = DisplayLanguage.Items.OfType<ComboBoxItem>().First(i => (string)i.Tag == store.UiLanguage);
        loading = false;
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

    private void OnLanguageChanged(object sender, SelectionChangedEventArgs e)
    {
        if (loading || DisplayLanguage.SelectedItem is not ComboBoxItem item) return;
        store.UiLanguage = (string)item.Tag;
        store.Save();
        App.Reopen("input");
    }

    private async void OnClearLearning(object sender, RoutedEventArgs e)
    {
        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = Lang.T("学習をリセットしますか？", "Clear what Kanade has learned?"),
            Content = Lang.T("学習した変換をすべて削除します。この操作は元に戻せません。ユーザー辞書は削除されません", "This cannot be undone. Your user dictionary is kept"),
            PrimaryButtonText = Lang.T("削除", "Clear"),
            CloseButtonText = Lang.T("キャンセル", "Cancel"),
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
            Title = Lang.T("入力の記録をすべて削除しますか？", "Delete the whole input log?"),
            Content = Lang.T("この PC に残した記録をすべて削除します。この操作は元に戻せません", "All recorded lines on this PC will be deleted. This cannot be undone"),
            PrimaryButtonText = Lang.T("削除", "Delete"),
            CloseButtonText = Lang.T("キャンセル", "Cancel"),
            DefaultButton = ContentDialogButton.Close,
        };
        if (await dialog.ShowAsync() != ContentDialogResult.Primary) return;
        var (ok, message) = await Engine.RequestAsync("clear-input-log");
        // エンジンが動いていなければ、ファイルを直接消す
        if (!ok && Directory.Exists(InputLogDir))
        {
            foreach (var f in Directory.GetFiles(InputLogDir, "*.jsonl")) File.Delete(f);
            (ok, message) = (true, Lang.T("削除しました", "Deleted"));
        }
        Message.Severity = ok ? InfoBarSeverity.Success : InfoBarSeverity.Error;
        Message.Message = message;
        Message.IsOpen = true;
    }
}
