param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\hex-calculator.exe'),
    [switch]$Legacy
)

$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class HexUiTest {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Size { public int Width, Height; }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    public struct FontInfo {
        public int Height,Width,Escapement,Orientation,Weight;
        public byte Italic,Underline,StrikeOut,CharsetCode,OutPrecision,ClipPrecision,Quality,PitchAndFamily;
        [MarshalAs(UnmanagedType.ByValTStr,SizeConst=32)] public string Face;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct GuiThreadInfo {
        public uint Size,Flags;
        public IntPtr Active,Focus,Capture,MenuOwner,MoveSize,Caret;
        public Rect CaretRect;
    }
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll")] public static extern IntPtr GetNextDlgTabItem(IntPtr h,IntPtr control,bool previous);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint process);
    [DllImport("user32.dll",SetLastError=true)] static extern bool GetGUIThreadInfo(uint thread,ref GuiThreadInfo info);
    [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr h);
    [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int index);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] public static extern IntPtr GetWindowDpiAwarenessContext(IntPtr h);
    [DllImport("user32.dll")] public static extern bool AreDpiAwarenessContextsEqual(IntPtr a,IntPtr b);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h,IntPtr dc);
    [DllImport("gdi32.dll",CharSet=CharSet.Unicode,EntryPoint="GetObjectW")] static extern int GetObject(IntPtr h,int size,out FontInfo font);
    [DllImport("gdi32.dll",CharSet=CharSet.Unicode)] static extern IntPtr CreateFontIndirectW(ref FontInfo font);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr obj);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32.dll",CharSet=CharSet.Unicode)] static extern bool GetTextExtentPoint32W(IntPtr dc,string text,int count,out Size size);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, string text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, StringBuilder text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, ref Rect rect, uint flags, uint timeout, out IntPtr result);
    public static IntPtr Message(IntPtr h, uint msg, int w, int l) {
        IntPtr result;
        if(SendMessageTimeoutW(h,msg,(IntPtr)w,(IntPtr)l,2,3000,out result)==IntPtr.Zero)
            throw new Win32Exception(Marshal.GetLastWin32Error(),"UI message timed out or failed.");
        return result;
    }
    public static IntPtr Focus(IntPtr window) {
        uint process;
        var thread=GetWindowThreadProcessId(window,out process);
        var info=new GuiThreadInfo {Size=(uint)Marshal.SizeOf(typeof(GuiThreadInfo))};
        if(thread==0 || !GetGUIThreadInfo(thread,ref info))
            throw new Win32Exception(Marshal.GetLastWin32Error(),"Cannot read calculator keyboard focus.");
        return info.Focus;
    }
    public static void Set(IntPtr h,string text) {
        IntPtr result;
        if(SendMessageTimeoutW(h,12,IntPtr.Zero,text,2,3000,out result)==IntPtr.Zero || result==IntPtr.Zero)
            throw new Win32Exception(Marshal.GetLastWin32Error(),"Cannot set calculator input.");
    }
    public static string Text(IntPtr h) {
        var buffer=new StringBuilder(2048); IntPtr result;
        if(SendMessageTimeoutW(h,13,(IntPtr)buffer.Capacity,buffer,2,3000,out result)==IntPtr.Zero)
            throw new Win32Exception(Marshal.GetLastWin32Error(),"Cannot read calculator output.");
        return buffer.ToString();
    }
    public static FontInfo Font(IntPtr h) {
        FontInfo font;
        if(GetObject(Message(h,0x31,0,0),Marshal.SizeOf(typeof(FontInfo)),out font)==0)
            throw new Win32Exception(Marshal.GetLastWin32Error(),"Cannot read control font.");
        return font;
    }
    public static Size TextSize(IntPtr h,string text) {
        var info=Font(h); var font=CreateFontIndirectW(ref info); var dc=GetDC(h);
        if(font==IntPtr.Zero || dc==IntPtr.Zero) {
            if(font!=IntPtr.Zero) DeleteObject(font);
            if(dc!=IntPtr.Zero) ReleaseDC(h,dc);
            throw new Win32Exception(Marshal.GetLastWin32Error(),"Cannot create font measurement context.");
        }
        var old=SelectObject(dc,font);
        try {
            Size size;
            if(!GetTextExtentPoint32W(dc,text,text.Length,out size))
                throw new Win32Exception(Marshal.GetLastWin32Error(),"Cannot measure control text.");
            return size;
        }
        finally { SelectObject(dc,old); ReleaseDC(h,dc); DeleteObject(font); }
    }
    public static Rect TextRect(IntPtr h) {
        var rect=new Rect(); IntPtr result;
        if(SendMessageTimeoutW(h,0xB2,IntPtr.Zero,ref rect,2,3000,out result)==IntPtr.Zero)
            throw new Win32Exception(Marshal.GetLastWin32Error(),"Cannot read edit formatting rectangle.");
        return rect;
    }
    public static string Format(ulong value,int radix) {
        return radix==2 ? Convert.ToString(unchecked((long)value),2) : value.ToString(radix==16 ? "X" : "D");
    }
    public static ulong Result(ulong a,ulong b,int op) {
        switch(op) { case 1059:return a&b; case 1060:return a|b; case 1061:return a^b; default:return 0; }
    }
}
'@

