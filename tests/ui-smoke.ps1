param(
    [string]$Executable = (Join-Path $PSScriptRoot '..\target\release\hex-calculator.exe')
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
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr h);
    [DllImport("user32.dll")] public static extern int GetWindowLongW(IntPtr h, int index);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect rect);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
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
    $process = Start-Process -FilePath (Resolve-Path $path).Path -PassThru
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
    Assert-Equal $calculator.MainWindowTitle 'Hex Calculator - Rust' 'Application startup'
    $rect = New-Object HexUiTest+Rect
    $null = [HexUiTest]::GetClientRect($window, [ref]$rect)
    Assert-Equal ($rect.Right - $rect.Left) 768 'Client width'
    Assert-Equal ($rect.Bottom - $rect.Top) 197 'Client height'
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
        }
    }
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
    $labelPoint = (20 -shl 16) -bor 6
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
    Assert-Equal (Read-Field $window 1090) '' 'Valid input clears error'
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

    foreach ($id in 1006, 1007, 1008, 1019, 1034) {
        Assert-Equal (([HexUiTest]::GetWindowLongW((Field $window $id), -16) -band 0x800) -ne 0) $true 'Result/nibble read-only style'
    }
    Assert-Equal ([HexUiTest]::GetDlgItem($window, 1076)) ([IntPtr]::Zero) 'Tooltip toggle removed'
    Assert-Equal ([HexUiTest]::GetDlgItem($window, 1074)) ([IntPtr]::Zero) 'Info button removed'
    $calculator.Refresh()
    Assert-Equal $calculator.Responding $true 'Application remains responsive'
    Write-Output "PASS: $script:checks native UI assertions."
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
}
