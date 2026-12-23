# Runs AstroFiles on a real Windows desktop: drives it with the keyboard,
# checks the result on disk and takes screenshots. Used by the CI.
param([string]$Exe, [string]$Demo, [string]$Out, [string[]]$ExeArgs = @())
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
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
function Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 1200 }
function Check($what, $good) {
    if ($good) { Write-Host "ok    $what" } else { Write-Host "FAIL  $what"; $script:failed++ }
}

$work = Join-Path $config "work"
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory $work | Out-Null
"hello" | Set-Content (Join-Path $work "first.txt")
"bye" | Set-Content (Join-Path $work "second.txt")

$app = Start-App '{"language":"en","theme":"Dark","window":[1280,800]}' $work
Keys "^+n"; Keys "made"; Keys "{ENTER}"
Check "new folder" (Test-Path (Join-Path $work "made"))
Keys "first"; Keys "^c"; Keys "^v"
Check "copy and paste" (Test-Path (Join-Path $work "first (2).txt"))
Check "the clipboard holds a file" ([System.Windows.Forms.Clipboard]::ContainsFileDropList())
Keys "^z"
Check "undo" (-not (Test-Path (Join-Path $work "first (2).txt")))
Start-Sleep 1
Keys "second"; Keys "{DELETE}"; Shot "delete"; Keys "{ENTER}"; Start-Sleep 1
Check "recycle bin: gone from the folder" (-not (Test-Path (Join-Path $work "second.txt")))
$bin = (New-Object -ComObject Shell.Application).NameSpace(10).Items() | ForEach-Object Name
Check "recycle bin: is in the bin" ($bin -match "^second")
Check "still running" (-not $app.HasExited)
Write-Host ("memory: {0:n0} MB" -f ((Get-Process -Id $app.Id).PrivateMemorySize64 / 1MB))
Keys "^w"; Start-Sleep 1
Check "closes" ((Get-Process -Id $app.Id -ErrorAction SilentlyContinue) -eq $null)

foreach ($shot in @(
        @("list-dark", "en", "Dark", "List", "Documents"),
        @("grid-light", "en", "Light", "Grid", "Pictures\Travel"),
        @("list-es", "es", "Light", "List", "Documents"),
        @("grid-ja", "ja", "Dark", "Grid", "Pictures\Travel"))) {
    $name, $language, $theme, $view, $folder = $shot
    $settings = "{`"language`":`"$language`",`"theme`":`"$theme`",`"view`":`"$view`",`"window`":[1280,800]}"
    $app = Start-App $settings (Join-Path $Demo $folder)
    Keys "{HOME}"; Start-Sleep 2; Shot $name
    Stop-Process -Id $app.Id
    Start-Sleep 1
}
if ($script:failed) { throw "$($script:failed) checks failed" }
