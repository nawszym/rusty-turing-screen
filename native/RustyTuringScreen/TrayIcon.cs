using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

namespace RustyTuringScreen;

/// <summary>
/// WinUI 3 has no notification icon control, so this is a small Win32 tray
/// helper with its own message-only window and menu loop.
/// </summary>
internal sealed class TrayIcon : IDisposable
{
    public const string ShowEventName = @"Local\RustyTuringScreenShow";

    private const int WM_APP = 0x8000;
    private const int WM_TRAY = WM_APP + 1;
    private const int WM_SHOW = WM_APP + 2;
    private const int WM_QUIT_APP = 0x0012;
    private const int WM_RBUTTONUP = 0x0205;
    private const int WM_LBUTTONDBLCLK = 0x0203;
    private const int WM_COMMAND = 0x0111;
    private const int WM_QUERYENDSESSION = 0x0011;
    private const int WM_ENDSESSION = 0x0016;
    private const uint NIM_ADD = 0;
    private const uint NIM_MODIFY = 1;
    private const uint NIM_DELETE = 2;
    private const uint NIF_MESSAGE = 1;
    private const uint NIF_ICON = 2;
    private const uint NIF_TIP = 4;
    private const uint TPM_RETURNCMD = 0x0100;
    private const uint TPM_RIGHTBUTTON = 0x0002;
    private const int ID_OPEN_HOME = 1;
    private const int ID_OPEN_EDITOR = 5;
    private const int ID_TOGGLE = 2;
    private const int ID_REFRESH = 3;
    private const int ID_QUIT = 4;
    private const int ID_BRIGHTNESS = 200;

    public Action? OnOpenHome { get; set; }
    public Action? OnOpenEditor { get; set; }
    public Action? OnToggle { get; set; }
    public Action? OnRefresh { get; set; }
    public Action? OnQuit { get; set; }
    public Action<int>? OnBrightness { get; set; }
    public Func<int>? GetBrightness { get; set; }
    public Action? OnQueryEndSession { get; set; }
    public Action<bool>? OnSessionEnd { get; set; }

    public string OpenHomeText { get; set; } = "Open app";
    public string OpenEditorText { get; set; } = "Open editor";
    public string ToggleText { get; set; } = "Pause live updates";
    public string RefreshText { get; set; } = "Refresh now";
    public string QuitText { get; set; } = "Quit";
    public string ProjectText { get; set; } = "Active project";
    public string ActiveProjectText { get; set; } = "*temp^";
    public string BrightnessText { get; set; } = "Brightness";
    public string BrightnessOffText { get; set; } = "Off";

    private readonly WindowProc _wndProc;
    private readonly ManualResetEventSlim _ready = new(false);
    private NOTIFYICONDATA _data;
    private IntPtr _hwnd;
    private Thread? _thread;
    private Thread? _showWaiter;
    private EventWaitHandle? _showEvent;
    private bool _disposed;

    public TrayIcon()
    {
        _wndProc = WndProc;
    }

    public void Start()
    {
        _thread = new Thread(StartCore)
        {
            IsBackground = true,
            Name = "RustyTuringTray",
        };
        _thread.SetApartmentState(ApartmentState.STA);
        _thread.Start();
        _ready.Wait(TimeSpan.FromSeconds(5));

        // Message-only windows do not receive HWND_BROADCAST, so a second
        // process asks the running instance to show itself through an event.
        try
        {
            _showEvent = new EventWaitHandle(false, EventResetMode.AutoReset, ShowEventName);
            _showWaiter = new Thread(() =>
            {
                while (!_disposed && _showEvent.WaitOne()) OnOpenHome?.Invoke();
            })
            {
                IsBackground = true,
                Name = "RustyTuringShowWaiter",
            };
            _showWaiter.Start();
        }
        catch
        {
            // A failed event means the tray still works, just without relay.
        }
    }

