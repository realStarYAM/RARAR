using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Rarar.Models;

namespace Rarar.Views;

/// <summary>
/// La signature de RARAR : une compression avance des deux bords vers le centre, comme les flèches du
/// logo ; une extraction s'ouvre du centre vers les bords.
/// </summary>
public sealed partial class SignatureProgress : UserControl
{
    public static readonly DependencyProperty ValueProperty =
        DependencyProperty.Register(nameof(Value), typeof(double), typeof(SignatureProgress), new(-1.0, (d, _) => ((SignatureProgress)d).Update()));
    public static readonly DependencyProperty IsPausedProperty =
        DependencyProperty.Register(nameof(IsPaused), typeof(bool), typeof(SignatureProgress), new(false, (d, _) => ((SignatureProgress)d).Update()));

    private OperationKind kind;

    public SignatureProgress()
    {
        InitializeComponent();
        Update();
    }

    /// <summary>Entre 0 et 1, négatif si le total est inconnu.</summary>
    public double Value { get => (double)GetValue(ValueProperty); set => SetValue(ValueProperty, value); }
    public bool IsPaused { get => (bool)GetValue(IsPausedProperty); set => SetValue(IsPausedProperty, value); }
    public OperationKind Kind { get => kind; set { kind = value; Update(); } }

    private void OnSizeChanged(object sender, SizeChangedEventArgs e) => Update();

    private void Update()
    {
        var known = Value >= 0;
        Track.Visibility = known ? Visibility.Visible : Visibility.Collapsed;
        Unknown.Visibility = known ? Visibility.Collapsed : Visibility.Visible;
        Unknown.IsIndeterminate = !known && !IsPaused;
        Track.Opacity = IsPaused ? 0.45 : 1;
        var full = Track.ActualWidth * Math.Clamp(Value, 0, 1);
        switch (kind)
        {
            case OperationKind.Create:
                (Left.HorizontalAlignment, Right.HorizontalAlignment) = (HorizontalAlignment.Left, HorizontalAlignment.Right);
                (Left.Margin, Right.Margin) = (default, default);
                (Left.Width, Right.Width) = (full / 2, full / 2);
                break;
            case OperationKind.Extract:
                // Deux moitiés qui partent du centre.
                (Left.HorizontalAlignment, Right.HorizontalAlignment) = (HorizontalAlignment.Right, HorizontalAlignment.Left);
                (Left.Margin, Right.Margin) = (new(0, 0, Track.ActualWidth / 2, 0), new(Track.ActualWidth / 2, 0, 0, 0));
                (Left.Width, Right.Width) = (full / 2, full / 2);
                break;
            default:
                Left.HorizontalAlignment = HorizontalAlignment.Left;
                (Left.Margin, Left.Width, Right.Width) = (default, full, 0);
                break;
        }
    }
}
