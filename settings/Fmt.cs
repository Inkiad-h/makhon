namespace Makhon.Settings;

/// <summary>Value labels for x:Bind function bindings.</summary>
public static class Fmt
{
    public static string Percent(double v) => $"{Math.Round(v)}%";
    public static string Ms(double v) => $"{Math.Round(v)} ms";
    public static string Times(double v) => $"{v:0.0}×";
    public static string Sensitivity(double v) => v switch { < 0.25 => "Gentle", < 0.6 => "Medium", < 0.85 => "Eager", _ => "Aggressive" };
    public static string Friction(double v) => v switch { < 0.25 => "Long coast", < 0.6 => "Medium", _ => "Short coast" };
    public static bool Not(bool v) => !v;
    /// <summary>Is <paramref name="key"/> part of a wheel key combination (for the key toggle buttons).</summary>
    public static bool? HasKey(string combo, string key) => Services.KeyCombo.Has(combo, key);
    public static Microsoft.UI.Xaml.Visibility Show(bool v) => v ? Microsoft.UI.Xaml.Visibility.Visible : Microsoft.UI.Xaml.Visibility.Collapsed;
    public static Microsoft.UI.Xaml.Visibility Hide(bool v) => v ? Microsoft.UI.Xaml.Visibility.Collapsed : Microsoft.UI.Xaml.Visibility.Visible;
    public static Microsoft.UI.Xaml.Visibility ShowText(string? s) => string.IsNullOrEmpty(s) ? Microsoft.UI.Xaml.Visibility.Collapsed : Microsoft.UI.Xaml.Visibility.Visible;
}
