using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI.Xaml.Media.Imaging;
using Rarar.Models;

namespace Rarar.Support;

/// <summary>Icônes et noms de types de l'Explorateur, un par type de fichier.</summary>
public static unsafe partial class FileIcons
{
    private const uint UseAttributes = 0x10, WithIcon = 0x100, TypeName = 0x400;
    private static readonly Dictionary<string, (WriteableBitmap? Icon, string Type)> Cache = [];

    public static WriteableBitmap? Of(ArchiveItem item) => Get(item).Icon;
    public static string TypeOf(ArchiveItem item) => Get(item).Type;

    /// <summary>Icône d'un élément du disque.</summary>
    public static WriteableBitmap? OfPath(string path) =>
        Directory.Exists(path) ? Get("/", "dossier", 0x10).Icon : Get(Path.GetExtension(path).ToLowerInvariant(), "x" + Path.GetExtension(path), 0x80).Icon;

    private static (WriteableBitmap? Icon, string Type) Get(ArchiveItem item) =>
        item.IsFolder ? Get("/", "dossier", 0x10) : Get(item.Extension, "x" + item.Extension, 0x80);

    private static (WriteableBitmap? Icon, string Type) Get(string key, string name, uint attributes)
    {
        if (Cache.TryGetValue(key, out var known)) return known;
        FileInfoW info;
        fixed (char* n = name)
        {
            if (SHGetFileInfoW(n, attributes, &info, (uint)sizeof(FileInfoW), UseAttributes | WithIcon | TypeName) == 0) return Cache[key] = (null, "Fichier");
        }
        try { return Cache[key] = (Draw(info.Icon), new string(info.TypeName)); }
        finally { if (info.Icon != 0) DestroyIcon(info.Icon); }
    }

    /// <summary>Dessine l'icône dans une image à transparence, ce que WinUI sait afficher.</summary>
    private static WriteableBitmap? Draw(nint icon)
    {
        const int size = 32;
        if (icon == 0) return null;
        var header = new BitmapHeader { Size = (uint)sizeof(BitmapHeader), Width = size, Height = -size, Planes = 1, Bits = 32 };
        void* bits;
        var context = CreateCompatibleDC(0);
        var bitmap = CreateDIBSection(context, &header, 0, &bits, 0, 0);
        if (bitmap == 0) { DeleteDC(context); return null; }
        var old = SelectObject(context, bitmap);
        DrawIconEx(context, 0, 0, icon, size, size, 0, 0, 3);
        GdiFlush();
        var pixels = new ReadOnlySpan<byte>(bits, size * size * 4).ToArray();
        SelectObject(context, old);
        DeleteObject(bitmap);
        DeleteDC(context);
        // WinUI attend des couleurs déjà multipliées par la transparence.
        for (var i = 0; i < pixels.Length; i += 4)
            for (var c = 0; c < 3; c++) pixels[i + c] = Math.Min(pixels[i + c], pixels[i + 3]);
        var image = new WriteableBitmap(size, size);
        using (var stream = image.PixelBuffer.AsStream()) stream.Write(pixels);
        return image;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct FileInfoW { public nint Icon; public int Index; public uint Attributes; public fixed char DisplayName[260]; public fixed char TypeName[80]; }

    [StructLayout(LayoutKind.Sequential)]
    private struct BitmapHeader { public uint Size; public int Width, Height; public ushort Planes, Bits; public uint Compression, ImageSize; public int X, Y; public uint Used, Important; }

    [LibraryImport("shell32.dll")] private static partial nint SHGetFileInfoW(char* path, uint attributes, FileInfoW* info, uint size, uint flags);
    [LibraryImport("user32.dll")] private static partial int DestroyIcon(nint icon);
    [LibraryImport("user32.dll")] private static partial int DrawIconEx(nint context, int x, int y, nint icon, int width, int height, uint step, nint brush, uint flags);
    [LibraryImport("gdi32.dll")] private static partial nint CreateCompatibleDC(nint context);
    [LibraryImport("gdi32.dll")] private static partial nint CreateDIBSection(nint context, BitmapHeader* header, uint usage, void** bits, nint section, uint offset);
    [LibraryImport("gdi32.dll")] private static partial nint SelectObject(nint context, nint item);
    [LibraryImport("gdi32.dll")] private static partial int DeleteObject(nint item);
    [LibraryImport("gdi32.dll")] private static partial int DeleteDC(nint context);
    [LibraryImport("gdi32.dll")] private static partial int GdiFlush();
}