$script:checks = 0
$started = @()
$previousDpiContext = [HexUiTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
if ($previousDpiContext -eq [IntPtr]::Zero) { throw 'Cannot enable DPI-aware UI testing.' }
function Assert-Equal($actual, $expected, [string]$description) {
    if ($actual -cne $expected) {
        throw "${description}: expected '$expected', got '$actual'."
    }
    $script:checks++
}
function Field($window, [int]$id) {
    $child = [HexUiTest]::GetDlgItem($window, $id)
    if ($child -eq [IntPtr]::Zero) { throw "Missing calculator control $id." }
    return $child
}
function Read-Field($window, [int]$id) {
    return [HexUiTest]::Text((Field $window $id))
}
function Set-Field($window, [int]$id, [string]$text) {
    [HexUiTest]::Set((Field $window $id), $text)
}
function Command($window, [int]$id) {
    $null = [HexUiTest]::Message($window, 0x111, $id, 0)
}
function Click-Button($window, [int]$id) {
    $null = [HexUiTest]::Message((Field $window $id), 0xF5, 0, 0)
}
function Select-Row($window, [int]$id) {
    $null = [HexUiTest]::Message((Field $window $id), 7, 0, 0)
}
function Start-Calculator([string]$path) {
    $start = @{FilePath = (Resolve-Path $path).Path; PassThru = $true}
    if ($Legacy) { $start.ArgumentList = '--legacy' }
    $process = Start-Process @start
    $script:started += $process
    if (-not $process.WaitForInputIdle(10000)) { throw "Calculator did not become idle." }
    $process.Refresh()
    if ($process.HasExited -or $process.MainWindowHandle -eq 0 -or -not $process.Responding) {
        throw "Calculator did not open a responsive window."
    }
    return $process
}

try {
    $calculator = Start-Calculator $Executable
    $window = $calculator.MainWindowHandle
    Assert-Equal $calculator.MainWindowTitle 'Hex Calculator' 'Application startup'
    $rect = New-Object HexUiTest+Rect
    $null = [HexUiTest]::GetClientRect($window, [ref]$rect)
    $dpi = [HexUiTest]::GetDpiForWindow($window)
    Assert-Equal ([HexUiTest]::Message($window, 0x7F, 1, 0) -ne [IntPtr]::Zero) $true 'Application taskbar icon is set'
    Assert-Equal ([HexUiTest]::Message($window, 0x7F, 0, 0) -ne [IntPtr]::Zero) $true 'Application small icon is set'
    Assert-Equal ([HexUiTest]::AreDpiAwarenessContextsEqual([HexUiTest]::GetWindowDpiAwarenessContext($window), [IntPtr](-4))) $true 'Per-monitor V2 DPI awareness'
    $width = if ($Legacy) { 768 } else { 880 }
    $height = if ($Legacy) { 197 } else { 320 }
    Assert-Equal ($rect.Right - $rect.Left) ([int][Math]::Floor($width * $dpi / 96.0 + 0.5)) 'DPI-scaled client width'
    Assert-Equal ($rect.Bottom - $rect.Top) ([int][Math]::Floor($height * $dpi / 96.0 + 0.5)) 'DPI-scaled client height'
    Assert-Equal (([HexUiTest]::GetWindowLongW($window, -16) -band 0x50000) -eq 0) $true 'Window remains fixed-size without maximize'
    $tabIds = @(1034..1019) + $(if ($Legacy) {
        @(1001, 1035, 1000, 1036, 1002, 1063, 1003, 1071, 1004, 1072, 1005, 1075)
    } else {
        @(1035, 1036, 1063, 1001, 1000, 1002, 1071, 1072, 1075, 1003, 1004, 1005)
    }) + @(1006, 1007, 1008, 1059, 1060, 1061, 1062, 1080)
    for ($i = 0; $i -lt $tabIds.Count; $i++) {
        $current = Field $window $tabIds[$i]
        $next = Field $window $tabIds[($i + 1) % $tabIds.Count]
        $previous = Field $window $tabIds[($i + $tabIds.Count - 1) % $tabIds.Count]
        Assert-Equal ([HexUiTest]::GetNextDlgTabItem($window, $current, $false)) $next 'Tab follows left-to-right, top-to-bottom order'
        Assert-Equal ([HexUiTest]::GetNextDlgTabItem($window, $current, $true)) $previous 'Shift+Tab follows reverse visual order'
    }
    $null = [HexUiTest]::Message($window, 7, 0, 0)
    Assert-Equal ([HexUiTest]::Focus($window)) (Field $window 1001) 'Initial focus remains A decimal'
    $start = [Array]::IndexOf($tabIds, 1001)
    for ($i = 1; $i -le $tabIds.Count; $i++) {
        $expected = Field $window $tabIds[($start + $i) % $tabIds.Count]
        if (-not [HexUiTest]::PostMessageW([HexUiTest]::Focus($window), 0x100, [IntPtr]9, [IntPtr]0)) {
            throw 'Cannot post the calculator Tab key.'
        }
        $deadline = [DateTime]::UtcNow.AddSeconds(2)
        while ([HexUiTest]::Focus($window) -ne $expected -and [DateTime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 10
        }
        Assert-Equal ([HexUiTest]::Focus($window)) $expected 'Tab key moves focus through every control and wraps'
    }
    foreach ($sample in @(
        @(1001, '18446744073709551615'), @(1003, '18446744073709551615'), @(1006, '18446744073709551615'),
        @(1000, ('1' * 64)), @(1004, ('1' * 64)), @(1007, ('1' * 64)),
        @(1002, ('F' * 16)), @(1005, ('F' * 16)), @(1008, ('F' * 16))
    )) {
        $field = Field $window $sample[0]
        $size = [HexUiTest]::TextSize($field, $sample[1])
        $textRect = [HexUiTest]::TextRect($field)
        Assert-Equal ($size.Width -le ($textRect.Right - $textRect.Left)) $true 'Full unsigned value fits field width'
        Assert-Equal ($size.Height -le ($textRect.Bottom - $textRect.Top)) $true 'Font fits field height'
        Assert-Equal ([HexUiTest]::GetWindowLongW($field, -16) -band 3) 2 'Numeric field right alignment'
        $numberFont = if ($Legacy) { 'Microsoft Sans Serif' } else { 'Consolas' }
        Assert-Equal ([HexUiTest]::Font($field)).Face $numberFont 'Scalable numeric input font'
    }

    $values = @('0', '1', '240', '170', '9223372036854775809', '18446744073709551615') |
        ForEach-Object { [uint64]::Parse($_) }
    $random = New-Object Random 64
    for ($i = 0; $i -lt 6; $i++) {
        $bytes = New-Object byte[] 8
        $random.NextBytes($bytes)
        $values += [BitConverter]::ToUInt64($bytes, 0)
    }
    for ($i = 0; $i -lt $values.Count; $i++) {
        $a = $values[$i]
        $b = $values[$values.Count - 1 - $i]
        foreach ($base in @(@(1001, 10), @(1000, 2), @(1002, 16))) {
            Set-Field $window $base[0] ([HexUiTest]::Format($a, $base[1]))
            foreach ($output in @(@(1001, 10), @(1000, 2), @(1002, 16))) {
                Assert-Equal (Read-Field $window $output[0]) ([HexUiTest]::Format($a, $output[1])) "A conversion $i, input base $($base[1])"
            }
        }
        Set-Field $window 1005 ([HexUiTest]::Format($b, 16))
        foreach ($op in 1059, 1060, 1061, 1062) {
            Command $window $op
            $expected = [HexUiTest]::Result($a, $b, $op)
            foreach ($output in @(@(1006, 10), @(1007, 2), @(1008, 16))) {
                Assert-Equal (Read-Field $window $output[0]) ([HexUiTest]::Format($expected, $output[1])) "C operation $op, case $i"
            }
        }
    }

    Set-Field $window 1002 '123456789ABCDEF0'
    Set-Field $window 1005 'FEDCBA9876543210'
    foreach ($row in @(@(1002, '123456789ABCDEF0'), @(1005, 'FEDCBA9876543210'))) {
        Select-Row $window $row[0]
        for ($i = 0; $i -lt 16; $i++) {
            Assert-Equal (Read-Field $window (1034 - $i)) $row[1].Substring($i, 1) 'Selected row nibble strip'
            Assert-Equal (([HexUiTest]::GetWindowLongW((Field $window (1034 - $i)), -16) -band 0x800) -eq 0) $true 'A/B nibbles are editable'
        }
    }
    Click-Button $window 1061
    Select-Row $window 1002
    Select-Row $window 1034
    $null = [HexUiTest]::Message((Field $window 1034), 0x102, [int][char]'f', 0)
    Assert-Equal (Read-Field $window 1034) 'F' 'Lowercase nibble typing is uppercase'
    Assert-Equal (Read-Field $window 1002) 'F23456789ABCDEF0' 'High nibble editing updates A'
    $null = [HexUiTest]::Message((Field $window 1019), 0x102, [int][char]'a', 0)
    Assert-Equal (Read-Field $window 1002) 'F23456789ABCDEFA' 'Low nibble editing preserves other digits'
    $editedA = [Convert]::ToUInt64('F23456789ABCDEFA', 16)
    Assert-Equal (Read-Field $window 1001) ([HexUiTest]::Format($editedA, 10)) 'Nibble editing updates decimal'
    Assert-Equal (Read-Field $window 1000) ([HexUiTest]::Format($editedA, 2)) 'Nibble editing updates binary'
    Assert-Equal (Read-Field $window 1005) 'FEDCBA9876543210' 'A nibble edits preserve B'
    Assert-Equal (Read-Field $window 4002) 'A bit 1: 1' 'Nibble edit updates bit controls'
    $null = [HexUiTest]::Message((Field $window 1019), 0x102, [int][char]'0', 0)
    Assert-Equal (Read-Field $window 1002) 'F23456789ABCDEF0' 'Typing replaces the existing nibble'

    Select-Row $window 1005
    Select-Row $window 1027
    $null = [HexUiTest]::Message((Field $window 1027), 0x102, [int][char]'0', 0)
    Assert-Equal (Read-Field $window 1005) 'FEDCBA9076543210' 'Middle nibble editing updates selected B'
    Assert-Equal (Read-Field $window 1002) 'F23456789ABCDEF0' 'B nibble edits preserve A'
    $editedB = [Convert]::ToUInt64('FEDCBA9076543210', 16)
    $editedA = [Convert]::ToUInt64('F23456789ABCDEF0', 16)
    $expectedC = [HexUiTest]::Result($editedA, $editedB, 1061)
    Assert-Equal (Read-Field $window 1008) ([HexUiTest]::Format($expectedC, 16)) 'Nibble editing updates C'
    foreach ($bad in @(@('G', 'hexadecimal'), @('10', 'one hexadecimal digit'))) {
        Set-Field $window 1019 $bad[0]
        Assert-Equal ((Read-Field $window 1090) -match $bad[1]) $true 'Invalid nibble error is visible'
        Assert-Equal (Read-Field $window 1005) 'FEDCBA9076543210' 'Invalid nibble preserves B'
    }
    Set-Field $window 1019 'F'
    Assert-Equal (Read-Field $window 1090) $(if ($Legacy) { '' } else { 'Click a bit or edit a nibble to change B.' }) 'Valid nibble clears validation error'
    Assert-Equal (Read-Field $window 1005) 'FEDCBA907654321F' 'Nibble edit recovers after invalid input'
    Set-Field $window 1019 ''
    Assert-Equal (Read-Field $window 1005) 'FEDCBA9076543210' 'Clearing a nibble sets it to zero'
    Assert-Equal (Read-Field $window 1019) '' 'An empty edited nibble is not overwritten while editing'

    Select-Row $window 1008
    $resultNibble = Read-Field $window 1019
    $resultHex = Read-Field $window 1008
    foreach ($id in 1019..1034) {
        Assert-Equal (([HexUiTest]::GetWindowLongW((Field $window $id), -16) -band 0x800) -ne 0) $true 'C nibbles are read-only'
    }
    $null = [HexUiTest]::Message((Field $window 1019), 0x102, [int][char]'F', 0)
    Assert-Equal (Read-Field $window 1019) $resultNibble 'C nibble ignores typed edits'
    Assert-Equal (Read-Field $window 1008) $resultHex 'C result cannot be changed through nibbles'
    Select-Row $window 1002
    $null = [HexUiTest]::Message((Field $window 1019), 0x102, [int][char]'2', 0)
    Assert-Equal (Read-Field $window 1002) 'F23456789ABCDEF2' 'Selecting A restores nibble editing'

    Set-Field $window 1002 '0'
    Select-Row $window 1002
    Click-Button $window 4001
    Assert-Equal (Read-Field $window 1002) '1' 'A low LED on'
    Click-Button $window 4001
    Assert-Equal (Read-Field $window 1002) '0' 'A low LED off'
    Click-Button $window 4064
    Assert-Equal (Read-Field $window 1002) '8000000000000000' 'A high LED on'
    Set-Field $window 1005 '0'
    Select-Row $window 1005
    Click-Button $window 4002
    Assert-Equal (Read-Field $window 1005) '2' 'B LED editing'
    Assert-Equal (Read-Field $window 1002) '8000000000000000' 'B editing preserves A'
    $bit = Field $window 4002
    $labelY = if ($Legacy) { 20 } else { 6 }
    $labelPoint = ([int][Math]::Floor($labelY * $dpi / 96.0 + 0.5) -shl 16) -bor [int][Math]::Floor(6 * $dpi / 96.0 + 0.5)
    $null = [HexUiTest]::Message($bit, 0x201, 1, $labelPoint)
    $null = [HexUiTest]::Message($bit, 0x202, 0, $labelPoint)
    Assert-Equal (Read-Field $window 1005) '0' 'Bit label click clears the selected B bit'
    Assert-Equal (Field $window 4002) $bit 'Bit control remains stable after toggling'
    $null = [HexUiTest]::Message($bit, 0x201, 1, $labelPoint)
    $null = [HexUiTest]::Message($bit, 0x202, 0, $labelPoint)
    Assert-Equal (Read-Field $window 1005) '2' 'Bit label click sets the selected B bit'
    Assert-Equal (Read-Field $window 1002) '8000000000000000' 'Repeated B label clicks preserve A'
    Click-Button $window 1059
    Assert-Equal (Read-Field $window 1008) '0' 'Native AND button'
    Click-Button $window 1060
    Assert-Equal (Read-Field $window 1008) '8000000000000002' 'Native OR button'
    Click-Button $window 1061
    Assert-Equal (Read-Field $window 1008) '8000000000000002' 'Native XOR button'
    Click-Button $window 1062
    Assert-Equal (Read-Field $window 1008) '0' 'Native NOP button'

    Set-Field $window 1002 '8000000000000001'
    Set-Field $window 1080 '1'
    Click-Button $window 1035
    Assert-Equal (Read-Field $window 1002) '8000000000000001' 'Left-shift overflow preserves A'
    Assert-Equal ((Read-Field $window 1090) -match 'Overflow') $true 'Overflow is visible'
    Click-Button $window 1036
    Assert-Equal (Read-Field $window 1002) '4000000000000000' 'Logical right shift A'
    Set-Field $window 1005 '1'
    Set-Field $window 1080 '63'
    Click-Button $window 1071
    Assert-Equal (Read-Field $window 1005) '8000000000000000' 'B shift 63 left'
    Click-Button $window 1072
    Assert-Equal (Read-Field $window 1005) '1' 'B shift 63 right'
    Set-Field $window 1002 '0'
    Click-Button $window 1063
    Assert-Equal (Read-Field $window 1002) 'FFFFFFFFFFFFFFFF' 'NOT A is 64-bit'
    Set-Field $window 1005 '0'
    Click-Button $window 1075
    Assert-Equal (Read-Field $window 1005) 'FFFFFFFFFFFFFFFF' 'NOT B is 64-bit'

    Set-Field $window 1002 '42'
    foreach ($bad in @(@(1001, '18446744073709551616', 'Overflow'), @(1002, 'FG', 'hexadecimal'), @(1000, '102', 'binary'))) {
        Set-Field $window $bad[0] $bad[1]
        Assert-Equal ((Read-Field $window 1090) -match $bad[2]) $true 'Invalid input is visible'
        $other = if ($bad[0] -eq 1002) { 1001 } else { 1002 }
        $expected = if ($other -eq 1001) { '66' } else { '42' }
        Assert-Equal (Read-Field $window $other) $expected 'Invalid input preserves operand'
        Set-Field $window 1002 '42'
    }
    Assert-Equal (Read-Field $window 1090) $(if ($Legacy) { '' } else { 'Click a bit or edit a nibble to change A.' }) 'Valid input clears error'
    Set-Field $window 1002 ''
    Assert-Equal (Read-Field $window 1001) '0' 'Clearing a field means zero'

    Set-Field $window 1080 '64'
    $null = [HexUiTest]::PostMessageW((Field $window 1035), 0xF5, [IntPtr]::Zero, [IntPtr]::Zero)
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    do {
        Start-Sleep -Milliseconds 20
        $popup = [HexUiTest]::GetLastActivePopup($window)
    } while ($popup -eq $window -and [DateTime]::UtcNow -lt $deadline)
    if ($popup -eq $window) { throw 'Invalid shift did not open a validation dialog.' }
    Assert-Equal ([HexUiTest]::Text($popup)) 'Shift-Value Error' 'Shift validation dialog'
    $null = [HexUiTest]::PostMessageW($popup, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    $deadline = [DateTime]::UtcNow.AddSeconds(5)
    while ([HexUiTest]::GetLastActivePopup($window) -ne $window -and [DateTime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 20
    }
    Set-Field $window 1080 '1'

    foreach ($id in 1006, 1007, 1008) {
        Assert-Equal (([HexUiTest]::GetWindowLongW((Field $window $id), -16) -band 0x800) -ne 0) $true 'Result fields remain read-only'
    }
    Assert-Equal ([HexUiTest]::GetDlgItem($window, 1076)) ([IntPtr]::Zero) 'Tooltip toggle removed'
    Assert-Equal ([HexUiTest]::GetDlgItem($window, 1074)) ([IntPtr]::Zero) 'Info button removed'
    $calculator.Refresh()
    Assert-Equal $calculator.Responding $true 'Application remains responsive'
    Write-Output "PASS: $script:checks native UI assertions (legacy: $Legacy)."
}
finally {
    foreach ($process in $started) {
        $process.Refresh()
        if (-not $process.HasExited) {
            $popup = [HexUiTest]::GetLastActivePopup($process.MainWindowHandle)
            if ($popup -ne $process.MainWindowHandle) {
                $null = [HexUiTest]::PostMessageW($popup, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
            }
            $null = $process.CloseMainWindow()
            if (-not $process.WaitForExit(3000)) { Stop-Process -Id $process.Id }
        }
    }
    $null = [HexUiTest]::SetThreadDpiAwarenessContext($previousDpiContext)
}