    private void StartCore()
    {
        var module = GetModuleHandle(null);
        var windowClass = new WNDCLASSEX
        {
            cbSize = (uint)Marshal.SizeOf(typeof(WNDCLASSEX)),
            lpfnWndProc = _wndProc,
            hInstance = module,
            lpszClassName = "RustyTuringTrayWindow",
        };
        RegisterClassEx(ref windowClass);
        // A hidden top-level window (not HWND_MESSAGE) is required to receive
        // WM_QUERYENDSESSION / WM_ENDSESSION broadcasts from Windows.
        _hwnd = CreateWindowEx(0, "RustyTuringTrayWindow", "Tray", 0x80000000,
            0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);

        var iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico");
        _data = new NOTIFYICONDATA
        {
            cbSize = (uint)Marshal.SizeOf(typeof(NOTIFYICONDATA)),
            hWnd = _hwnd,
            uID = 1,
            uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage = WM_TRAY,
            hIcon = File.Exists(iconPath)
                ? LoadImage(IntPtr.Zero, iconPath, 1, 0, 0, 0x10)
                : IntPtr.Zero,
            szTip = "Rusty Turing Screen",
        };
        Shell_NotifyIcon(NIM_ADD, ref _data);
        _ready.Set();

        var message = new MSG();
        while (GetMessage(out message, IntPtr.Zero, 0, 0) > 0)
        {
            TranslateMessage(ref message);
            DispatchMessage(ref message);
            if (message.message == WM_QUIT_APP) break;
        }
        Shell_NotifyIcon(NIM_DELETE, ref _data);
    }

    public void SetActiveProject(string text)
    {
        ActiveProjectText = string.IsNullOrWhiteSpace(text) ? "*temp^" : text;
    }

    public void SetTooltip(string text)
    {
        if (_hwnd == IntPtr.Zero) return;
        var tip = text.Length > 127 ? text[..127] : text;
        _data.szTip = tip;
        _data.uFlags = NIF_TIP;
        Shell_NotifyIcon(NIM_MODIFY, ref _data);
    }

    private IntPtr WndProc(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam)
    {
        switch (message)
        {
            case WM_TRAY:
                var notification = lParam.ToInt32();
                if (notification == WM_LBUTTONDBLCLK || notification == WM_APP)
                    OnOpenHome?.Invoke();
                else if (notification == WM_RBUTTONUP)
                    ShowMenu();
                break;
            case WM_SHOW:
                OnOpenHome?.Invoke();
                break;
            case WM_QUERYENDSESSION:
                OnQueryEndSession?.Invoke();
                return new IntPtr(1);
            case WM_ENDSESSION:
                OnSessionEnd?.Invoke(wParam != IntPtr.Zero);
                break;
            case WM_COMMAND:
                var id = wParam.ToInt32() & 0xFFFF;
                if (id == ID_OPEN_HOME) OnOpenHome?.Invoke();
                else if (id == ID_OPEN_EDITOR) OnOpenEditor?.Invoke();
                else if (id == ID_TOGGLE) OnToggle?.Invoke();
                else if (id == ID_REFRESH) OnRefresh?.Invoke();
                else if (id == ID_QUIT) OnQuit?.Invoke();
                else if (id >= ID_BRIGHTNESS && id < ID_BRIGHTNESS + 6)
                    OnBrightness?.Invoke(BrightnessValue(id - ID_BRIGHTNESS));
                break;
        }
        return DefWindowProc(hwnd, message, wParam, lParam);
    }

    private static int BrightnessValue(int index) => index switch
    {
        0 => 100,
        1 => 75,
        2 => 50,
        3 => 25,
        4 => 10,
        _ => -1,
    };

