# Tries rmdv on a Windows desktop as a person would, and keeps pictures of it.
# .github/workflows/windows-trial.yml runs it on GitHub's Windows machines.
#
#   pwsh scripts/windows-trial.ps1 -Exe path\to\rmdv.exe -Out trial [-Tries pdf,paste]
#
# Each step writes a line to <Out>\results.txt. Fails when a step fails, after
# all of them have run. It takes over the clipboard, the mouse and the keyboard.
param(
    [Parameter(Mandatory)] [string] $Exe,
    [Parameter(Mandatory)] [string] $Out,
    [string[]] $Tries = @('pdf', 'paste')
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Desk {
    public delegate bool Each(IntPtr window, IntPtr data);
    [DllImport("user32")] static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int max);
    [DllImport("user32")] static extern bool ClientToScreen(IntPtr window, ref Point p);
    [DllImport("user32")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
    [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32")] static extern void mouse_event(uint flags, uint x, uint y, uint data, UIntPtr extra);
    public struct Point { public int X, Y; }
    // The window of the program, not the console Windows may give it.
    public static IntPtr Find(uint pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, _) => {
            uint owner; GetWindowThreadProcessId(w, out owner);
            var name = new StringBuilder(256); GetClassName(w, name, 256);
            if (owner == pid && IsWindowVisible(w) && name.ToString() != "ConsoleWindowClass") { found = w; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static void Move(IntPtr window, int x, int y) { SetWindowPos(window, IntPtr.Zero, x, y, 0, 0, 0x0001); }
    public static void Click(IntPtr window, int x, int y) {
        var p = new Point { X = x, Y = y };
        ClientToScreen(window, ref p);
        SetCursorPos(p.X, p.Y);
        System.Threading.Thread.Sleep(200);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero);
        System.Threading.Thread.Sleep(50);
        mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
}
'@

New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$Exe = (Resolve-Path $Exe).Path
$results = Join-Path $Out 'results.txt'
$script:failed = 0
$work = Join-Path $env:TEMP "rmdv 試用 $PID"
New-Item -ItemType Directory -Force $work | Out-Null

function Report([bool] $ok, [string] $what) {
    $line = "$(if ($ok) { 'PASS' } else { $script:failed++; 'FAIL' })  $what"
    Write-Host $line
    Add-Content -Encoding utf8 $results $line
}
function Rmdv { & $Exe @args 2>&1 | Out-String }
# The whole screen, as a person sees it.
function Snap([string] $name) {
    $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = [Drawing.Bitmap]::new($b.Width, $b.Height)
    $g = [Drawing.Graphics]::FromImage($image)
    $g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
    $image.Save((Join-Path $Out "$name.png"))
    $g.Dispose(); $image.Dispose()
}
function Show([string] $file) {
    $answer = Rmdv open $file
    Start-Sleep 4
    [bool] ($answer -match '"ok":true')
}

try { Set-DisplayResolution -Width 1600 -Height 900 -Force } catch { Write-Host "resolution: $_" }

$note = Join-Path $work '筆記.md'
Set-Content -Encoding utf8 $note "# Windows 試用`n`n第一段文字。`n`n最後一段。`n"
$app = Start-Process $Exe -ArgumentList "`"$note`"" -PassThru
$up = $false
foreach ($i in 1..40) {
    Start-Sleep 1
    if ((Rmdv current) -match '"ok":true') { $up = $true; break }
}
Start-Sleep 4
Snap '1-start'
Report $up 'rmdv starts and answers its command line'
if (-not $up) { exit 1 }
$window = [Desk]::Find($app.Id)
[Desk]::Move($window, 40, 20)
Rmdv resize 1200 760 | Out-Null
Start-Sleep 1

foreach ($try in $Tries) {
    try {
        switch ($try) {
            'pdf' {
                $pdf = Join-Path $work '季度 報告.pdf'
                Copy-Item (Join-Path $PSScriptRoot '../demo/papers/research/NIST.SP.800-63-4-excerpt.pdf') $pdf
                Report (Show $pdf) 'a PDF with a Chinese name opens'
                Snap 'pdf'
            }
            'paste' {
                Show $note | Out-Null
                # As Print Screen and the Snipping Tool leave it: a bitmap.
                $shot = [Drawing.Bitmap]::new(900, 420)
                $g = [Drawing.Graphics]::FromImage($shot)
                $g.Clear([Drawing.Color]::SteelBlue)
                $g.DrawString('Pasted on Windows', [Drawing.Font]::new('Segoe UI', 48), [Drawing.Brushes]::White, 90, 150)
                $g.Dispose()
                [Windows.Forms.Clipboard]::SetImage($shot)
                [Desk]::Click($window, 160, 118)
                Start-Sleep 1
                [Windows.Forms.SendKeys]::SendWait('^v')
                Start-Sleep 5
                Snap 'paste-image'
                $saved = @(Get-ChildItem (Join-Path $work 'assets') -Filter 'image-*.png' -ErrorAction SilentlyContinue)
                Report ($saved.Count -eq 1) 'a screenshot is saved in assets'
                $text = Get-Content -Raw -Encoding utf8 $note
                Report ($text -match '!\[\]\(assets/image-') 'the note shows the screenshot'
                if ($saved.Count) {
                    Copy-Item $saved[0].FullName (Join-Path $Out 'pasted.png')
                    $pasted = [Drawing.Bitmap]::new($saved[0].FullName)
                    $corner = $pasted.GetPixel(5, 5)
                    $same = $pasted.Width -eq 900 -and $pasted.Height -eq 420 -and
                        $corner.ToArgb() -eq [Drawing.Color]::SteelBlue.ToArgb()
                    $pasted.Dispose()
                    Report $same 'the saved picture has the size and color of the original'
                    $age = [datetime]::ParseExact($saved[0].BaseName.Substring(6, 15), 'yyyyMMdd-HHmmss', $null)
                    Report ([Math]::Abs(((Get-Date) - $age).TotalMinutes) -lt 3) 'its name has the local time'
                }
                # As Explorer copies files.
                $zip = Join-Path $work '..' "資料 $PID.zip"
                Set-Content $zip 'zip'
                $list = [Collections.Specialized.StringCollection]::new()
                $list.Add((Resolve-Path $zip).Path) | Out-Null
                [Windows.Forms.Clipboard]::SetFileDropList($list)
                [Desk]::Click($window, 160, 118)
                Start-Sleep 1
                [Windows.Forms.SendKeys]::SendWait('^v')
                Start-Sleep 4
                Snap 'paste-file'
                $text = Get-Content -Raw -Encoding utf8 $note
                Report ($text -match '\]\(<?assets/資料 ') 'a file copied in Explorer is linked'
                Copy-Item $note (Join-Path $Out 'note-after-paste.md')
            }
            'folder' {
                $big = Join-Path $work 'big'
                foreach ($d in 1..400) {
                    $dir = [IO.Directory]::CreateDirectory("$big\folder$d")
                    foreach ($f in 1..20) { [IO.File]::WriteAllText("$dir\note$f.md", "# Note $d-$f`n") }
                }
                $clock = [Diagnostics.Stopwatch]::StartNew()
                $answer = Rmdv open-folder $big
                Rmdv current | Out-Null
                $ms = $clock.ElapsedMilliseconds
                Snap 'folder-at-once'
                Start-Sleep 6
                Snap 'folder'
                Report ($answer -match '"ok":true' -and $ms -lt 3000) "a folder of 8,000 notes opens; the window answered after $ms ms"
                $found = Rmdv search 'Note 1-5'
                Start-Sleep 4
                Snap 'folder-search'
                Report ($found -match '"ok":true') 'the folder takes a search (see the picture for what it found)'
            }
            'export-pdf' {
                $made = Join-Path $work 'made.pdf'
                $said = Rmdv export $note --pdf -o $made
                Write-Host $said
                $ok = (Test-Path $made) -and ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($made), 0, 5) -eq '%PDF-')
                Report $ok 'a note is exported as a PDF by the installed browser'
                if ($ok) {
                    Copy-Item $made (Join-Path $Out 'made.pdf')
                    Show $made | Out-Null
                    Snap 'export-pdf'
                }
            }
            'formats' {
                Set-Content -Encoding utf8 "$work\page.html" '<!doctype html><title>x</title><h1>網頁標題</h1><p>Some <b>bold</b> text.</p><table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>'
                Set-Content -Encoding utf8 "$work\plain.txt" "純文字`r`n  indented  # not a heading`r`n"
                Set-Content -Encoding utf8 "$work\code.py" "def hello(name):`r`n    return f`"hi {name}`"`r`n"
                Copy-Item (Join-Path $PSScriptRoot '../assets/icon.png') "$work\picture.png"
                foreach ($f in 'page.html', 'plain.txt', 'code.py', 'picture.png') {
                    $opened = Show "$work\$f"
                    $now = Rmdv current
                    Report ($opened -and $now -match [regex]::Escape($f)) "$f opens in rmdv"
                    Snap "formats-$($f -replace '\.', '-')"
                }
            }
            default { Report $false "no such try: $try" }
        }
    } catch {
        Report $false "${try}: $_"
        Snap "$try-error"
    }
}

Report (-not $app.HasExited) 'rmdv is still running at the end'
Rmdv close | Out-Null
exit [int] ($script:failed -gt 0)
