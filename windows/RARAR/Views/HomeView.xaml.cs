using System.Numerics;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Rarar.Models;
using Rarar.Support;

namespace Rarar.Views;

public sealed partial class HomeView : UserControl
{
    private readonly AppModel model;
    private bool targeted;

    public HomeView(AppModel model)
    {
        this.model = model;
        InitializeComponent();
        Panel.ScaleTransition = new() { Duration = Styler.Motion(200) };
        LeftArrow.TranslationTransition = new() { Duration = Styler.Motion(250) };
        RightArrow.TranslationTransition = new() { Duration = Styler.Motion(250) };
        if (Styler.Current is { } style) Panel.CornerRadius = new(style.Radius);
        Styler.CastShadow(Shade, Panel);
        // Centré dans la fenêtre, et défilant seulement si elle est trop basse.
        Scroller.SizeChanged += (_, e) => Center.MinHeight = e.NewSize.Height;
        model.Operations.CollectionChanged += OnOperationsChanged;
        Unloaded += (_, _) => model.Operations.CollectionChanged -= OnOperationsChanged;
        foreach (var path in model.Preferences.Recents.Where(File.Exists).Take(3)) Recents.Children.Add(RecentButton(path));
        ShowRecents();
    }

    private void OnOperationsChanged(object? sender, object e) => ShowRecents();

    private void ShowRecents() => RecentPanel.Visibility =
        Recents.Children.Count > 0 && model.Operations.Count == 0 ? Visibility.Visible : Visibility.Collapsed;

    private Button RecentButton(string path)
    {
        var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
        content.Children.Add(new Image { Source = FileIcons.OfPath(path), Width = 18, Height = 18 });
        content.Children.Add(new TextBlock { Text = Path.GetFileName(path), TextTrimming = TextTrimming.CharacterEllipsis, MaxWidth = 130 });
        var button = new Button { Content = content };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, Path.GetFileName(path));
        ToolTipService.SetToolTip(button, path);
        button.Click += (_, _) => Journal.Watch(model.OpenAsync(path));
        return button;
    }

    /// <summary>Les deux flèches du logo se resserrent quand des fichiers arrivent.</summary>
    public void SetTargeted(bool value)
    {
        if (targeted == value) return;
        targeted = value;
        Panel.CenterPoint = new Vector3(Panel.ActualSize / 2, 0);
        Panel.Scale = new Vector3(value ? 0.98f : 1f);
        Panel.Background = Ui.Brush(value ? "ControlFillColorSecondaryBrush" : "CardBackgroundFillColorDefaultBrush");
        Panel.BorderBrush = Ui.Brush(value ? "AccentFillColorDefaultBrush" : "CardStrokeColorDefaultBrush");
        LeftArrow.Translation = new Vector3(value ? 14 : 0, 0, 0);
        RightArrow.Translation = new Vector3(value ? -14 : 0, 0, 0);
        Headline.Text = value ? "Relâcher pour continuer" : "Déposer une archive ou des fichiers";
    }

    private void OnOpen(object sender, RoutedEventArgs e) => Journal.Watch(model.ChooseArchiveAsync());
    private void OnFiles(object sender, RoutedEventArgs e) => Journal.Watch(model.ChooseFilesAsync());
    private void OnFolder(object sender, RoutedEventArgs e) => Journal.Watch(model.ChooseFolderAsync());
}
