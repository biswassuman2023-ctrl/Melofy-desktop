<#
Sends keys to ONE window by posted messages. Never uses global input, so the user can go
on typing elsewhere and the window need not have the focus.

  powershell -File tools\window-keys.ps1 -Pid 1234 -Keys "Tab,Tab,Space,Ctrl+K,Shift+Tab,F11,a"

Ctrl, Shift and Alt are set in the key state of the window's own thread while its key is
handled, and removed afterwards.
#>
param(
    [Alias('Pid')][int]$ProcessId,
    [long]$Hwnd,
    [Parameter(Mandatory)][string]$Keys,
    [int]$PauseMs = 60
)
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class MelofyKeys {
    delegate bool EnumProc(IntPtr hwnd, IntPtr data);
    [DllImport("user32")] static extern bool EnumWindows(EnumProc proc, IntPtr data);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32")] static extern bool PostMessageW(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
    [DllImport("user32")] static extern IntPtr SendMessageTimeoutW(IntPtr hwnd, uint message, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
    [DllImport("user32")] static extern uint MapVirtualKeyW(uint code, uint type);
    [DllImport("user32")] static extern bool AttachThreadInput(uint from, uint to, bool attach);
    [DllImport("user32")] static extern bool GetKeyboardState(byte[] state);
    [DllImport("user32")] static extern bool SetKeyboardState(byte[] state);
    [DllImport("user32")] static extern bool PeekMessageW(byte[] msg, IntPtr hwnd, uint min, uint max, uint remove);
    [DllImport("kernel32")] static extern uint GetCurrentThreadId();

    public static IntPtr FindWindow(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((hwnd, _) => {
            uint owner; GetWindowThreadProcessId(hwnd, out owner);
            if (owner != pid || !IsWindowVisible(hwnd)) return true;
            found = hwnd; return false;
        }, IntPtr.Zero);
        return found;
    }

    static void Post(IntPtr hwnd, uint key, bool extended, bool up, bool alt) {
        long l = 1 | ((long)MapVirtualKeyW(key, 0) << 16) | (extended ? 1L << 24 : 0)
               | (alt ? 1L << 29 : 0) | (up ? 3L << 30 : 0);
        uint message = alt ? (up ? 0x105u : 0x104u) : (up ? 0x101u : 0x100u);
        if (!PostMessageW(hwnd, message, (IntPtr)key, (IntPtr)unchecked((int)l)))
            throw new InvalidOperationException("The window refused the message.");
    }

    // Returns when the window has emptied its queue up to this point.
    static void Settle(IntPtr hwnd, int pause) {
        System.Threading.Thread.Sleep(pause);
        IntPtr ignored; SendMessageTimeoutW(hwnd, 0, IntPtr.Zero, IntPtr.Zero, 2, 2000, out ignored);
    }

    public static void Press(IntPtr hwnd, uint key, bool extended, uint[] modifiers, int pause) {
        uint pid, thread = GetWindowThreadProcessId(hwnd, out pid), own = GetCurrentThreadId();
        bool alt = Array.IndexOf(modifiers, 0x12u) >= 0;
        byte[] before = new byte[256];
        bool attached = false;
        if (modifiers.Length > 0) {
            PeekMessageW(new byte[64], IntPtr.Zero, 0, 0, 0); // gives this thread a queue
            attached = AttachThreadInput(own, thread, true);
            if (!attached) throw new InvalidOperationException("No access to the window's key state.");
            GetKeyboardState(before);
            byte[] held = (byte[])before.Clone();
            foreach (uint m in modifiers) {
                held[m] |= 0x80;
                held[m == 0x10 ? 0xA0 : m == 0x11 ? 0xA2 : 0xA4] |= 0x80;
            }
            SetKeyboardState(held);
        }
        try {
            foreach (uint m in modifiers) Post(hwnd, m, false, false, alt);
            Post(hwnd, key, extended, false, alt);
            Settle(hwnd, pause);
            Post(hwnd, key, extended, true, alt);
            Settle(hwnd, pause);
        } finally {
            if (attached) { SetKeyboardState(before); }
            foreach (uint m in modifiers) Post(hwnd, m, false, true, false);
            Settle(hwnd, pause);
            if (attached) { AttachThreadInput(own, thread, false); }
        }
    }
}
'@

$modifierCodes = @{ Shift = 0x10; Ctrl = 0x11; Alt = 0x12 }
$codes = @{ Backspace = 0x08; Tab = 0x09; Enter = 0x0D; Escape = 0x1B; Space = 0x20 }
$extended = @{ PageUp = 0x21; PageDown = 0x22; End = 0x23; Home = 0x24; Left = 0x25; Up = 0x26
    Right = 0x27; Down = 0x28; Insert = 0x2D; Delete = 0x2E }
1..12 | ForEach-Object { $codes["F$_"] = 0x6F + $_ }

$window = [IntPtr]$Hwnd
if ($Hwnd -eq 0) { $window = [MelofyKeys]::FindWindow($ProcessId) }
if ($window -eq [IntPtr]::Zero) { Write-Error 'No visible window found.' }

foreach ($chord in $Keys.Split(',')) {
    $parts = $chord.Trim().Split('+')
    $key = $parts[-1]
    $held = @($parts | Select-Object -SkipLast 1)
    $unknown = @($held | Where-Object { -not $modifierCodes.ContainsKey($_) })
    if ($unknown.Count) { Write-Error "Unknown modifier in '$chord'." }
    $isExtended = $extended.ContainsKey($key)
    if ($isExtended) { $code = $extended[$key] }
    elseif ($codes.ContainsKey($key)) { $code = $codes[$key] }
    elseif ($key -match '^[A-Za-z0-9]$') { $code = [int][char]$key.ToUpperInvariant() }
    else { Write-Error "Unknown key '$key'." }
    [uint32[]]$mods = @($held | ForEach-Object { $modifierCodes[$_] })
    [MelofyKeys]::Press($window, $code, $isExtended, $mods, $PauseMs)
    Write-Output "sent $chord"
}
