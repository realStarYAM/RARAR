using System.Runtime.InteropServices;

namespace Rarar.Support;

/// <summary>Empêche la mise en veille pendant un travail.</summary>
internal sealed partial class Awake : IDisposable
{
    private static int count;

    public static Awake Begin()
    {
        if (count++ == 0) SetThreadExecutionState(0x80000001);
        return new();
    }

    public void Dispose()
    {
        if (--count == 0) SetThreadExecutionState(0x80000000);
    }

    [LibraryImport("kernel32.dll")] private static partial uint SetThreadExecutionState(uint state);
}

/// <summary>Progression et clignotement sur le bouton de la barre des tâches.</summary>
internal sealed unsafe partial class Taskbar(nint window)
{
    private nint list = Create();

    private static nint Create()
    {
        Guid clsid = new("56FDF344-FD6D-11d0-958A-006097C9A090"), iid = new("ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf");
        return CoCreateInstance(clsid, 0, 1, iid, out var p) == 0 ? p : 0;
    }

    /// <summary><c>null</c> : aucun travail. Négatif : durée inconnue.</summary>
    public void Show(double? fraction, bool paused, bool failed)
    {
        if (list == 0) return;
        // ITaskbarList3 : SetProgressValue est la 10e méthode de l'interface, SetProgressState la 11e.
        var table = *(nint**)list;
        var state = fraction switch { null => failed ? 4 : 0, _ when paused => 8, < 0 => 1, _ => 2 };
        if (state is 2 or 4 or 8)
            ((delegate* unmanaged[Stdcall]<nint, nint, ulong, ulong, int>)table[9])(list, window, (ulong)(Math.Max(fraction ?? 1, 0) * 1000), 1000);
        ((delegate* unmanaged[Stdcall]<nint, nint, int, int>)table[10])(list, window, state);
    }

    /// <summary>Fait clignoter le bouton si la fenêtre n'est pas au premier plan.</summary>
    public void Flash()
    {
        if (GetForegroundWindow() == window) return;
        var info = new FlashInfo { Size = (uint)sizeof(FlashInfo), Window = window, Flags = 2 | 12, Count = 3 };
        FlashWindowEx(&info);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct FlashInfo { public uint Size; public nint Window; public uint Flags, Count, Timeout; }

    [LibraryImport("ole32.dll")] private static partial int CoCreateInstance(in Guid clsid, nint outer, int context, in Guid iid, out nint result);
    [LibraryImport("user32.dll")] private static partial nint GetForegroundWindow();
    [LibraryImport("user32.dll")] private static partial int FlashWindowEx(FlashInfo* info);
}
