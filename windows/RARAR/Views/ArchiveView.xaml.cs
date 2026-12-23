using System.ComponentModel;
using System.Globalization;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Rarar.Engine;
using Rarar.Models;
using Rarar.Support;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;
using Windows.Storage.Streams;
using Windows.System;

namespace Rarar.Views;

public sealed partial class ArchiveView : UserControl
{
    /// <summary>Au-delà, l'aperçu attend qu'on le demande.</summary>
    private const long AutomaticLimit = 64 << 20;

    private readonly AppModel app;
    private int previewRequest;

    /// <summary>Un glisser part de cette liste : la fenêtre ne doit pas le recevoir.</summary>
    public static bool IsDragging { get; private set; }

    public ArchiveView(AppModel app, ArchiveModel archive)
    {
        (this.app, Archive) = (app, archive);
        InitializeComponent();
        Archive.PropertyChanged += OnArchiveChanged;
        Unloaded += (_, _) => Archive.PropertyChanged -= OnArchiveChanged;
        SizeChanged += (_, _) => ShowPreviewPane();
        Loaded += (_, _) => List.Focus(FocusState.Programmatic);
        PreviewToggle.IsChecked = app.Preferences.ShowPreview;
        ShowPreviewPane();
        ShowHeaders();
        ShowEmptyText();
        ShowSelection();
    }

    public ArchiveModel Archive { get; }

    private List<ArchiveItem> Selection => [.. List.SelectedItems.Cast<ArchiveItem>()];
    private List<string> SelectedIds => [.. Selection.Select(i => i.Id)];
    private ArchiveItem? Single => List.SelectedItems.Count == 1 ? (ArchiveItem)List.SelectedItems[0] : null;

    private void OnArchiveChanged(object? sender, PropertyChangedEventArgs e)
    {
        if (e.PropertyName == nameof(ArchiveModel.Rows)) { ShowHeaders(); ShowEmptyText(); }
        if (e.PropertyName == nameof(ArchiveModel.Password)) ShowSelection();
    }

    // ---- Navigation

    /// <summary>Remonte d'un niveau, en gardant sélectionné le dossier que l'on quitte.</summary>
    public bool GoUp()
    {
        if (Archive.Folder.Length == 0) return false;
        var left = Archive.Folder;
        Archive.Enter(ArchiveItem.ParentOf(left));
        if (Archive.Rows.FirstOrDefault(i => i.Id == left) is { } item)
        {
            List.SelectedItem = item;
            List.ScrollIntoView(item);
        }
        return true;
    }

    public void ReserveBottom(double height)
    {
        List.Padding = new(4, 4, 4, 12 + height);
        PreviewGrid.Padding = new(16, 16, 16, 16 + height);
    }

    public void FocusSearch() => SearchBox.Focus(FocusState.Keyboard);

    private void OnCrumb(BreadcrumbBar sender, BreadcrumbBarItemClickedEventArgs e) => Archive.Enter(((PathPart)e.Item).Path);

    private void OnSearch(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs e)
    {
        if (e.Reason == AutoSuggestionBoxTextChangeReason.UserInput) Archive.Search = sender.Text;
    }

    private void OpenItem(ArchiveItem item)
    {
        if (item.IsFolder) { Archive.Enter(item.Id); List.Focus(FocusState.Programmatic); }
        else Journal.Watch(app.OpenItemAsync(Archive, item));
    }

