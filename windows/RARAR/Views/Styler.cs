using System.Globalization;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Rarar.Engine;
using Windows.Foundation;
using Windows.UI;
using WinRT;

namespace Rarar.Views;

/// <summary>
/// Habille WinUI avec un style du moteur. Les teintes changent sur les pinceaux de WinUI eux-mêmes, donc partout à la
/// fois ; les dégradés, les reliefs et les arrondis sont des ressources ajoutées par-dessus. Le dictionnaire du
/// contraste élevé n'est jamais touché : il reste celui de Windows.
/// </summary>
internal static class Styler
{
    private static readonly Dictionary<SolidColorBrush, Color> solids = [];
    private static readonly Dictionary<AcrylicBrush, (Color Tint, Color Fallback, double Opacity, double? Luminosity)> acrylics = [];
    private static ResourceDictionary? added;

    /// <summary>Le style affiché. Aucun : l'apparence normale de Windows.</summary>
    public static AppStyle? Current { get; private set; }
    public static bool Effects { get; private set; } = true;
    public static bool Animated => Current is null || (Effects && Current.Motion > 0);
    /// <summary>Jamais nulle : la carte graphique refuse une animation sans durée, et WinUI s'arrête.</summary>
    public static TimeSpan Motion(double usual) => TimeSpan.FromMilliseconds(Animated ? Current?.Motion ?? usual : 1);

    public static Color Rgb(string color, double alpha = 1)
    {
        var n = uint.Parse(color.AsSpan(1), NumberStyles.HexNumber, CultureInfo.InvariantCulture);
        return Color.FromArgb((byte)Math.Round(alpha * 255), (byte)(n >> 16), (byte)(n >> 8), (byte)n);
    }

    private static Color Mix(Color a, Color b, double part)
    {
        byte Of(byte x, byte y) => (byte)Math.Round(x + (y - x) * part);
        return Color.FromArgb(255, Of(a.R, b.R), Of(a.G, b.G), Of(a.B, b.B));
    }

    public static LinearGradientBrush Gradient(Point end, params (Color Color, double Offset)[] stops)
    {
        var brush = new LinearGradientBrush { StartPoint = new(0, 0), EndPoint = end };
        foreach (var (color, offset) in stops) brush.GradientStops.Add(new() { Color = color, Offset = offset });
        return brush;
    }

    public static void Apply(AppStyle? style, bool effects)
    {
        (Current, Effects) = (style, effects);
        foreach (var (brush, color) in solids) brush.Color = color;
        foreach (var (brush, old) in acrylics)
            (brush.TintColor, brush.FallbackColor, brush.TintOpacity, brush.TintLuminosityOpacity) = (old.Tint, old.Fallback, old.Opacity, old.Luminosity);
        var merged = Application.Current.Resources.MergedDictionaries;
        if (added is not null) merged.Remove(added);
        added = null;
        if (style is null) return;
        Paint(style);
        merged.Add(added = Shapes(style));
    }

