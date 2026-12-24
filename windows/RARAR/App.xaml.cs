using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Rarar.Models;
using Rarar.Support;

namespace Rarar;

public static class Program
{
    [STAThread]
    private static int Main(string[] args)
    {
        var request = LaunchRequest.Parse(args);
        // Appelés par l'installateur, sans ouvrir de fenêtre.
        if (request.Action == LaunchAction.Register) { ShellIntegration.Register(); return 0; }
        if (request.Action == LaunchAction.Unregister) { ShellIntegration.Unregister(); return 0; }
        if (SingleInstance.Forward(request)) return 0;

        WinRT.ComWrappersSupport.InitializeComWrappers();
        Application.Start(p =>
        {
            SynchronizationContext.SetSynchronizationContext(new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread()));
            _ = new App(request);
        });
        return 0;
    }
}

public sealed partial class App : Application
{
    private readonly LaunchRequest request;
    private MainWindow? window;

    public App(LaunchRequest request)
    {
        this.request = request;
        UnhandledException += (_, e) => Journal.Write(e.Exception);
        InitializeComponent();
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        _ = Task.Run(ExtractedItems.RemoveOld);
        window = new MainWindow(Preferences.Load());
        window.Activate();
        Journal.Watch(window.Model.HandleAsync(request));
        var queue = DispatcherQueue.GetForCurrentThread();
        _ = Task.Run(() => SingleInstance.ListenAsync(r => queue.TryEnqueue(() =>
        {
            window.BringToFront();
            Journal.Watch(window.Model.HandleAsync(r));
        })));
    }
}
