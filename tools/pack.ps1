# Puts what a release consists of into the folder `release`.
param([string]$Exe = "target/release/AstroFiles.exe")
$ErrorActionPreference = "Stop"

$text = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Resolve-Path $Exe)))
if ($text -match "(?i)vcruntime140\.dll") { throw "The C runtime isn't built into the program" }

$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$notes = (Get-Content CHANGELOG.md -Raw) -split "(?m)^## " | Where-Object { $_ -match "^$([regex]::Escape($version))\s" }
if (-not $notes) { throw "CHANGELOG.md says nothing about $version" }

Remove-Item -Recurse -Force release -ErrorAction SilentlyContinue
New-Item -ItemType Directory release/AstroFiles | Out-Null
Copy-Item $Exe release/AstroFiles.exe
# The same program, which installs itself when it has this name.
Copy-Item $Exe release/AstroFiles-Setup.exe
Copy-Item $Exe, LICENSE, THIRD-PARTY.md, README.md, assets/fonts/Inter-LICENSE.txt, assets/fonts/Icons-LICENSE.txt release/AstroFiles
Compress-Archive release/AstroFiles release/AstroFiles-windows-x64.zip
Remove-Item -Recurse release/AstroFiles
Get-FileHash release/AstroFiles-Setup.exe, release/AstroFiles.exe, release/AstroFiles-windows-x64.zip -Algorithm SHA256 |
    ForEach-Object { "$($_.Hash.ToLower())  $(Split-Path $_.Path -Leaf)" } | Set-Content release/SHA256SUMS.txt
$notes -replace "^\S+\s+", "" | Set-Content release/notes.md
$version | Set-Content -NoNewline release/version.txt
Get-ChildItem release | Format-Table Name, Length
Get-Content release/SHA256SUMS.txt
