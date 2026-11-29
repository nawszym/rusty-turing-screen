using System.Collections.Generic;
using System.ComponentModel;

namespace RustyTuringScreen.Localization;

/// <summary>Texts of one language. XAML binds with <c>{Binding Strings[Key]}</c>.</summary>
public sealed class StringCatalog : INotifyPropertyChanged
{
    private readonly Dictionary<string, string> _strings;

    public StringCatalog(string code, string displayName, Dictionary<string, string> strings)
    {
        Code = code;
        DisplayName = displayName;
        _strings = strings;
    }

    public string Code { get; }
    public string DisplayName { get; }

    internal StringCatalog? Fallback { get; set; }

    public string this[string key]
    {
        get
        {
            if (_strings.TryGetValue(key, out var value)) return value;
            if (Fallback is not null && !ReferenceEquals(Fallback, this)) return Fallback[key];
            return key;
        }
    }

    public event PropertyChangedEventHandler? PropertyChanged;

    public void Refresh() => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs("Item[]"));
}
