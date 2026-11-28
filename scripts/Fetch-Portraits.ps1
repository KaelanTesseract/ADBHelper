# Downloads the hero portraits from github.com/arnecls/afjk-characters into
# target/assets/portraits for the installer. Files are named by the hero key
# ("Elijah & Lailah.png" -> "elijahlailah.png"), as ADBHelper looks them up.
# The pictures are not kept in this repository.
param([string]$Destination = 'target/assets/portraits')

$ErrorActionPreference = 'Stop'
$listing = 'https://api.github.com/repos/arnecls/afjk-characters/contents/site/assets/portraits'
$raw = 'https://raw.githubusercontent.com/arnecls/afjk-characters/main/site/assets/portraits/'
New-Item -ItemType Directory -Path $Destination -Force | Out-Null
$headers = @{ 'User-Agent' = 'ADBHelper-release-build' }
if ($env:GITHUB_TOKEN) { $headers['Authorization'] = "Bearer $env:GITHUB_TOKEN" }
# Windows PowerShell 5.1 passes the whole JSON array as one pipeline object, so iterate with foreach.
$entries = Invoke-RestMethod -Uri $listing -Headers $headers
$files = foreach ($entry in $entries) {
    if ($entry.type -eq 'file' -and $entry.name -like '*.png') { $entry }
}
$count = 0
foreach ($file in $files) {
    $key = ($file.name -replace '\.png$', '').ToLowerInvariant() -replace '[^a-z0-9]', ''
    $target = Join-Path $Destination "$key.png"
    $url = $raw + [uri]::EscapeDataString($file.name)
    Invoke-WebRequest -Uri $url -Headers $headers -OutFile $target -UseBasicParsing
    $count++
}
if ($count -lt 100) { throw "Only $count hero portraits were downloaded." }
# Faction symbols for the Hero Box picture, from the same collection.
$factions = Join-Path $Destination 'factions'
New-Item -ItemType Directory -Path $factions -Force | Out-Null
foreach ($faction in 'lightbearer', 'mauler', 'wilder', 'graveborn', 'celestial', 'hypogean', 'dimensional') {
    $url = "https://raw.githubusercontent.com/arnecls/afjk-characters/main/site/assets/icons/factions/$faction.png"
    Invoke-WebRequest -Uri $url -Headers $headers -OutFile (Join-Path $factions "$faction.png") -UseBasicParsing
}
# Class symbols.
$classes = Join-Path $Destination 'classes'
New-Item -ItemType Directory -Path $classes -Force | Out-Null
foreach ($class in 'mage', 'marksman', 'rogue', 'support', 'tank', 'warrior') {
    $url = "https://raw.githubusercontent.com/arnecls/afjk-characters/main/site/assets/icons/class/$class.png"
    Invoke-WebRequest -Uri $url -Headers $headers -OutFile (Join-Path $classes "$class.png") -UseBasicParsing
}
Write-Host "$count hero portraits in $Destination"
