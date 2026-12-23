using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Media;
using WinRT;

namespace Rarar.Views;

/// <summary>
/// Conversions depuis les objets de Windows. Une fois l'app compilée en natif, chaque type attendu doit
/// être déclaré : elles sont donc réunies ici.
/// </summary>
internal static class Ui
{
    [DynamicWindowsRuntimeCast(typeof(Style))]
    public static Style Style(string key) => (Style)Application.Current.Resources[key];

    [DynamicWindowsRuntimeCast(typeof(Brush))]
    public static Brush Brush(string key) => (Brush)Application.Current.Resources[key];

    [DynamicWindowsRuntimeCast(typeof(DataTemplate))]
    public static DataTemplate Template(ResourceDictionary resources, string key) => (DataTemplate)resources[key];

    /// <summary>L'élément de liste auquel appartient un contrôle.</summary>
    [DynamicWindowsRuntimeCast(typeof(FrameworkElement))]
    public static T? Item<T>(object source) where T : class => (source as FrameworkElement)?.DataContext as T;

    [DynamicWindowsRuntimeCast(typeof(FrameworkElement))]
    public static string Tag(object source) => (source as FrameworkElement)?.Tag as string ?? "";
}
