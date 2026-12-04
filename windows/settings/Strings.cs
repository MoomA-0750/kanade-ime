using System.Globalization;
using Microsoft.Windows.ApplicationModel.Resources;

namespace Kanade.Settings;

/// <summary>
/// 画面の文字（Strings/en-US/Resources.resw が基準、Strings/ja-JP/Resources.resw が訳）。
/// 言語は Windows の表示言語で MRT Core が決める（日本語なら日本語、ほかは英語）。アプリの中で言語は切り替えない。
/// XAML は x:Uid、コードはここの Get・Format を使う
/// </summary>
public static class Res
{
    private static readonly ResourceLoader Loader = new();

    public static string Get(string key) => Loader.GetString(key);

    public static string Format(string key, params object[] args) => string.Format(CultureInfo.CurrentCulture, Get(key), args);
}
