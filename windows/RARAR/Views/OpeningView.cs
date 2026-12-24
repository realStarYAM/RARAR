using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Rarar.Views;

public sealed partial class OpeningView : UserControl
{
    public OpeningView(string name)
    {
        var panel = new StackPanel { Spacing = 14, HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center };
        panel.Children.Add(new ProgressRing());
        panel.Children.Add(new TextBlock { Text = $"Ouverture de {name}…" });
        Content = panel;
    }
}
