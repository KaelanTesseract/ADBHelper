# Builds ADBHelper-Assets.tar: every picture the app shows (hero portraits,
# faction and class symbols, Comp Builder artifacts, units and bosses), the
# hero skills and the Dream Realm bosses from gacha.gg (plus the bosses only
# Yaphalla lists, with their hex pictures). Only the release build
# downloads them; users get them with the installer or the tar.
# Layout: portraits/, factions/, classes/, comp/artifacts/, comp/units/, hexes/heroes/, hexes/units/, comp/bosses/, comp/skills/, data/hero-skills.json, data/bosses.json, assets.json
param(
    [string]$Destination = 'target/assets',
    [Parameter(Mandatory = $true)][string]$Version
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

if (Test-Path -LiteralPath $Destination) { Remove-Item -LiteralPath $Destination -Recurse -Force }
New-Item -ItemType Directory -Path $Destination -Force | Out-Null

# Hero portraits, faction symbols, class symbols.
& ./scripts/Fetch-Portraits.ps1 -Destination (Join-Path $Destination 'portraits')
# Fetch-Portraits keeps factions/ and classes/ below its destination; move them up.
foreach ($sub in 'factions', 'classes') {
    $from = Join-Path $Destination "portraits/$sub"
    if (Test-Path -LiteralPath $from) { Move-Item -LiteralPath $from -Destination (Join-Path $Destination $sub) }
}

# Comp Builder pictures from the Drive list.
$ugc = Get-Content -LiteralPath 'assets/comp/ugc-files.json' -Raw | ConvertFrom-Json
foreach ($group in 'artifacts', 'units') {
    $dir = Join-Path $Destination "comp/$group"
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    foreach ($entry in $ugc.$group.PSObject.Properties) {
        $target = Join-Path $dir "$($entry.Name).png"
        $url = "https://drive.google.com/uc?export=download&id=$($entry.Value)"
        Invoke-WebRequest -Uri $url -OutFile $target -UseBasicParsing
    }
}

# Unit hex pictures from Yaphalla (yaphalla.com), see THIRD_PARTY.md:
# hexes/heroes/<hero id>.png and hexes/units/<key>.png.
$hexes = Get-Content -LiteralPath 'assets/comp/yaphalla-hexes.json' -Raw | ConvertFrom-Json
$hexBase = 'https://res.cloudinary.com/vvib7uec/image/upload/assets/images/hexes/'
foreach ($group in 'heroes', 'units') {
    $dir = Join-Path $Destination "hexes/$group"
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
    foreach ($entry in $hexes.$group.PSObject.Properties) {
        $target = Join-Path $dir "$($entry.Name).png"
        Invoke-WebRequest -Uri ($hexBase + $entry.Value) -OutFile $target -UseBasicParsing
    }
}

# Pictures cut from the game for ADBHelper (assets/comp/game), e.g. the
# season artifacts the official package does not have.
foreach ($group in 'artifacts', 'units') {
    $from = Join-Path 'assets/comp/game' $group
    if (Test-Path -LiteralPath $from) {
        Copy-Item -Path (Join-Path $from '*.png') -Destination (Join-Path $Destination "comp/$group") -Force
    }
}

# Hero skills and base stats from gacha.gg (written permission, see
# THIRD_PARTY.md): data/hero-skills.json and the skill icons in comp/skills/.
cargo run --release --locked --example fetch-hero-skills -- $Destination
if ($LASTEXITCODE -ne 0) { throw 'fetch-hero-skills failed.' }
$skills = Get-Content -LiteralPath (Join-Path $Destination 'data/hero-skills.json') -Raw | ConvertFrom-Json
$withSkills = @($skills.heroes.PSObject.Properties | Where-Object { @($_.Value.skills).Count -gt 0 }).Count
if ($withSkills -lt 120) { throw "Only $withSkills heroes have skills in data/hero-skills.json (at least 120 expected)." }

# Dream Realm bosses from gacha.gg (written permission) plus those only
# Yaphalla lists (maintainer's exception), see THIRD_PARTY.md:
# data/bosses.json with names, groups, source and skills (gacha.gg Hell skills,
# else Yaphalla's), pictures in comp/bosses/.
cargo run --release --locked --example fetch-bosses -- $Destination
if ($LASTEXITCODE -ne 0) { throw 'fetch-bosses failed.' }
$bosses = Get-Content -LiteralPath (Join-Path $Destination 'data/bosses.json') -Raw | ConvertFrom-Json
$bossCount = @($bosses.bosses).Count
if ($bossCount -lt 8) { throw "Only $bossCount bosses in data/bosses.json (at least 8 expected)." }
$bossesWithSkills = @($bosses.bosses | Where-Object { @($_.skills).Count -gt 0 }).Count
if ($bossesWithSkills -lt 20) { throw "Only $bossesWithSkills bosses have skills in data/bosses.json (at least 20 expected)." }

# Every picture must be a real image (PNG or WebP), never an HTML error page.
# The bytes stay as downloaded: many portraits are WebP although they are
# named .png, and the app opens pictures by their content (assets::open_image).
# The only other files are the data/*.json files checked above.
$root = (Resolve-Path -LiteralPath $Destination).Path
$files = [ordered]@{}
foreach ($file in Get-ChildItem -LiteralPath $root -Recurse -File | Sort-Object FullName) {
    $bytes = [System.IO.File]::ReadAllBytes($file.FullName)
    $relative = ($file.FullName.Substring($root.Length).TrimStart([char]92, [char]47)).Replace([string][char]92, '/')
    $data = $relative -like 'data/*.json'
    $png = $bytes.Length -ge 8 -and $bytes[0] -eq 0x89 -and $bytes[1] -eq 0x50 -and $bytes[2] -eq 0x4E -and $bytes[3] -eq 0x47
    $webp = $bytes.Length -ge 12 -and [System.Text.Encoding]::ASCII.GetString($bytes, 0, 4) -eq 'RIFF' -and [System.Text.Encoding]::ASCII.GetString($bytes, 8, 4) -eq 'WEBP'
    if (-not ($png -or $webp -or $data)) { throw "$($file.FullName) is not an image." }
    $files[$relative] = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
}
$manifest = [ordered]@{ version = $Version; files = $files } | ConvertTo-Json -Depth 4
[System.IO.File]::WriteAllText((Join-Path $root 'assets.json'), $manifest, (New-Object System.Text.UTF8Encoding($false)))

New-Item -ItemType Directory -Path 'dist' -Force | Out-Null
$tar = Join-Path 'dist' 'ADBHelper-Assets.tar'
if (Test-Path -LiteralPath $tar) { Remove-Item -LiteralPath $tar -Force }
tar.exe -cf $tar -C $Destination .
if ($LASTEXITCODE -ne 0) { throw 'tar failed.' }
$hash = (Get-FileHash -LiteralPath $tar -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content -LiteralPath "$tar.sha256" -Value "$hash  ADBHelper-Assets.tar" -Encoding ascii
Write-Host "$($files.Count) files packed into $tar ($withSkills heroes with skills)"
