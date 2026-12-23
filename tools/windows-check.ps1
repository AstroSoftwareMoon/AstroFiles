# Runs AstroFiles on a real Windows desktop: drives it with the keyboard,
# checks the result on disk and takes screenshots. Used by the CI.
param([string]$Exe, [string]$Demo, [string]$Out, [string[]]$ExeArgs = @())
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace Win -Name Keyboard -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
[DllImport("user32.dll")] public static extern short VkKeyScan(char c);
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
            "Ctrl" { 0x11 } "Shift" { 0x10 } "Enter" { 0x0D } "Delete" { 0x2E } "Home" { 0x24 }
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
if ($script:failed) { throw "$($script:failed) checks failed" }
