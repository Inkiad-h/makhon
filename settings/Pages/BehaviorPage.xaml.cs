using Makhon.Settings.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Windows.System;
using Windows.UI.Core;

namespace Makhon.Settings.Pages;

public sealed partial class BehaviorPage : Page
{
    public MainViewModel VM => App.VM;

    public BehaviorPage()
    {
        InitializeComponent();
    }

    // ---- keys while scrolling ---------------------------------------------------------------

    public string PreciseText(string keys) =>
        $"Hold {KeyCombo.Spoken(keys)} and turn the wheel for short, exact steps with no acceleration.";

    public string FastText(string keys) =>
        $"Hold {KeyCombo.Spoken(keys)} and turn the wheel to cover long pages quickly.";

    public string KeysWarning(string precise, string fast, string sideways) => KeyCombo.Warnings(precise, fast, sideways);

    public bool HasKeysWarning(string precise, string fast, string sideways) => KeysWarning(precise, fast, sideways).Length > 0;

    /// <summary>A Ctrl / Alt / Shift / Win button. Tag is "action|key".</summary>
    private void KeyToggle_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not ToggleButton button || button.Tag is not string tag) return;
        var parts = tag.Split('|');
        var (action, key) = (parts[0], parts[1]);
        var current = action switch
        {
            "precise" => VM.PreciseKeys,
            "fast" => VM.FastKeys,
            _ => VM.SidewaysKeys,
        };
        var next = KeyCombo.Toggle(current, key);
        if (next.Length == 0)
        {
            // A combination needs at least one key; the switch above turns the action off.
            button.IsChecked = true;
            return;
        }
        switch (action)
        {
            case "precise": VM.PreciseKeys = next; break;
            case "fast": VM.FastKeys = next; break;
            default: VM.SidewaysKeys = next; break;
        }
    }

    // ---- shortcuts --------------------------------------------------------------------------

    private void SetHotkey(object sender, string value)
    {
        switch ((sender as FrameworkElement)?.Tag as string)
        {
            case "pause": VM.PauseHotkey = value; break;
            case "app": VM.ToggleAppHotkey = value; break;
            case "feel": VM.NextFeelHotkey = value; break;
        }
    }

    private static bool Down(VirtualKey k) =>
        Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(k).HasFlag(CoreVirtualKeyStates.Down);

    /// <summary>Record a shortcut: modifiers plus one letter, digit or F-key.</summary>
    private void HotkeyBox_PreviewKeyDown(object sender, KeyRoutedEventArgs e)
    {
        var key = e.Key;
        if (key is VirtualKey.Tab) return;
        e.Handled = true;
        if (key is VirtualKey.Escape) return;
        if (key is VirtualKey.Back or VirtualKey.Delete)
        {
            SetHotkey(sender, "");
            return;
        }
        string? name = key switch
        {
            >= VirtualKey.A and <= VirtualKey.Z => ((char)('A' + (key - VirtualKey.A))).ToString(),
            >= VirtualKey.Number0 and <= VirtualKey.Number9 => ((char)('0' + (key - VirtualKey.Number0))).ToString(),
            >= VirtualKey.F1 and <= VirtualKey.F24 => "F" + (key - VirtualKey.F1 + 1),
            _ => null,
        };
        if (name is null) return; // a modifier on its own: wait for the real key

        var parts = new List<string>();
        if (Down(VirtualKey.Control)) parts.Add("Ctrl");
        if (Down(VirtualKey.Menu)) parts.Add("Alt");
        if (Down(VirtualKey.Shift)) parts.Add("Shift");
        if (Down(VirtualKey.LeftWindows) || Down(VirtualKey.RightWindows)) parts.Add("Win");
        if (parts.Count == 0) return; // needs at least one modifier
        parts.Add(name);
        SetHotkey(sender, string.Join("+", parts));
    }

    private void ClearHotkey_Click(object sender, RoutedEventArgs e) => SetHotkey(sender, "");
}