    private static void Paint(AppStyle s)
    {
        Color surface = Rgb(s.Surface), accent = Rgb(s.Accent), second = Rgb(s.Secondary), border = Rgb(s.Border);
        var card = Rgb(s.Surface, Effects ? s.CardOpacity / 100.0 : 1);
        var accent2 = Away(s);
        Color Fill(double part) => s.Controls switch
        {
            StyleControls.Tonal => Mix(surface, accent, part + 0.08),
            StyleControls.Neon => Rgb(s.Accent, part),
            _ => Rgb(s.Text, part),
        };
        Set(s.Dark, new()
        {
            ["TextFillColorSecondaryBrush"] = second, ["TextFillColorTertiaryBrush"] = second,
            ["TextFillColorDisabledBrush"] = Rgb(s.Text, 0.42),
            ["AccentTextFillColorPrimaryBrush"] = Rgb(s.Link), ["AccentTextFillColorSecondaryBrush"] = Rgb(s.Link), ["AccentTextFillColorTertiaryBrush"] = Rgb(s.Link),
            ["TextOnAccentFillColorPrimaryBrush"] = Rgb(s.OnAccent), ["TextOnAccentFillColorSecondaryBrush"] = Rgb(s.OnAccent), ["TextOnAccentFillColorSelectedTextBrush"] = Rgb(s.OnAccent),
            ["ControlFillColorDefaultBrush"] = Fill(0.08), ["ControlFillColorSecondaryBrush"] = Fill(0.14), ["ControlFillColorTertiaryBrush"] = Fill(0.19),
            ["ControlFillColorDisabledBrush"] = Rgb(s.Text, 0.05), ["ControlFillColorInputActiveBrush"] = surface,
            ["ControlStrongFillColorDefaultBrush"] = second, ["ControlStrongStrokeColorDefaultBrush"] = second,
            ["SubtleFillColorSecondaryBrush"] = Rgb(s.Text, 0.10), ["SubtleFillColorTertiaryBrush"] = Rgb(s.Text, 0.07),
            ["AccentFillColorDefaultBrush"] = accent, ["AccentFillColorSecondaryBrush"] = Mix(accent, accent2, 0.5), ["AccentFillColorTertiaryBrush"] = accent2,
            ["AccentFillColorSelectedTextBackgroundBrush"] = accent, ["SystemFillColorAttentionBrush"] = accent,
            ["CardBackgroundFillColorDefaultBrush"] = card, ["CardBackgroundFillColorSecondaryBrush"] = card, ["LayerFillColorDefaultBrush"] = card,
            ["CardStrokeColorDefaultBrush"] = border, ["CardStrokeColorDefaultSolidBrush"] = border, ["ControlStrokeColorDefaultBrush"] = border, ["ControlStrokeColorSecondaryBrush"] = border,
            ["SurfaceStrokeColorDefaultBrush"] = border, ["SurfaceStrokeColorFlyoutBrush"] = border, ["DividerStrokeColorDefaultBrush"] = Rgb(s.Text, 0.12),
            ["SolidBackgroundFillColorBaseBrush"] = Rgb(s.Background[1]), ["SolidBackgroundFillColorSecondaryBrush"] = Rgb(s.Background[1]),
            ["SolidBackgroundFillColorTertiaryBrush"] = surface, ["SolidBackgroundFillColorQuarternaryBrush"] = surface,
            ["FocusStrokeColorOuterBrush"] = Rgb(s.Text), ["FocusStrokeColorInnerBrush"] = surface,
        }, surface);
    }

    [DynamicWindowsRuntimeCast(typeof(ResourceDictionary))]
    [DynamicWindowsRuntimeCast(typeof(SolidColorBrush))]
    [DynamicWindowsRuntimeCast(typeof(AcrylicBrush))]
    private static void Set(bool dark, Dictionary<string, Color> colors, Color surface)
    {
        foreach (var controls in Application.Current.Resources.MergedDictionaries)
        {
            if (!controls.ThemeDictionaries.TryGetValue(dark ? "Default" : "Light", out var found) || found is not ResourceDictionary own) continue;
            foreach (var (key, color) in colors)
            {
                if (!own.TryGetValue(key, out var value) || value is not SolidColorBrush brush) continue;
                solids.TryAdd(brush, brush.Color);
                brush.Color = color;
            }
            foreach (var key in new[] { "AcrylicInAppFillColorDefaultBrush", "AcrylicBackgroundFillColorDefaultBrush" })
            {
                if (!own.TryGetValue(key, out var value) || value is not AcrylicBrush brush) continue;
                acrylics.TryAdd(brush, (brush.TintColor, brush.FallbackColor, brush.TintOpacity, brush.TintLuminosityOpacity));
                (brush.TintColor, brush.FallbackColor, brush.TintOpacity, brush.TintLuminosityOpacity) = (surface, surface, 0.8, 0.9);
            }
        }
    }