    private void ShowMenu()
    {
        var menu = CreatePopupMenu();
        if (menu == IntPtr.Zero) return;
        var submenus = new List<IntPtr>();
        AppendMenu(menu, 0, ID_OPEN_HOME, OpenHomeText);
        AppendMenu(menu, 0, ID_OPEN_EDITOR, OpenEditorText);
        AppendMenu(menu, 0, ID_TOGGLE, ToggleText);
        AppendMenu(menu, 0, ID_REFRESH, RefreshText);

        var brightnessMenu = CreatePopupMenu();
        submenus.Add(brightnessMenu);
        var current = GetBrightness?.Invoke() ?? 80;
        for (var index = 0; index < 6; index++)
        {
            var value = BrightnessValue(index);
            var flags = value == current ? 0x0008u : 0u;
            var label = value < 0 ? BrightnessOffText : $"{value}%";
            AppendMenu(brightnessMenu, flags, (uint)(ID_BRIGHTNESS + index), label);
        }
        AppendMenu(menu, 0x0010, (uint)brightnessMenu, BrightnessText);

        AppendMenu(menu, 0x0800, 0, "");
        // Flat, non-clickable header plus the active deployment name.
        AppendMenu(menu, 0x0003, 0, ProjectText);
        AppendMenu(menu, 0x0003, 0, ActiveProjectText);
        AppendMenu(menu, 0x0800, 0, "");
        AppendMenu(menu, 0, ID_QUIT, QuitText);

        if (GetCursorPos(out var point))
        {
            SetForegroundWindow(_hwnd);
            var selected = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.X, point.Y, _hwnd, IntPtr.Zero);
            if (selected != 0) PostMessage(_hwnd, WM_COMMAND, new IntPtr(selected), IntPtr.Zero);
        }
        PostMessage(_hwnd, 0x000F, IntPtr.Zero, IntPtr.Zero);
        foreach (var submenu in submenus) DestroyMenu(submenu);
        DestroyMenu(menu);
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        if (_showEvent is not null)
        {
            try { _showEvent.Set(); } catch { /* already signalled */ }
        }
        if (_hwnd != IntPtr.Zero) PostMessage(_hwnd, WM_QUIT_APP, IntPtr.Zero, IntPtr.Zero);
        _showWaiter?.Join(TimeSpan.FromSeconds(2));
        _thread?.Join(TimeSpan.FromSeconds(3));
        _showEvent?.Dispose();
    }

    private delegate IntPtr WindowProc(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct NOTIFYICONDATA
    {
        public uint cbSize;
        public IntPtr hWnd;
        public uint uID;
        public uint uFlags;
        public uint uCallbackMessage;
        public IntPtr hIcon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string szTip;
        public uint dwState;
        public uint dwStateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string szInfo;
        public uint uTimeoutOrVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string szInfoTitle;
        public uint dwInfoFlags;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WNDCLASSEX
    {
        public uint cbSize;
        public uint style;
        public WindowProc lpfnWndProc;
        public int cbClsExtra;
        public int cbWndExtra;
        public IntPtr hInstance;
        public IntPtr hIcon;
        public IntPtr hCursor;
        public IntPtr hbrBackground;
        public string lpszMenuName;
        public string lpszClassName;
        public IntPtr hIconSm;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MSG
    {
        public IntPtr hwnd;
        public uint message;
        public IntPtr wParam;
        public IntPtr lParam;
        public uint time;
        public int pt_x;
        public int pt_y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct POINT { public int X; public int Y; }

    [DllImport("shell32.dll", EntryPoint = "Shell_NotifyIconW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool Shell_NotifyIcon(uint action, ref NOTIFYICONDATA data);

    [DllImport("user32.dll", EntryPoint = "RegisterClassExW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern ushort RegisterClassEx(ref WNDCLASSEX windowClass);

    [DllImport("user32.dll", EntryPoint = "CreateWindowExW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateWindowEx(uint style, string className, string windowName,
        uint windowStyle, int x, int y, int width, int height, IntPtr parent, IntPtr menu,
        IntPtr instance, IntPtr parameter);

    [DllImport("user32.dll", EntryPoint = "DefWindowProcW", CharSet = CharSet.Unicode)]
    private static extern IntPtr DefWindowProc(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", EntryPoint = "GetMessageW", CharSet = CharSet.Unicode)]
    private static extern int GetMessage(out MSG message, IntPtr hwnd, uint filterMin, uint filterMax);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool TranslateMessage(ref MSG message);

    [DllImport("user32.dll", EntryPoint = "DispatchMessageW", CharSet = CharSet.Unicode)]
    private static extern IntPtr DispatchMessage(ref MSG message);

    [DllImport("user32.dll", EntryPoint = "PostMessageW", CharSet = CharSet.Unicode)]
    private static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool GetCursorPos(out POINT point);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool SetForegroundWindow(IntPtr hwnd);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr CreatePopupMenu();

    [DllImport("user32.dll", EntryPoint = "AppendMenuW", CharSet = CharSet.Unicode)]
    private static extern bool AppendMenu(IntPtr menu, uint flags, uint id, string text);

    [DllImport("user32.dll", EntryPoint = "AppendMenuW", CharSet = CharSet.Unicode)]
    private static extern bool AppendMenu(IntPtr menu, uint flags, uint id, IntPtr text);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern uint TrackPopupMenuEx(IntPtr menu, uint flags, int x, int y,
        IntPtr hwnd, IntPtr parameter);

    [DllImport("user32.dll")]
    private static extern bool DestroyMenu(IntPtr menu);

    [DllImport("user32.dll", EntryPoint = "LoadImageW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr LoadImage(IntPtr instance, string name, uint type,
        int width, int height, uint load);

    [DllImport("kernel32.dll", EntryPoint = "GetModuleHandleW", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr GetModuleHandle(string? moduleName);
}
