# Runs AstroFiles on a real Windows desktop: drives it with the keyboard,
# checks the result on disk and takes screenshots. Used by the CI.
param([string]$Exe, [string]$Demo, [string]$Out, [string[]]$ExeArgs = @())
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace Win -Name Keyboard -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
[DllImport("user32.dll")] public static extern short VkKeyScan(char c);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string type, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w, int how);
'@
New-Item -ItemType Directory -Force $Out | Out-Null
$config = Join-Path ([IO.Path]::GetTempPath()) "astrofiles-check"
New-Item -ItemType Directory -Force $config | Out-Null
$env:ASTROFILES_CONFIG = $config
$script:failed = 0

function Shot($name) {
    $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    $graphics = [System.Drawing.Graphics]::FromImage($image)
    $graphics.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
    $image.Save((Join-Path $Out "$name.png"))
}
function Start-App($settings, $folder) {
    Set-Content -Path (Join-Path $config "settings.json") -Value $settings
    Start-Process $Exe -ArgumentList ($ExeArgs + "`"$folder`"") | Out-Null
    Start-Sleep 12
    $app = Get-Process AstroFiles -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1
    if (-not $app) {
        Shot "no-window"
        Get-Content (Join-Path ([IO.Path]::GetTempPath()) "AstroFiles-error.log") -ErrorAction SilentlyContinue
        throw "AstroFiles has no window"
    }
    (New-Object -ComObject WScript.Shell).AppActivate($app.Id) | Out-Null
    Start-Sleep 1
    $app
}
# Presses keys as a keyboard does, such as `Press Ctrl Shift N`. The program
# doesn't notice the shortcuts with Ctrl that SendKeys makes.
function Press {
    $codes = foreach ($key in $args) {
        switch ($key) {
            "Ctrl" { 0x11 } "Shift" { 0x10 } "Enter" { 0x0D } "Delete" { 0x2E } "Home" { 0x24 } "Esc" { 0x1B } "F10" { 0x79 }
            default { [Win.Keyboard]::VkKeyScan([char]"$key".ToLower()) -band 0xFF }
        }
    }
    $codes = @($codes)
    $back = @($codes); [array]::Reverse($back)
    foreach ($up in 0, 2) {
        foreach ($code in $(if ($up) { $back } else { $codes })) {
            $extended = if ($code -in 0x2E, 0x24) { 1 } else { 0 }
            [Win.Keyboard]::keybd_event($code, [Win.Keyboard]::MapVirtualKey($code, 0), $up + $extended, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 30
        }
    }
    Start-Sleep -Milliseconds 700
}
function Write-Keys($text) {
    foreach ($c in $text.ToCharArray()) {
        $code = [Win.Keyboard]::VkKeyScan($c) -band 0xFF
        foreach ($up in 0, 2) { [Win.Keyboard]::keybd_event($code, [Win.Keyboard]::MapVirtualKey($code, 0), $up, [UIntPtr]::Zero) }
        Start-Sleep -Milliseconds 30
    }
    Start-Sleep -Milliseconds 500
}
function Brightness {
    $image = New-Object System.Drawing.Bitmap 1, 1
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(700, 600, 0, 0, $image.Size)
    $image.GetPixel(0, 0).GetBrightness()
}
function Check($what, $good) {
    if ($good) { Write-Host "ok    $what" } else { Write-Host "FAIL  $what"; $script:failed++ }
}

$work = Join-Path $config "work"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null
"hello" | Set-Content (Join-Path $work "first.txt")
"bye" | Set-Content (Join-Path $work "second.txt")

$app = Start-App '{"language":"en","theme":"Dark","window":[1280,800]}' $work
Write-Host "started as: $((Get-CimInstance Win32_Process -Filter "ProcessId=$($app.Id)").CommandLine)"
Press Ctrl Shift N; Write-Keys "made"; Press Enter
Check "new folder" (Test-Path (Join-Path $work "made"))
Start-Sleep 1; Write-Keys "first"; Press Ctrl C; Press Ctrl V
Check "copy and paste" (Test-Path (Join-Path $work "first (2).txt"))
Check "the clipboard holds a file" ([System.Windows.Forms.Clipboard]::ContainsFileDropList())
Press Ctrl Z
Check "undo" (-not (Test-Path (Join-Path $work "first (2).txt")))
Start-Sleep 1
Write-Keys "second"; $before = Brightness; Press Delete
$clock = [Diagnostics.Stopwatch]::StartNew()
while ((Brightness) -ge $before -and $clock.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 20 }
Write-Host "the question was there $($clock.ElapsedMilliseconds) ms after the wait of 700 ms"
Shot "delete"
Check "asks before deleting" ((Brightness) -lt $before -and (Test-Path (Join-Path $work "second.txt")))
Press Enter; Start-Sleep 1
Check "recycle bin: gone from the folder" (-not (Test-Path (Join-Path $work "second.txt")))
$bin = (New-Object -ComObject Shell.Application).NameSpace(10).Items() | ForEach-Object Name
Check "recycle bin: is in the bin" ($bin -match "^second")
Check "still running" (-not $app.HasExited)
Write-Host ("memory: {0:n0} MB" -f ((Get-Process -Id $app.Id).PrivateMemorySize64 / 1MB))
Press Ctrl Z; Start-Sleep 1
Check "undo takes it out of the bin" (Test-Path (Join-Path $work "second.txt"))

# The complete menu of Windows.
Start-Sleep 1; Write-Keys "second"; Press Shift F10; Start-Sleep 3
$menu = [Win.Keyboard]::FindWindow("#32768", [NullString]::Value)
Check "Windows' own menu" ($menu -ne [IntPtr]::Zero -and [Win.Keyboard]::IsWindowVisible($menu))
Shot "native-menu"; Press Esc; Press Esc; Start-Sleep 1

# Drops a file on another program, whose window covers a part of this one.
$dropped = Join-Path $config "dropped.txt"
Remove-Item $dropped, "$dropped.log" -ErrorAction SilentlyContinue
$target = Join-Path $config "target.ps1"
@'
param($Out)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.Text = "Drop here"; $form.TopMost = $true; $form.StartPosition = "Manual"; $form.AllowDrop = $true
$form.Location = New-Object System.Drawing.Point 900, 450
$form.Size = New-Object System.Drawing.Size 300, 250
$form.Add_DragEnter({ "entered" | Set-Content "$Out.log"; $_.Effect = "Copy" })
$form.Add_DragDrop({ $_.Data.GetData("FileDrop") | Set-Content $Out; $form.Close() })
[System.Windows.Forms.Application]::Run($form)
'@ | Set-Content $target
$other = Start-Process powershell -PassThru -WindowStyle Minimized -ArgumentList "-STA -ExecutionPolicy Bypass -File `"$target`" `"$dropped`""
Start-Sleep 5
$form = [Win.Keyboard]::FindWindow([NullString]::Value, "Drop here")
Write-Host "the other window is visible: $([Win.Keyboard]::IsWindowVisible($form))"
# A window that starts minimized stays so, whatever it asks for.
[Win.Keyboard]::ShowWindow($form, 9) | Out-Null
[Win.Keyboard]::SetWindowPos($form, [IntPtr](-1), 900, 450, 300, 250, 0x50) | Out-Null
$app.Refresh()
[Win.Keyboard]::SetWindowPos($app.MainWindowHandle, [IntPtr]::Zero, 0, 0, 0, 0, 0x15) | Out-Null
Start-Sleep 1
# The second row of the list: "first.txt", below the folder "made".
[Win.Keyboard]::SetCursorPos(290, 216) | Out-Null; Start-Sleep -Milliseconds 300
[Win.Keyboard]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200
foreach ($step in 1..25) {
    [Win.Keyboard]::SetCursorPos(290 + $step * 30, 216 + $step * 15) | Out-Null
    [Win.Keyboard]::mouse_event(1, 1, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40
    if ($step -eq 12) { Shot "drag" }
}
Start-Sleep 1; Shot "drag-out"
Check "waits for the button" (-not (Test-Path $dropped))
[Win.Keyboard]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 2
Shot "dropped"
$got = Get-Content $dropped -ErrorAction SilentlyContinue
Write-Host "dropped: $got $(Get-Content "$dropped.log" -ErrorAction SilentlyContinue)"
Check "drags a file to another program" ($got -eq (Join-Path $work "first.txt"))
Check "the file is still there" (Test-Path (Join-Path $work "first.txt"))
if (-not $other.HasExited) { Stop-Process -Id $other.Id }
(New-Object -ComObject WScript.Shell).AppActivate($app.Id) | Out-Null; Start-Sleep 1
Press Ctrl Shift N; Write-Keys "after"; Press Enter
Check "works after dragging" (Test-Path (Join-Path $work "after"))

# Searches the PC from the home page, with a click in the search box.
$wanted = Join-Path $HOME "qzplan.txt"
"plan" | Set-Content $wanted
Press Ctrl T; Start-Sleep 1
[Win.Keyboard]::SetCursorPos(1090, 67) | Out-Null; Start-Sleep -Milliseconds 300
foreach ($flag in 2, 4) { [Win.Keyboard]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
Write-Keys "qzplan"; Start-Sleep 5; Shot "search-home"
Press Enter; Press Ctrl C
$found = [System.Windows.Forms.Clipboard]::GetFileDropList()
Write-Host "found: $found"
Check "searches from the home page" ($found -contains $wanted)
Remove-Item $wanted
Press Ctrl W; Start-Sleep 1

Press Ctrl W; Start-Sleep 1
Check "closes" ((Get-Process -Id $app.Id -ErrorAction SilentlyContinue) -eq $null)

foreach ($shot in @(
        @("list-dark", "en", "Dark", "List", "Documents"),
        @("grid-light", "en", "Light", "Grid", "Pictures\Travel"),
        @("list-es", "es", "Light", "List", "Documents"),
        @("grid-ja", "ja", "Dark", "Grid", "Pictures\Travel"))) {
    $name, $language, $theme, $view, $folder = $shot
    $settings = "{`"language`":`"$language`",`"theme`":`"$theme`",`"view`":`"$view`",`"window`":[1280,800]}"
    $app = Start-App $settings (Join-Path $Demo $folder)
    Press Home; Start-Sleep 2; Shot $name
    Stop-Process -Id $app.Id
    Start-Sleep 1
}
# Installs itself, runs from there, and leaves nothing behind.
$setup = Join-Path $config "AstroFiles-Setup.exe"
Copy-Item $Exe $setup
# Starts itself again if it needs Direct3D, so the first process may be gone.
Start-Process $setup
Start-Sleep 8; Shot "setup"
$window = Get-Process AstroFiles-Setup -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0
Check "the installer has a window" $window
$window | Stop-Process; Start-Sleep 1
$run = Start-Process $setup -ArgumentList "--silent", "--desktop" -PassThru -Wait
Check "installs" ($run.ExitCode -eq 0)
$program = "$env:LOCALAPPDATA\Programs\AstroFiles\AstroFiles.exe"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\AstroFiles"
$paths = "HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\AstroFiles.exe"
$menu = "HKCU:\Software\Classes\Directory\shell\AstroFiles"
$start = Join-Path ([Environment]::GetFolderPath("Programs")) "AstroFiles.lnk"
$desktop = Join-Path ([Environment]::GetFolderPath("Desktop")) "AstroFiles.lnk"
Check "program" ((Get-FileHash $program).Hash -eq (Get-FileHash $Exe).Hash)
Check "entry in Windows' settings" ((Get-ItemProperty $entry).DisplayName -eq "AstroFiles")
Check "found by its name" ((Get-ItemProperty $paths).'(default)' -eq $program)
Check "entry in the menu of folders" ((Get-ItemProperty "$menu\command").'(default)' -match "AstroFiles.exe")
foreach ($link in $start, $desktop) {
    $to = (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
    Check "shortcut $(Split-Path $link -Leaf) in $(Split-Path (Split-Path $link) -Leaf)" ((Test-Path $link) -and $to -eq $program)
}
$run = Start-Process $setup -ArgumentList "--silent" -PassThru -Wait
Check "installs over itself" ($run.ExitCode -eq 0)
Start-Process $program -ArgumentList ($ExeArgs + "`"$work`"")
Start-Sleep 8
$running = Get-Process AstroFiles -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0
Check "the installed program runs" ($running.Path -eq $program)
Stop-Process -Name AstroFiles -ErrorAction SilentlyContinue; Start-Sleep 1
$quiet = (Get-ItemProperty $entry).QuietUninstallString
Write-Host "uninstall with: $quiet"
$run = Start-Process $program -ArgumentList "--uninstall", "--silent" -PassThru -Wait
Check "uninstalls" ($run.ExitCode -eq 0)
foreach ($left in $program, (Split-Path $program), $entry, $paths, $menu, $start, $desktop) {
    Check "nothing left at $left" (-not (Test-Path $left))
}
Check "keeps the files" (Test-Path (Join-Path $work "first.txt"))
if ($script:failed) { throw "$($script:failed) checks failed" }
