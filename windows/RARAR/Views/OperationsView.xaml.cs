using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Rarar.Engine;
using Rarar.Models;

namespace Rarar.Views;

/// <summary>Travaux en cours et terminés, posés en bas de la fenêtre.</summary>
public sealed partial class OperationsView : UserControl
{
    private AppModel? model;

    public OperationsView() => InitializeComponent();

    public AppModel? Model
    {
        set
        {
            model = value;
            List.ItemsSource = value!.Operations;
            value.Operations.CollectionChanged += (_, _) =>
                Visibility = value.Operations.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        }
    }

    /// <summary>L'arrivée et le départ des travaux, animés sauf si le style s'en passe.</summary>
    public void Animate(bool animated) => List.ItemContainerTransitions = animated
        ? [new Microsoft.UI.Xaml.Media.Animation.AddDeleteThemeTransition(), new Microsoft.UI.Xaml.Media.Animation.RepositionThemeTransition()] : [];

    public static Brush Tint(JobState state) => Ui.Brush(state switch
    {
        JobState.Finished => "SystemFillColorSuccessBrush",
        JobState.Failed => "SystemFillColorCautionBrush",
        _ => "AccentTextFillColorPrimaryBrush",
    });

    private static Operation Of(object sender) => Ui.Item<Operation>(sender)!;

    private void OnPause(object sender, RoutedEventArgs e) => Of(sender).TogglePause();
    private void OnCancel(object sender, RoutedEventArgs e) => Of(sender).Cancel();
    private void OnReveal(object sender, RoutedEventArgs e) => AppModel.Reveal(Of(sender));
    private void OnDismiss(object sender, RoutedEventArgs e) => model?.Dismiss(Of(sender));
}
