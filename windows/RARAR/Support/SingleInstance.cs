using System.IO.Pipes;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;

namespace Rarar.Support;

/// <summary>Une seule fenêtre : un second lancement transmet sa demande à la première.</summary>
internal static partial class SingleInstance
{
    // Distingue les sessions Windows, et la version installée de la version portable.
    private static readonly string Name = "RARAR-" + Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(
        $"{Environment.UserDomainName}\\{Environment.UserName}|{System.Diagnostics.Process.GetCurrentProcess().SessionId}|{Preferences.Folder}")))[..16];

    private static Mutex? mutex;
    // Nom fixe, lu par le désinstallateur (windows/installateur.iss).
    private static Mutex? open;

    /// <summary>Vrai si une instance déjà ouverte a pris la demande.</summary>
    public static bool Forward(LaunchRequest request)
    {
        mutex = new Mutex(true, @"Local\" + Name, out var first);
        if (first)
        {
            if (!Preferences.IsPortable) open = new Mutex(false, @"Local\RARAR-Ouverte");
            return false;
        }
        try
        {
            using var pipe = new NamedPipeClientStream(".", Name, PipeDirection.Out, PipeOptions.CurrentUserOnly);
            pipe.Connect(5000);
            AllowSetForegroundWindow(-1);
            pipe.Write(Encoding.UTF8.GetBytes(request.Encode()));
            return true;
        }
        // L'autre se ferme, ou tourne en administrateur : on ouvre alors une fenêtre à part.
        catch (Exception e) when (e is IOException or TimeoutException or UnauthorizedAccessException) { return false; }
    }

    public static async Task ListenAsync(Action<LaunchRequest> receive)
    {
        while (true)
        {
            try
            {
                await using var pipe = new NamedPipeServerStream(Name, PipeDirection.In, NamedPipeServerStream.MaxAllowedServerInstances,
                    PipeTransmissionMode.Byte, PipeOptions.Asynchronous | PipeOptions.CurrentUserOnly);
                await pipe.WaitForConnectionAsync();
                using var reader = new StreamReader(pipe, Encoding.UTF8);
                receive(LaunchRequest.Decode(await reader.ReadToEndAsync()));
            }
            catch (IOException) { await Task.Delay(200); }
            catch (UnauthorizedAccessException) { return; }
        }
    }

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool AllowSetForegroundWindow(int process);
}