    /// <summary>
    /// Les noms sous lesquels nos écrans utilisent le pinceau du texte principal. Lui seul est remplacé et non repeint :
    /// c'est le pinceau par défaut de tous les textes, et WinUI s'arrête net (0xC000027B) quand sa couleur change.
    /// La liste vient de generic.xaml. La parcourir à l'exécution remplirait la table claire avec les couleurs sombres.
    /// </summary>
    private static readonly string[] textKeys = """
        TextFillColorPrimaryBrush AppBarButtonForeground AppBarButtonForegroundPointerOver AppBarButtonForegroundSubMenuOpened
        AppBarToggleButtonCheckGlyphForeground AppBarToggleButtonCheckGlyphForegroundPointerOver AppBarToggleButtonForeground
        AppBarToggleButtonForegroundPointerOver AppBarToggleButtonOverflowLabelForegroundCheckedPointerOver
        AppBarToggleButtonOverflowLabelForegroundPointerOver BreadcrumbBarCurrentFocusForegroundBrush BreadcrumbBarCurrentNormalForegroundBrush
        BreadcrumbBarEllipsisDropDownItemForegroundPointerOver BreadcrumbBarEllipsisDropDownItemForegroundPressed BreadcrumbBarFocusForegroundBrush
        BreadcrumbBarForegroundBrush BreadcrumbBarNormalForegroundBrush ButtonForeground ButtonForegroundPointerOver CheckBoxForegroundChecked
        CheckBoxForegroundCheckedPointerOver CheckBoxForegroundCheckedPressed CheckBoxForegroundIndeterminate
        CheckBoxForegroundIndeterminatePointerOver CheckBoxForegroundIndeterminatePressed CheckBoxForegroundUnchecked
        CheckBoxForegroundUncheckedPointerOver CheckBoxForegroundUncheckedPressed ComboBoxDropDownForeground ComboBoxForeground
        ComboBoxForegroundFocused ComboBoxForegroundFocusedPressed ComboBoxForegroundPointerOver ComboBoxHeaderForeground ComboBoxItemForeground
        ComboBoxItemForegroundPointerOver ComboBoxItemForegroundSelected ComboBoxItemForegroundSelectedPointerOver
        ComboBoxItemForegroundSelectedUnfocused CommandBarFlyoutAppBarButtonForeground CommandBarFlyoutAppBarButtonForegroundPointerOver
        CommandBarFlyoutForeground CommandBarForeground ContentDialogForeground DefaultTextForegroundThemeBrush GridViewItemFocusSecondaryBorderBrush
        GridViewItemForeground GridViewItemForegroundSelected ListViewItemFocusSecondaryBorderBrush ListViewItemForeground
        ListViewItemForegroundPointerOver ListViewItemForegroundPressed ListViewItemForegroundSelected ListViewItemForegroundSelectedPointerOver
        ListViewItemForegroundSelectedPressed MenuFlyoutItemForeground MenuFlyoutItemForegroundPointerOver MenuFlyoutItemForegroundPressed
        MenuFlyoutSubItemForeground MenuFlyoutSubItemForegroundPointerOver MenuFlyoutSubItemForegroundPressed MenuFlyoutSubItemForegroundSubMenuOpened
        RadioButtonForeground RadioButtonForegroundPointerOver RadioButtonForegroundPressed ScrollButtonForeground SplitButtonForeground
        SplitButtonForegroundPointerOver SubtleButtonForeground SubtleButtonForegroundPointerOver TextControlForeground TextControlForegroundFocused
        TextControlForegroundPointerOver TitleBarBackButtonForeground TitleBarBackButtonForegroundPointerOver TitleBarForegroundBrush
        TitleBarPaneToggleButtonForeground TitleBarPaneToggleButtonForegroundPointerOver ToggleButtonForeground ToggleButtonForegroundIndeterminate
        ToggleButtonForegroundIndeterminatePointerOver ToggleButtonForegroundPointerOver ToggleSwitchContentForeground ToggleSwitchHeaderForeground
        ToolTipForeground ToolTipForegroundBrush
        """.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);

    /// <summary>L'accent, éloigné de la couleur du texte posé dessus : un dégradé ne peut que mieux se lire.</summary>
    private static Color Away(AppStyle s) => Mix(Rgb(s.Accent), s.OnAccent == "#FFFFFF" ? Colors.Black : Colors.White, 0.22);

    private static ResourceDictionary Shapes(AppStyle s)
    {
        Color accent = Rgb(s.Accent), accent2 = Away(s), surface = Rgb(s.Surface), back = Rgb(s.Background[1]), border = Rgb(s.Border);
        var own = new ResourceDictionary
        {
            ["ControlCornerRadius"] = new CornerRadius(Math.Min(s.ControlRadius, (byte)16)),
            ["OverlayCornerRadius"] = new CornerRadius(s.Radius),
            ["MenuFlyoutPresenterBackground"] = new SolidColorBrush(surface),
            ["SignatureTrack"] = new SolidColorBrush(Rgb(s.Text, 0.16)),
            ["SignatureStart"] = Rgb(s.Signature[0]),
            ["SignatureEnd"] = Rgb(s.Signature[1]),
        };
        // Chaque clé n'est écrite qu'une fois : en remplacer une arrête WinUI (0xC000027B).
        Point down = new(0, 1);
        void Buttons(string part, Brush brush) { foreach (var kind in new[] { "Button", "SplitButton" }) own[kind + part] = brush; }
        void Borders(Brush normal, Brush over, Brush accented, Brush? pressed = null)
        {
            Buttons("BorderBrush", normal); Buttons("BorderBrushPointerOver", over); Buttons("BorderBrushPressed", pressed ?? over);
            own["AccentButtonBorderBrush"] = own["AccentButtonBorderBrushPointerOver"] = own["AccentButtonBorderBrushPressed"] = accented;
        }
        switch (s.Controls)
        {
            case StyleControls.Fluent: break; // Les boutons de Windows 11 le sont déjà.
            case StyleControls.Flat or StyleControls.Tonal:
                var none = new SolidColorBrush(Colors.Transparent);
                Borders(none, none, none);
                break;
            case StyleControls.Neon:
                Borders(new SolidColorBrush(Rgb(s.Accent, 0.75)), new SolidColorBrush(accent), new SolidColorBrush(accent2));
                foreach (var state in new[] { "", "PointerOver", "Pressed" }) Buttons("Foreground" + state, new SolidColorBrush(Rgb(s.Link)));
                break;
            case StyleControls.Glass:
                var light = s.Dark ? 0.20 : 0.75;
                // Sur un style clair, un voile sombre salirait le blanc au milieu du dégradé.
                Color Veil(double part) => s.Dark ? Rgb(s.Text, part) : Mix(surface, Rgb(s.Text), part);
                Buttons("Background", Gradient(down, (Rgb("#FFFFFF", light), 0), (Veil(0.07), 0.55), (Veil(0.10), 1)));
                Buttons("BackgroundPointerOver", Gradient(down, (Rgb("#FFFFFF", light), 0), (Veil(0.13), 0.55), (Veil(0.16), 1)));
                var edge = Gradient(down, (Rgb("#FFFFFF", s.Dark ? 0.45 : 0.95), 0), (Rgb(s.Border, 0.5), 1));
                Borders(edge, edge, Gradient(down, (Rgb("#FFFFFF", 0.65), 0), (Rgb("#FFFFFF", 0.12), 1)));
                own["AccentButtonBackground"] = Gradient(down, (accent, 0), (accent2, 1));
                break;
            case StyleControls.Gloss:
                Buttons("Background", Gradient(down, (surface, 0), (Mix(surface, back, 0.45), 0.49), (Mix(surface, back, 0.9), 0.5), (surface, 1)));
                Borders(new SolidColorBrush(border), new SolidColorBrush(accent), new SolidColorBrush(accent2));
                own["AccentButtonBackground"] = Gradient(down, (accent, 0), (Mix(accent, accent2, 0.35), 0.49), (accent2, 0.5), (accent, 1));
                break;
            case StyleControls.Bevel:
                Brush Relief(Color from, Color to) => Gradient(down, (from, 0), (from, 0.5), (to, 0.5), (to, 1));
                Color grey = Rgb("#C0C0C0"), dark = Rgb("#404040");
                Buttons("Background", new SolidColorBrush(grey)); Buttons("BackgroundPointerOver", new SolidColorBrush(Rgb("#CCCCCC"))); Buttons("BackgroundPressed", new SolidColorBrush(grey));
                Borders(Relief(Colors.White, dark), Relief(Colors.White, dark), Relief(Colors.White, dark), pressed: Relief(dark, Colors.White));
                own["ButtonBorderThemeThickness"] = new Thickness(2);
                break;
        }
        var text = new SolidColorBrush(Rgb(s.Text));
        foreach (var key in textKeys) if (!own.ContainsKey(key)) own[key] = text;
        // Le contraste élevé n'y figure pas : Windows y garde ses propres couleurs.
        var all = new ResourceDictionary();
        all.ThemeDictionaries[s.Dark ? "Dark" : "Light"] = own;
        return all;
    }

    /// <summary>Le fond de la fenêtre : un dégradé posé sur la matière, et deux lueurs fixes qui se voient à travers les cartes.</summary>
    public static void PaintBackground(Panel panel)
    {
        panel.Children.Clear();
        panel.Background = null;
        if (Current is not { } s) return;
        var alpha = Effects ? s.Opacity / 100.0 : 1;
        panel.Background = Gradient(new(1, 1), (Rgb(s.Background[0], alpha), 0), (Rgb(s.Background[1], alpha), 0.5), (Rgb(s.Background[2], alpha), 1));
        if (!Effects || s.Background[0] == s.Background[1]) return;
        foreach (var (color, x, y) in new[] { (s.Signature[0], 0.12, 0.08), (s.Signature[1], 0.90, 0.94) })
        {
            var glow = new RadialGradientBrush { Center = new(x, y), GradientOrigin = new(x, y), RadiusX = 0.42, RadiusY = 0.55 };
            glow.GradientStops.Add(new() { Color = Rgb(color, 0.20), Offset = 0 });
            glow.GradientStops.Add(new() { Color = Rgb(color, 0), Offset = 1 });
            panel.Children.Add(new Border { Background = glow });
        }
    }

    /// <summary>L'ombre ou la lueur d'une carte, dessinée par la carte graphique derrière elle.</summary>
    public static void CastShadow(FrameworkElement place, FrameworkElement card)
    {
        if (Current is not { } s || !Effects || s.Shadow == StyleShadow.None) return;
        var compositor = Microsoft.UI.Xaml.Hosting.ElementCompositionPreview.GetElementVisual(place).Compositor;
        var shadow = compositor.CreateDropShadow();
        (shadow.Color, shadow.Opacity, shadow.BlurRadius, shadow.Offset) = s.Shadow switch
        {
            StyleShadow.Glow => (Rgb(s.Accent), 0.35f, 26f, default),
            StyleShadow.Deep => (Colors.Black, 0.24f, 36f, new System.Numerics.Vector3(0, 12, 0)),
            _ => (Colors.Black, 0.13f, 14f, new System.Numerics.Vector3(0, 3, 0)),
        };
        var visual = compositor.CreateSpriteVisual();
        visual.Shadow = shadow;
        Microsoft.UI.Xaml.Hosting.ElementCompositionPreview.SetElementChildVisual(place, visual);
        void Resize() => visual.Size = card.ActualSize;
        card.SizeChanged += (_, _) => Resize();
        Resize();
    }

    /// <summary>Une petite fenêtre dessinée avec le style, pour le choisir d'un coup d'œil.</summary>
    public static FrameworkElement Preview(AppStyle s)
    {
        static Border Bar(Brush brush, double width, double height, double radius, double top, double left = 10) => new()
        {
            Background = brush, Width = width, Height = height, CornerRadius = new(Math.Min(radius, height / 2)), Margin = new(left, top, 0, 0),
            HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top,
        };
        var inside = new Grid();
        inside.Children.Add(Bar(new SolidColorBrush(Rgb(s.Text)), 56, 4, 2, 9));
        inside.Children.Add(Bar(new SolidColorBrush(Rgb(s.Secondary)), 40, 4, 2, 18));
        inside.Children.Add(Bar(new SolidColorBrush(Rgb(s.Accent)), 32, 11, s.ControlRadius / 2.0, 30));
        inside.Children.Add(Bar(Gradient(new(1, 0), (Rgb(s.Signature[0]), 0), (Rgb(s.Signature[1]), 1)), 32, 4, 2, 34, 50));
        return new Border
        {
            Width = 120, Height = 72, CornerRadius = new(Math.Max(2, s.Radius / 2.0)), BorderThickness = new(1), BorderBrush = new SolidColorBrush(Rgb(s.Border)),
            Background = Gradient(new(1, 1), (Rgb(s.Background[0]), 0), (Rgb(s.Background[1]), 0.5), (Rgb(s.Background[2]), 1)),
            Child = new Border
            {
                Width = 92, Height = 50, CornerRadius = new(s.Radius / 2.0), BorderThickness = new(1), BorderBrush = new SolidColorBrush(Rgb(s.Border)),
                Background = new SolidColorBrush(Rgb(s.Surface, s.CardOpacity / 100.0)), Child = inside,
            },
        };
    }
}
