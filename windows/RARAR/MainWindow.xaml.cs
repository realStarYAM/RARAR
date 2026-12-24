using System.ComponentModel;
using Microsoft.UI.Input;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.Windows.Storage.Pickers;
using Rarar.Engine;
using Rarar.Models;
using Rarar.Support;
using Rarar.Views;
using Windows.ApplicationModel.DataTransfer;
using Windows.Graphics;
using Windows.System;

namespace Rarar;

public sealed partial class MainWindow : Window, IAppWindow
{
    private readonly SemaphoreSlim dialogs = new(1);
    private readonly Taskbar taskbar;
    private readonly Microsoft.UI.System.ThemeSettings colors;
    private Screen? beforeSettings;
    private bool closing;

    public AppModel Model { get; }

    public MainWindow(Preferences preferences)
    {
        Model = new(this, preferences);
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(Bar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "RARAR.ico"));
        taskbar = new(WinRT.Interop.WindowNative.GetWindowHandle(this));
        colors = Microsoft.UI.System.ThemeSettings.CreateForWindowId(AppWindow.Id);
        colors.Changed += (_, _) => ApplyAppearance();
        ApplyAppearance();
        Resize();

        Tray.Model = Model;
        Tray.SizeChanged += (_, _) => ReserveTray();
        Model.PropertyChanged += OnModelChanged;
        AppWindow.Closing += OnClosing;
        Closed += (_, _) => ExtractedItems.RemoveMine();
        Root.ActualThemeChanged += (_, _) => PaintCaptionButtons();
        AddShortcuts();
        ShowScreen();
        Journal.Watch(WatchOperationsAsync());
    }

    // ---- Apparence

    public void ApplyAppearance()
    {
        // Le contraste élevé demandé à Windows passe avant nos couleurs.
        var style = colors.HighContrast ? null : RararEngine.Styles.FirstOrDefault(s => s.Id == Model.Preferences.Style);
        var changed = style != Styler.Current || Model.Preferences.Effects != Styler.Effects;
        if (changed) Styler.Apply(style, Model.Preferences.Effects);
        var theme = Model.Preferences.Theme switch
        {
            _ when style is not null => style.Dark ? ElementTheme.Dark : ElementTheme.Light,
            AppTheme.Light => ElementTheme.Light,
            AppTheme.Dark => ElementTheme.Dark,
            _ => ElementTheme.Default,
        };
        // WinUI ne relit ses ressources que si le thème change : un aller-retour les applique aussitôt.
        if (changed) Root.RequestedTheme = Root.ActualTheme == ElementTheme.Dark ? ElementTheme.Light : ElementTheme.Dark;
        Root.RequestedTheme = theme;
        Styler.PaintBackground(Back);
        Host.ContentTransitions = style is not null && Styler.Animated
            ? [new Microsoft.UI.Xaml.Media.Animation.EntranceThemeTransition { FromVerticalOffset = 12 }] : null;
        Tray.Animate(Styler.Animated);
        // Windows remplace lui-même ces matières par une couleur unie si la transparence est désactivée,
        // en économie d'énergie ou en contraste élevé.
        SystemBackdrop = Model.Preferences.Material switch
        {
            _ when style is not null && (style.Material == StyleMaterial.Solid || !Styler.Effects) => null,
            _ when style is { Material: StyleMaterial.Acrylic } => new DesktopAcrylicBackdrop(),
            _ when style is not null => new MicaBackdrop(),
            Material.Acrylic => new DesktopAcrylicBackdrop(),
            Material.MicaAlt => new MicaBackdrop { Kind = Microsoft.UI.Composition.SystemBackdrops.MicaKind.BaseAlt },
            _ => new MicaBackdrop(),
        };
        PaintCaptionButtons();
    }

    private void PaintCaptionButtons() => AppWindow.TitleBar.PreferredTheme =
        Root.ActualTheme == ElementTheme.Dark ? TitleBarTheme.Dark : TitleBarTheme.Light;

    [WinRT.DynamicWindowsRuntimeCast(typeof(OverlappedPresenter))]
    private void Resize()
    {
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Nearest).WorkArea;
        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        var size = new SizeInt32(Math.Min((int)(1060 * scale), area.Width), Math.Min((int)(700 * scale), area.Height));
        AppWindow.MoveAndResize(new RectInt32(area.X + (area.Width - size.Width) / 2, area.Y + (area.Height - size.Height) / 2, size.Width, size.Height));
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.PreferredMinimumWidth = (int)(560 * scale);
            p.PreferredMinimumHeight = (int)(480 * scale);
        }
    }

    [System.Runtime.InteropServices.LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint window);

    [WinRT.DynamicWindowsRuntimeCast(typeof(OverlappedPresenter))]
    public void BringToFront()
    {
        if (AppWindow.Presenter is OverlappedPresenter { State: OverlappedPresenterState.Minimized } p) p.Restore();
        AppWindow.MoveInZOrderAtTop();
        Activate();
    }

    // ---- Écrans

    private void OnModelChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(AppModel.Screen)) ShowScreen();
    }

    private void ShowScreen()
    {
        var (view, title, subtitle) = Model.Screen switch
        {
            ArchiveScreen s => ((UIElement)new ArchiveView(Model, s.Model), s.Model.Name, s.Model.Summary),
            ComposeScreen s => (new ComposeView(Model, s.Model), "Nouvelle archive", ""),
            OpeningScreen s => (new OpeningView(Path.GetFileName(s.Path)), Path.GetFileName(s.Path), ""),
            SettingsScreen => (new SettingsView(this), "Réglages", ""),
            _ => (new HomeView(Model), "RARAR", ""),
        };
        Host.Content = view;
        ReserveTray();
        (Bar.Title, Bar.Subtitle) = (title, subtitle);
        Bar.IsBackButtonVisible = Model.Screen is not HomeScreen;
        SettingsButton.Visibility = Model.Screen is SettingsScreen ? Visibility.Collapsed : Visibility.Visible;
        AppWindow.Title = Model.Screen is HomeScreen ? "RARAR" : $"{title} - RARAR";
    }

    /// <summary>Le bandeau des travaux ne cache rien : la liste défile derrière, le reste se pousse.</summary>
    private void ReserveTray()
    {
        var height = Tray.Visibility == Visibility.Visible ? Tray.ActualHeight : 0;
        var archive = Host.Content as ArchiveView;
        archive?.ReserveBottom(height);
        Host.Margin = new(0, 0, 0, archive is null ? height : 0);
    }

    private void OnBack(TitleBar sender, object args) => GoBack();

    private void GoBack()
    {
        if (Host.Content is ArchiveView view && view.GoUp()) return;
        if (Model.Screen is SettingsScreen && beforeSettings is not null) Model.Show(beforeSettings);
        else Model.GoHome();
    }

    private void OnSettings(object sender, RoutedEventArgs e) => OpenSettings();

    private void OpenSettings()
    {
        if (Model.Screen is SettingsScreen or OpeningScreen) return;
        beforeSettings = Model.Screen;
        Model.ShowSettings();
    }

    private void AddShortcuts()
    {
        void Add(VirtualKey key, VirtualKeyModifiers modifiers, Action action)
        {
            var a = new KeyboardAccelerator { Key = key, Modifiers = modifiers };
            a.Invoked += (_, e) => { e.Handled = true; action(); };
            Root.KeyboardAccelerators.Add(a);
        }
        Root.KeyboardAcceleratorPlacementMode = KeyboardAcceleratorPlacementMode.Hidden;
        const VirtualKeyModifiers ctrl = VirtualKeyModifiers.Control, shift = VirtualKeyModifiers.Shift, alt = VirtualKeyModifiers.Menu;
        ArchiveModel? Current() => (Model.Screen as ArchiveScreen)?.Model;
        Add(VirtualKey.O, ctrl, () => Journal.Watch(Model.ChooseArchiveAsync()));
        Add(VirtualKey.N, ctrl, () => Journal.Watch(Model.ChooseFilesAsync()));
        Add(VirtualKey.E, ctrl, () => { if (Current() is { } m) Journal.Watch(Model.ExtractAsync(m.Path, model: m)); });
        Add(VirtualKey.E, ctrl | shift, () => { if (Current() is { } m) Journal.Watch(Model.ExtractChoosingFolderAsync(m)); });
        Add(VirtualKey.T, ctrl, () => { if (Current() is { } m) Journal.Watch(Model.TestAsync(m.Path, m)); });
        Add(VirtualKey.F, ctrl, () => (Host.Content as ArchiveView)?.FocusSearch());
        Add(VirtualKey.Up, alt, () => (Host.Content as ArchiveView)?.GoUp());
        Add(VirtualKey.Left, alt, () => { if (Model.Screen is not HomeScreen) GoBack(); });
        Add((VirtualKey)188, ctrl, OpenSettings);
    }

    // ---- Glisser-déposer

    /// <summary>Des fichiers, sauf ceux qui viennent de notre propre liste.</summary>
    private static bool Accepts(DataPackageView data) => data.Contains(StandardDataFormats.StorageItems) && !data.Contains(ArchiveView.OwnDrag);

    private void OnDragOver(object sender, DragEventArgs e)
    {
        if (!Accepts(e.DataView)) return;
        e.AcceptedOperation = DataPackageOperation.Copy;
        e.DragUIOverride.Caption = Model.Screen is ComposeScreen ? "Ajouter à l’archive" : "Déposer dans RARAR";
        (Host.Content as HomeView)?.SetTargeted(true);
    }

    private void OnDragLeave(object sender, DragEventArgs e) => (Host.Content as HomeView)?.SetTargeted(false);

    private async void OnDrop(object sender, DragEventArgs e)
    {
        (Host.Content as HomeView)?.SetTargeted(false);
        if (!Accepts(e.DataView)) return;
        var deferral = e.GetDeferral();
        List<string> paths;
        try { paths = [.. (await e.DataView.GetStorageItemsAsync()).Select(i => i.Path).Where(p => p.Length > 0)]; }
        finally { deferral.Complete(); }
        BringToFront();
        if (paths.Count == 0)
        {
            await ShowErrorAsync("Ces éléments n’ont pas pu être lus", "Les enregistrer d’abord dans un dossier, puis les déposer dans RARAR.");
            return;
        }
        await Model.ReceiveAsync(paths);
    }

    // ---- Travaux

    private async Task WatchOperationsAsync()
    {
        while (!closing)
        {
            var active = Model.Operations.Where(o => o.IsActive).ToList();
            var known = active.Where(o => o.Fraction >= 0).ToList();
            double? fraction = active.Count == 0 ? null : known.Count == 0 ? -1 : known.Average(o => o.Fraction);
            taskbar.Show(fraction, active.Count > 0 && active.All(o => o.IsPaused), Model.Operations.Any(o => o.State == Engine.JobState.Failed));
            await Task.Delay(250);
        }
    }

    public void Attention() => taskbar.Flash();

    private async void OnClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (closing || !Model.HasActiveOperations) { closing = true; return; }
        args.Cancel = true;
        if (!await ConfirmAsync("Quitter RARAR et arrêter le travail en cours ?",
            "Les fichiers incomplets seront effacés. Les originaux ne changent pas.", "Arrêter et quitter")) return;
        await Model.CancelAllAsync();
        closing = true;
        Close();
    }

    // ---- Questions

    private async Task<ContentDialogResult> ShowAsync(ContentDialog dialog)
    {
        // WinUI n'accepte qu'un dialogue à la fois.
        await dialogs.WaitAsync();
        try
        {
            while (Root.XamlRoot is null) await Task.Delay(30);
            dialog.XamlRoot = Root.XamlRoot;
            dialog.RequestedTheme = Root.ActualTheme;
            return await dialog.ShowAsync();
        }
        finally { dialogs.Release(); }
    }

    public Task ShowDialogAsync(ContentDialog dialog) => ShowAsync(dialog);

    public async Task<string?> AskPasswordAsync(string name, bool isRetry)
    {
        var box = new PasswordBox { PlaceholderText = "Mot de passe" };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(box, "Mot de passe");
        var panel = new StackPanel { Spacing = 12, MinWidth = 320 };
        panel.Children.Add(new TextBlock { Text = $"« {name} » est protégée.", TextWrapping = TextWrapping.Wrap });
        panel.Children.Add(box);
        if (isRetry) panel.Children.Add(new InfoBar { IsOpen = true, IsClosable = false, Severity = InfoBarSeverity.Error, Message = "Mot de passe incorrect" });
        var dialog = new ContentDialog
        {
            Title = "Mot de passe nécessaire", Content = panel, PrimaryButtonText = "Déverrouiller", CloseButtonText = "Annuler",
            DefaultButton = ContentDialogButton.Primary, IsPrimaryButtonEnabled = false,
        };
        box.PasswordChanged += (_, _) => dialog.IsPrimaryButtonEnabled = box.Password.Length > 0;
        dialog.Opened += (_, _) => box.Focus(FocusState.Programmatic);
        BringToFront();
        return await ShowAsync(dialog) == ContentDialogResult.Primary ? box.Password : null;
    }

    public Task ShowErrorAsync(string title, string message) =>
        ShowAsync(new ContentDialog { Title = title, Content = message, CloseButtonText = "OK", DefaultButton = ContentDialogButton.Close });

    public async Task<bool> ConfirmAsync(string title, string message, string action) =>
        await ShowAsync(new ContentDialog
        {
            Title = title, Content = message, PrimaryButtonText = action, CloseButtonText = "Continuer le travail", DefaultButton = ContentDialogButton.Close,
        }) == ContentDialogResult.Primary;

    // ---- Choix de fichiers

    public async Task<string?> PickArchiveAsync()
    {
        var picker = new FileOpenPicker(AppWindow.Id) { CommitButtonText = "Ouvrir" };
        foreach (var ext in Archives.Extensions) picker.FileTypeFilter.Add(ext);
        return (await picker.PickSingleFileAsync())?.Path;
    }

    public async Task<IReadOnlyList<string>> PickFilesAsync()
    {
        var picker = new FileOpenPicker(AppWindow.Id) { CommitButtonText = "Choisir" };
        picker.FileTypeFilter.Add("*");
        return (await picker.PickMultipleFilesAsync()).Select(f => f.Path).ToList();
    }

    public async Task<string?> PickFolderAsync(string prompt) =>
        (await new FolderPicker(AppWindow.Id) { CommitButtonText = prompt }.PickSingleFolderAsync())?.Path;
}
