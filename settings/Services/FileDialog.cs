using System.Runtime.InteropServices;

namespace Makhon.Settings.Services;

/// <summary>The classic Windows Save / Open dialogs (comdlg32). Unlike the WinRT pickers
/// they need no package identity or WinRT marshalling, so they work in this unpackaged,
/// Native AOT app. Both are modal to the given window.</summary>
internal static class FileDialog
{
    public static string? Save(IntPtr owner, string title, string suggestedName, string filterName, string extension) =>
        Show(owner, title, suggestedName, filterName, extension, save: true);

    public static string? Open(IntPtr owner, string title, string filterName, string extension) =>
        Show(owner, title, "", filterName, extension, save: false);

    private const int MaxPath = 32768;
    private const uint OFN_OVERWRITEPROMPT = 0x2, OFN_HIDEREADONLY = 0x4, OFN_NOCHANGEDIR = 0x8,
                       OFN_PATHMUSTEXIST = 0x800, OFN_FILEMUSTEXIST = 0x1000, OFN_EXPLORER = 0x80000;

    private static unsafe string? Show(IntPtr owner, string title, string initial, string filterName, string extension, bool save)
    {
        // "Name (*.json)\0*.json\0All files\0*.*\0\0"
        var filter = $"{filterName} (*{extension})\0*{extension}\0All files\0*.*\0\0";
        var buffer = new char[MaxPath];
        initial.AsSpan(0, Math.Min(initial.Length, MaxPath - 1)).CopyTo(buffer);
        var defExt = extension.TrimStart('.');
        var docs = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);

        fixed (char* pFilter = filter, pFile = buffer, pTitle = title, pDefExt = defExt, pDir = docs)
        {
            var ofn = new OPENFILENAMEW
            {
                lStructSize = (uint)sizeof(OPENFILENAMEW),
                hwndOwner = owner,
                lpstrFilter = pFilter,
                nFilterIndex = 1,
                lpstrFile = pFile,
                nMaxFile = MaxPath,
                lpstrInitialDir = pDir,
                lpstrTitle = pTitle,
                lpstrDefExt = pDefExt,
                Flags = OFN_EXPLORER | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST |
                        (save ? OFN_OVERWRITEPROMPT : OFN_FILEMUSTEXIST),
            };
            var ok = save ? GetSaveFileNameW(&ofn) : GetOpenFileNameW(&ofn);
            if (ok == 0) return null; // cancelled (or failed: CommDlgExtendedError)
            return new string(pFile);
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private unsafe struct OPENFILENAMEW
    {
        public uint lStructSize;
        public IntPtr hwndOwner;
        public IntPtr hInstance;
        public char* lpstrFilter;
        public char* lpstrCustomFilter;
        public uint nMaxCustFilter;
        public uint nFilterIndex;
        public char* lpstrFile;
        public uint nMaxFile;
        public char* lpstrFileTitle;
        public uint nMaxFileTitle;
        public char* lpstrInitialDir;
        public char* lpstrTitle;
        public uint Flags;
        public ushort nFileOffset;
        public ushort nFileExtension;
        public char* lpstrDefExt;
        public IntPtr lCustData;
        public IntPtr lpfnHook;
        public IntPtr lpTemplateName;
        public IntPtr pvReserved;
        public uint dwReserved;
        public uint FlagsEx;
    }

    [DllImport("comdlg32.dll", ExactSpelling = true)]
    private static extern unsafe int GetSaveFileNameW(OPENFILENAMEW* ofn);

    [DllImport("comdlg32.dll", ExactSpelling = true)]
    private static extern unsafe int GetOpenFileNameW(OPENFILENAMEW* ofn);
}