    private void OnDoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        if (Ui.Item<ArchiveItem>(e.OriginalSource) is { } item) OpenItem(item);
    }

    private void OnListKey(object sender, KeyRoutedEventArgs e)
    {
        switch (e.Key)
        {
            case VirtualKey.Enter when Single is { } item: OpenItem(item); break;
            case VirtualKey.Back: GoUp(); break;
            default: return;
        }
        e.Handled = true;
    }

    private void OnSort(object sender, RoutedEventArgs e) => Archive.SortBy(Enum.Parse<SortColumn>(Ui.Tag(sender)));

    private void ShowHeaders()
    {
        foreach (var (button, column, title) in new[]
        {
            (NameHeader, SortColumn.Name, "Nom"), (SizeHeader, SortColumn.Size, "Taille"),
            (PackedHeader, SortColumn.Packed, "Compressé"), (ModifiedHeader, SortColumn.Modified, "Modifié"),
        })
        {
            var content = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 6 };
            content.Children.Add(new TextBlock { Text = title });
            if (Archive.Sort == column) content.Children.Add(new FontIcon { Glyph = Archive.Descending ? "\uE70D" : "\uE70E", FontSize = 9 });
            button.Content = content;
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, $"Trier par {title.ToLowerInvariant()}");
        }
    }

    private void ShowEmptyText() => EmptyText.Text =
        Archive.Rows.Count > 0 ? "" : Archive.IsSearching ? $"Aucun résultat pour « {Archive.Search.Trim()} »" : "Dossier vide";

    // ---- Actions

    private void OnExtractAll(SplitButton sender, SplitButtonClickEventArgs e) => Journal.Watch(app.ExtractAsync(Archive.Path, model: Archive));
    private void OnExtractAllHere(object sender, RoutedEventArgs e) => Journal.Watch(app.ExtractAsync(Archive.Path, model: Archive));
    private void OnExtractAllTo(object sender, RoutedEventArgs e) => Journal.Watch(app.ExtractChoosingFolderAsync(Archive));
    private void OnExtractSelection(object sender, RoutedEventArgs e) { if (SelectedIds is { Count: > 0 } ids) Journal.Watch(app.ExtractAsync(Archive.Path, ids, model: Archive)); }
    private void OnExtractSelectionTo(object sender, RoutedEventArgs e) { if (SelectedIds is { Count: > 0 } ids) Journal.Watch(app.ExtractChoosingFolderAsync(Archive, ids)); }
    private void OnTest(object sender, RoutedEventArgs e) => Journal.Watch(app.TestAsync(Archive.Path, Archive));
    private void OnUnlock(object sender, RoutedEventArgs e) => Journal.Watch(app.UnlockAsync(Archive));
    private void OnMenuOpen(object sender, RoutedEventArgs e) { if (Single is { } item) OpenItem(item); }

    private void OnExtractMenu(object sender, object e) =>
        SelectionHere.IsEnabled = SelectionTo.IsEnabled = List.SelectedItems.Count > 0;

    private void OnRightTapped(object sender, RightTappedRoutedEventArgs e)
    {
        // Un clic droit hors de la sélection la remplace, comme dans l'Explorateur.
        if (Ui.Item<ArchiveItem>(e.OriginalSource) is { } item && !List.SelectedItems.Contains(item)) List.SelectedItem = item;
    }

    private void OnItemMenu(object sender, object e)
    {
        if (List.SelectedItems.Count == 0) { ItemMenu.Hide(); return; }
        MenuOpen.Visibility = Single is null ? Visibility.Collapsed : Visibility.Visible;
    }

    private void OnCopyPath(object sender, RoutedEventArgs e)
    {
        var data = new DataPackage();
        data.SetText(string.Join(Environment.NewLine, SelectedIds));
        Clipboard.SetContent(data);
    }

    // ---- Glisser vers l'Explorateur : l'extraction n'a lieu qu'au moment du dépôt

    private void OnDragStarting(object sender, DragItemsStartingEventArgs e)
    {
        var items = e.Items.Cast<ArchiveItem>().ToList();
        if (items.Any(i => i.Encrypted) && Archive.Password is null) { e.Cancel = true; return; }
        IsDragging = true;
        var (path, password) = (Archive.Path, Archive.Password);
        e.Data.RequestedOperation = DataPackageOperation.Copy;
        e.Data.SetDataProvider(StandardDataFormats.StorageItems, async request =>
        {
            var deferral = request.GetDeferral();
            try
            {
                List<IStorageItem> files = [];
                foreach (var item in items)
                {
                    string file;
                    // Un lien ne donne rien à déposer ; les autres éléments, si.
                    try { file = await ExtractedItems.ExtractAsync(item, path, password).ConfigureAwait(false); }
                    catch (EngineException e) when (e.Failure == EngineFailure.NotExtracted) { continue; }
                    files.Add(item.IsFolder ? await StorageFolder.GetFolderFromPathAsync(file) : await StorageFile.GetFileFromPathAsync(file));
                }
                if (files.Count > 0) request.SetData(files);
            }
            catch (EngineException) { }
            finally { deferral.Complete(); }
        });
    }

    private void OnDragCompleted(ListViewBase sender, DragItemsCompletedEventArgs e) => IsDragging = false;

    // ---- Aperçu

    private void OnTogglePreview(object sender, RoutedEventArgs e)
    {
        app.Preferences.ShowPreview = PreviewToggle.IsChecked == true;
        app.Preferences.Save();
        ShowPreviewPane();
        ShowSelection();
    }

    private void ShowPreviewPane()
    {
        // Une fenêtre étroite garde la liste lisible.
        var visible = app.Preferences.ShowPreview && (ActualWidth == 0 || ActualWidth >= 760);
        PreviewBorder.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
        PreviewColumn.Width = new(visible ? Math.Clamp(ActualWidth * 0.3, 260, 460) : 0);
    }

    private void OnSelection(object sender, SelectionChangedEventArgs e) => ShowSelection();

    private void ShowSelection()
    {
        if (!app.Preferences.ShowPreview) return;
        previewRequest++;
        Details.Children.Clear();
        if (Single is not { } item)
        {
            var count = List.SelectedItems.Count;
            Preview.Content = count > 1
                ? Message($"{count} éléments sélectionnés", "Les faire glisser vers l’Explorateur pour les extraire.")
                : Message("Aucune sélection", "Choisir un fichier pour le voir ici.");
            return;
        }
        ShowDetails(item);
        // Dans une archive solide, il faut décoder tout ce qui précède.
        var cost = Archive.Listing.Solid ? Math.Max(item.Size ?? 0, Archive.Listing.ArchiveSize) : item.Size ?? Archive.Listing.ArchiveSize;
        if (item.IsFolder || item.IsLink) Preview.Content = Placeholder(item);
        else if (item.Encrypted && Archive.Password is null) Preview.Content = Placeholder(item, Action("Déverrouiller", () => Journal.Watch(app.UnlockAsync(Archive))));
        else if (cost > AutomaticLimit) Preview.Content = Placeholder(item, Action("Charger l’aperçu", () => Journal.Watch(LoadPreviewAsync(item))));
        else Journal.Watch(LoadPreviewAsync(item));
    }

    private async Task LoadPreviewAsync(ArchiveItem item)
    {
        var request = ++previewRequest;
        // Laisse passer une rafale de flèches au clavier avant de travailler.
        await Task.Delay(120);
        if (request != previewRequest) return;
        Preview.Content = new ProgressRing { Width = 24, Height = 24 };
        UIElement content;
        try
        {
            content = await RararEngine.PreviewAsync(Archive.Path, item.Id, Archive.Password) switch
            {
                TextPreview t => TextView(t),
                ImagePreview i => await ImageViewAsync(i) ?? Placeholder(item, Action("Ouvrir", () => OpenItem(item))),
                _ => Placeholder(item, Action("Ouvrir", () => OpenItem(item))),
            };
        }
        catch (EngineException e) { content = Placeholder(item, new TextBlock { Text = e.Failure.Description, TextWrapping = TextWrapping.Wrap, TextAlignment = TextAlignment.Center }); }
        if (request == previewRequest) Preview.Content = content;
    }

    private static UIElement TextView(TextPreview preview)
    {
        // Assez pour juger d'un fichier ; au-delà, WinUI peinerait à mettre le texte en page.
        const int limit = 60_000;
        var text = preview.Text.Length > limit ? preview.Text[..limit] : preview.Text;
        var block = new TextBlock
        {
            Text = preview.Truncated || preview.Text.Length > limit ? text + "\n…" : text,
            FontFamily = new FontFamily("Cascadia Mono, Consolas"), FontSize = 12, IsTextSelectionEnabled = true, TextWrapping = TextWrapping.Wrap,
        };
        return new ScrollViewer { Content = block, Padding = new(0, 0, 12, 0) };
    }

    private static async Task<UIElement?> ImageViewAsync(ImagePreview preview)
    {
        try
        {
            using var stream = new InMemoryRandomAccessStream();
            using (var writer = new DataWriter(stream))
            {
                writer.WriteBytes(preview.Data);
                await writer.StoreAsync();
                writer.DetachStream();
            }
            stream.Seek(0);
            ImageSource source;
            if (preview.Mime == "image/svg+xml")
            {
                var svg = new SvgImageSource();
                if (await svg.SetSourceAsync(stream) != SvgImageSourceLoadStatus.Success) return null;
                source = svg;
            }
            else
            {
                var bitmap = new BitmapImage { DecodePixelWidth = 900, DecodePixelType = DecodePixelType.Logical };
                await bitmap.SetSourceAsync(stream);
                source = bitmap;
            }
            return new Viewbox { Child = new Image { Source = source }, StretchDirection = StretchDirection.DownOnly };
        }
        // Image abîmée, ou format que Windows ne sait pas lire.
        catch (Exception e) when (e is System.Runtime.InteropServices.COMException or ArgumentException) { return null; }
    }

    private static StackPanel Column(double spacing) => new() { Spacing = spacing, VerticalAlignment = VerticalAlignment.Center, HorizontalAlignment = HorizontalAlignment.Center };

    private static StackPanel Message(string title, string text)
    {
        var panel = Column(6);
        panel.Children.Add(new TextBlock { Text = title, Style = Ui.Style("BodyStrongTextBlockStyle"), TextAlignment = TextAlignment.Center });
        panel.Children.Add(new TextBlock { Text = text, Style = Ui.Style("Hint"), TextAlignment = TextAlignment.Center });
        return panel;
    }

    private static StackPanel Placeholder(ArchiveItem item, FrameworkElement? extra = null)
    {
        var panel = Column(16);
        panel.Children.Add(new Image { Source = FileIcons.Of(item), Width = 48, Height = 48 });
        if (extra is not null) { extra.HorizontalAlignment = HorizontalAlignment.Center; panel.Children.Add(extra); }
        return panel;
    }

    private static Button Action(string text, Action action)
    {
        var button = new Button { Content = text };
        button.Click += (_, _) => action();
        return button;
    }

    private void ShowDetails(ArchiveItem item)
    {
        Details.Children.Add(new TextBlock { Text = item.Name, Style = Ui.Style("BodyStrongTextBlockStyle"), MaxLines = 3, TextTrimming = TextTrimming.CharacterEllipsis, IsTextSelectionEnabled = true });
        var grid = new Grid { ColumnSpacing = 12, RowSpacing = 4 };
        grid.ColumnDefinitions.Add(new() { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new());
        void Row(string label, string? value)
        {
            if (string.IsNullOrEmpty(value)) return;
            grid.RowDefinitions.Add(new() { Height = GridLength.Auto });
            foreach (var (text, column, style) in new[] { (label, 0, "Hint"), (value, 1, "CaptionTextBlockStyle") })
            {
                var block = new TextBlock { Text = text, Style = Ui.Style(style), TextWrapping = TextWrapping.Wrap };
                Grid.SetRow(block, grid.RowDefinitions.Count - 1);
                Grid.SetColumn(block, column);
                grid.Children.Add(block);
            }
        }
        Row("Type", item.IsLink ? "Lien" : FileIcons.TypeOf(item));
        if (item.IsFolder) Row("Contenu", Phrase.Count(Archive.Tree.ContentsOf(item.Id).Count, "élément", "éléments"));
        Row("Taille", item.Size?.AsFileSize());
        Row("Compressé", item.PackedSize?.AsFileSize());
        Row("Modifié", item.Modified?.ToLocalTime().ToString("f", CultureInfo.CurrentCulture));
        Details.Children.Add(grid);
    }
}
