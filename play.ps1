# Opens the launcher of the port. Run setup.ps1 once before.
#   .\play.ps1                     everything on
#   .\play.ps1 -NoExtras           the speed and picture fixes alone (PLAY-NO-EXTRAS.bat does the same)
#   .\play.ps1 -Processor safe     how much of the processor work runs this time: auto, safe or off
#   .\play.ps1 -ShowOnly           starts nothing, only says what would be used
param([switch]$NoExtras, [ValidateSet('', 'auto', 'safe', 'off')][string]$Processor = '', [switch]$ShowOnly)
$ErrorActionPreference = 'Stop'
$port = Join-Path $PSScriptRoot 'port'; $home6 = Join-Path $port 'tequila-sunrise'; $pack = Join-Path $port 'native\render.pack'
if (-not $ShowOnly) {
    foreach ($f in 'tequila.exe', 'tequila-launcher.exe', 'native\render.pack') { if (-not (Test-Path -LiteralPath (Join-Path $port $f))) { "Missing: port\$f. Run setup.ps1 first (INSTALL.md)."; exit 4 } }
    if (Get-Process tequila, tequila-launcher -ErrorAction SilentlyContinue) { 'The game or a launcher of Tequila is already open. Close it first.'; exit 3 }
}

# What is switched on: the list in switches.txt, and behind it what fits this card and PC (a later line goes before an earlier one).
. (Join-Path $PSScriptRoot 'tools\pick-card.ps1')
$picks = Get-CardPicks (Get-PcFacts)
$text = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'switches.txt')).TrimEnd()
# (Our programs were made out of the very pack that lies in port\native. With another pack they stay out until setup.ps1 has run again.)
$madeOf = Join-Path $home6 'programs\make-programs.log'; $fits = $false
if ((Test-Path -LiteralPath $madeOf) -and (Test-Path -LiteralPath $pack)) {
    $fits = "$(Get-Content -LiteralPath $madeOf -TotalCount 1)" -match '^made of a pack of (\d+) bytes' -and [long]$Matches[1] -eq (Get-Item -LiteralPath $pack).Length
}
if (-not $fits) {
    $text = $text -replace '(?m)^LARP_PC_RENDER_SWAP\s*=.*$', '# (our programs for the graphics card are not there, or made out of another pack: run setup.ps1 again)'
    'NOTE: our programs for the graphics card are left out. Run setup.ps1 again to get them.'
}
$text += "`r`n`r`n[always]`r`n# Chosen for this PC by tools\pick-card.ps1`r`n"
foreach ($k in $picks.Set.Keys) { if ($null -ne $picks.Set[$k]) { $text += "$k = $($picks.Set[$k])`r`n" } else { $text = $text -replace "(?m)^$k\s*=.*\r?\n", '' } }
if (-not $picks.Can['SixthThread']) { $text += "LARP_X_MORE_RECORDERS = 0`r`n" }
foreach ($b in 'SELF', 'TUNE') { $text += "LARP_X_$($b)_BOOK = {home}\logs\$($b.ToLower())-book$($picks.Can['Book']).txt`r`n" }
if ($Processor) { $text += "LARP_X_PROCESSOR = $Processor`r`n" }
$why = $picks.Why | ForEach-Object { "chosen for this PC: $_" }; $why
"extras: $(if ($NoExtras) { 'off' } else { 'on' })"
if ($ShowOnly) { ''; $text; exit 0 }
$null = New-Item -ItemType Directory -Force (Join-Path $home6 'logs'), (Join-Path $port 'logs')
$why | Out-File -LiteralPath (Join-Path $port 'logs\chosen.txt') -Encoding utf8
[IO.File]::WriteAllText((Join-Path $home6 'switches.txt'), $text, (New-Object Text.UTF8Encoding $false))
$off = Join-Path $home6 'no-extras.txt'
if ($NoExtras) { Set-Content -LiteralPath $off 'Achievements, story outfits, fairer races and the story watcher are off while this file is here.' -Encoding Ascii } elseif (Test-Path -LiteralPath $off) { Remove-Item -LiteralPath $off }

# A copy of the saves before every start (the last ten).
$saves = Join-Path $port 'data\7952987A\saves'
if (Test-Path -LiteralPath $saves) {
    $copies = Join-Path $port 'save-copies'; $null = New-Item -ItemType Directory -Force $copies
    Copy-Item -LiteralPath $saves (Join-Path $copies (Get-Date -Format 'yyyy-MM-dd_HH-mm-ss')) -Recurse
    Get-ChildItem -LiteralPath $copies -Directory | Where-Object Name -Match '^\d{4}-\d\d-\d\d_\d\d-\d\d-\d\d$' | Sort-Object Name -Descending | Select-Object -Skip 10 | Remove-Item -Recurse -Force
}
# (Nothing left over from another start.)
Get-ChildItem Env: | Where-Object Name -Match '^(LARP|TEQUILA)_' | ForEach-Object { Remove-Item "Env:$($_.Name)" }
Start-Process -FilePath (Join-Path $port 'tequila-launcher.exe') -WorkingDirectory $port
