namespace Makhon.Settings.Services;

/// <summary>Modifier-key combinations held with the wheel, stored as "Ctrl+Alt+Shift+Win"
/// (any subset, in that order). The core matches them exactly (core/src/settings.rs).</summary>
public static class KeyCombo
{
    public static readonly string[] Modifiers = ["Ctrl", "Alt", "Shift", "Win"];

    public static HashSet<string> Parse(string? combo)
    {
        var set = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach (var part in (combo ?? "").Split('+', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries))
        {
            var m = Modifiers.FirstOrDefault(x => x.Equals(part, StringComparison.OrdinalIgnoreCase))
                ?? (part.Equals("control", StringComparison.OrdinalIgnoreCase) ? "Ctrl" : null)
                ?? (part.Equals("windows", StringComparison.OrdinalIgnoreCase) ? "Win" : null);
            if (m is not null) set.Add(m);
        }
        return set;
    }

    public static string Format(IEnumerable<string> keys)
    {
        var set = new HashSet<string>(keys, StringComparer.OrdinalIgnoreCase);
        return string.Join("+", Modifiers.Where(set.Contains));
    }

    public static string Normalize(string? combo) => Format(Parse(combo));

    public static bool Has(string? combo, string key) => Parse(combo).Contains(key);

    /// <summary>The combination with <paramref name="key"/> added or removed.</summary>
    public static string Toggle(string? combo, string key)
    {
        var set = Parse(combo);
        if (!set.Remove(key)) set.Add(key);
        return Format(set);
    }

    /// <summary>"Ctrl + Shift" for reading.</summary>
    public static string Spoken(string? combo)
    {
        var s = Normalize(combo);
        return s.Length == 0 ? "nothing" : s.Replace("+", " + ");
    }

    /// <summary>Problems with the wheel combinations, in plain words; empty when all is well.</summary>
    public static string Warnings(string precise, string fast, string sideways)
    {
        var notes = new List<string>();
        (string Name, string Combo)[] all = [("Precise", Normalize(precise)), ("Fast", Normalize(fast)), ("Sideways", Normalize(sideways))];
        for (var i = 0; i < all.Length; i++)
            for (var j = i + 1; j < all.Length; j++)
                if (all[i].Combo.Length > 0 && all[i].Combo == all[j].Combo)
                    notes.Add($"{all[i].Name} and {all[j].Name} both use {Spoken(all[i].Combo)}, so only {all[i].Name} will work.");

        if (all.Any(a => Has(a.Combo, "Ctrl")))
            notes.Add("Apps zoom while Ctrl is held, so a combination with Ctrl may zoom the page instead of scrolling it.");
        if (all.Take(2).Any(a => Has(a.Combo, "Shift")))
            notes.Add("Browsers and many apps turn the wheel sideways while Shift is held, so Precise or Fast with Shift may scroll sideways there.");
        return string.Join(" ", notes);
    }
}
