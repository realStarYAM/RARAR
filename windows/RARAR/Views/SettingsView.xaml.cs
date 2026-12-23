using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Rarar.Engine;
using Rarar.Support;

namespace Rarar.Views;

public sealed partial class SettingsView : UserControl
{
    private readonly MainWindow window;
    private readonly bool ready;
    private Preferences Preferences => window.Model.Preferences;

    public SettingsView(MainWindow window)
    {
        this.window = window;
        InitializeComponent();
        Theme.SelectedIndex = (int)Preferences.Theme;
        Material.SelectedIndex = (int)Preferences.Material;
        OnOpen.SelectedIndex = Preferences.ExtractOnOpen ? 1 : 0;
        Junk.IsOn = Preferences.ExcludeJunk;
        Reveal.IsOn = Preferences.RevealWhenDone;
        Shell.IsOn = ShellIntegration.IsPackaged || ShellIntegration.IsRegistered;
        if (ShellIntegration.IsPackaged)
        {
            Shell.IsEnabled = false;
            ShellHint.Text = "Compresser et extraire d’un clic droit. Géré par Windows pour cette version de RARAR.";
        }
        Version.Text = $"Créé par Rodrigue & Adel  ·  Version {RararEngine.Version}{(Preferences.IsPortable ? " portable" : "")}";
        ready = true;
    }

    private void Change(Action change)
    {
        if (!ready) return;
        change();
        Preferences.Save();
    }

    private void OnTheme(object sender, SelectionChangedEventArgs e) => Change(() => { Preferences.Theme = (AppTheme)Theme.SelectedIndex; window.ApplyAppearance(); });
    private void OnMaterial(object sender, SelectionChangedEventArgs e) => Change(() => { Preferences.Material = (Material)Material.SelectedIndex; window.ApplyAppearance(); });
    private void OnOpenChanged(object sender, SelectionChangedEventArgs e) => Change(() => Preferences.ExtractOnOpen = OnOpen.SelectedIndex == 1);
    private void OnJunk(object sender, RoutedEventArgs e) => Change(() => Preferences.ExcludeJunk = Junk.IsOn);
    private void OnReveal(object sender, RoutedEventArgs e) => Change(() => Preferences.RevealWhenDone = Reveal.IsOn);

    private void OnShell(object sender, RoutedEventArgs e)
    {
        if (!ready) return;
        if (Shell.IsOn) ShellIntegration.Register(); else ShellIntegration.Unregister();
    }

    private void OnLicenses(object sender, RoutedEventArgs e)
    {
        var file = Path.Combine(AppContext.BaseDirectory, "Licences.txt");
        var text = File.Exists(file) ? File.ReadAllText(file) : "Fichier de licences absent.";
        // Un élément par paragraphe : seuls les paragraphes visibles sont mis en page.
        var list = new ScrollViewer
        {
            Width = 640, Height = 420, IsTabStop = true,
            Content = new ItemsRepeater
            {
                ItemsSource = text.ReplaceLineEndings("\n").Split("\n\n", StringSplitOptions.RemoveEmptyEntries).Select(p => p.Trim('\n')).ToList(),
                ItemTemplate = Ui.Template(Resources, "Paragraph"),
            },
        };
        var dialog = new ContentDialog { Title = "Licences et crédits", Content = list, CloseButtonText = "Fermer", DefaultButton = ContentDialogButton.Close };
        dialog.Resources["ContentDialogMaxWidth"] = 760.0;
        Journal.Watch(window.ShowDialogAsync(dialog));
    }
}
