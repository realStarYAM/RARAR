using System.Runtime.InteropServices;
using Windows.ApplicationModel.DataTransfer;
using WinRT;

namespace Rarar.Support;

/// <summary>
/// Chemins déposés par l'Explorateur, lus aussitôt et tels quels. <c>GetStorageItemsAsync</c> convertit d'abord
/// chaque fichier en objet de Windows : sur un PC chargé, il arrive que rien n'en revienne.
/// </summary>
internal static unsafe partial class DroppedFiles
{
    private static readonly Guid DataObject = new("0000010e-0000-0000-c000-000000000046");

    /// <summary>Vide si la source ne donne pas de chemins de cette façon. À appeler avant tout <c>await</c>.</summary>
    public static List<string> Read(DataPackageView data)
    {
        List<string> paths = [];
        var iid = DataObject;
        if (Marshal.QueryInterface(((IWinRTObject)data).NativeObject.ThisPtr, in iid, out var pointer) < 0) return paths;
        try
        {
            // CF_HDROP, contenu entier, en mémoire globale.
            Format format = new() { Id = 15, Aspect = 1, Index = -1, Medium = 1 };
            Medium medium = default;
            // IDataObject::GetData suit les trois méthodes d'IUnknown.
            var getData = (delegate* unmanaged[Stdcall]<nint, Format*, Medium*, int>)(*(void***)pointer)[3];
            if (getData(pointer, &format, &medium) != 0) return paths;
            try
            {
                var count = DragQueryFile(medium.Handle, uint.MaxValue, null, 0);
                for (uint i = 0; i < count; i++)
                {
                    var name = new char[DragQueryFile(medium.Handle, i, null, 0) + 1];
                    fixed (char* n = name) paths.Add(new(n, 0, (int)DragQueryFile(medium.Handle, i, n, (uint)name.Length)));
                }
            }
            finally { ReleaseStgMedium(&medium); }
        }
        finally { Marshal.Release(pointer); }
        paths.RemoveAll(string.IsNullOrEmpty);
        return paths;
    }

    [StructLayout(LayoutKind.Sequential)] private struct Format { public ushort Id; public nint Device; public uint Aspect; public int Index; public uint Medium; }
    [StructLayout(LayoutKind.Sequential)] private struct Medium { public uint Kind; public nint Handle; public nint Owner; }

    [LibraryImport("shell32.dll", EntryPoint = "DragQueryFileW")] private static partial uint DragQueryFile(nint drop, uint index, char* name, uint size);
    [LibraryImport("ole32.dll")] private static partial void ReleaseStgMedium(Medium* medium);
}
