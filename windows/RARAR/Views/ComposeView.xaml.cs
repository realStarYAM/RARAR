using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Rarar.Engine;
using Rarar.Models;
using Rarar.Support;
using Windows.System;

namespace Rarar.Views;

public sealed partial class ComposeView : UserControl
{
    private readonly AppModel app;

    public ComposeView(AppModel app, ComposeModel compose)
    {
        (this.app, Compose) = (app, compose);
        InitializeComponent();
        Format.SelectedIndex = compose.Format == ArchiveFormat.SevenZ ? 1 : 0;
        Level.SelectedIndex = (int)compose.Level;
    }

    public ComposeModel Compose { get; }

    private Visibility IsEmpty(int count) => count == 0 ? Visibility.Visible : Visibility.Collapsed;
    private string FolderName(string path) => Path.GetFileName(path) is { Length: > 0 } name ? name : path;

    private void OnFormat(object sender, SelectionChangedEventArgs e) => Compose.Format = Format.SelectedIndex == 1 ? ArchiveFormat.SevenZ : ArchiveFormat.Zip;
    private void OnLevel(object sender, SelectionChangedEventArgs e) => Compose.Level = (CompressionLevel)Level.SelectedIndex;
    private void OnPassword(object sender, RoutedEventArgs e) => Compose.Password = PasswordInput.Password;
    private void OnConfirmation(object sender, RoutedEventArgs e) => Compose.Confirmation = ConfirmationInput.Password;
    private void OnFiles(object sender, RoutedEventArgs e) => Journal.Watch(app.ChooseFilesAsync());
    private void OnFolder(object sender, RoutedEventArgs e) => Journal.Watch(app.ChooseFolderAsync());
    private void OnCreate(object sender, RoutedEventArgs e) => Journal.Watch(app.CreateAsync(Compose));
    private void OnRemove(object sender, RoutedEventArgs e) { if (Ui.Item<ComposeInput>(sender) is { } input) Compose.Remove(input); }

    private async void OnDestination(object sender, RoutedEventArgs e)
    {
        if (await app.PickDestinationAsync() is { } folder) Compose.Folder = folder;
    }

    private void OnListKey(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Delete) return;
        foreach (var input in List.SelectedItems.Cast<ComposeInput>().ToList()) Compose.Remove(input);
    }
}
