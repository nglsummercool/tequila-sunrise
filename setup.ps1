# Builds the port on your PC and puts it into the folder `port`. Nothing of your game, your saves or your Tequila is changed.
#   .\setup.ps1 -Game "D:\Games\My game"
# -Game     the folder of your own copy of the game (version 1.0.2.1)
# -Tequila  the folder of your Tequila, if you have one: its saves, DLSS and Streamline are copied from there. The release itself is always fetched from Tequila's own page.
# -Data     the folder with your saves (the one that has 7952987A in it, the game's own number). They are COPIED. Without it Tequila's usual places are looked at.
# -Card     only if the wrong card is found: 50 for RTX 50, 40 for RTX 20 to 40
# -Threads  how many threads make the card's programs (without it: two fewer than your processor has)
# -Fast     links in minutes instead of a long time; the game runs a little slower
param([Parameter(Mandatory)][string]$Game, [string]$Tequila = '', [string]$Data = '', [ValidateSet('', '40', '50')][string]$Card = '', [int]$Threads = 0, [switch]$Fast)
$ErrorActionPreference = 'Stop'
$commit = 'e5ae11a553eb8b06925acf306d99958245f9bce5'
$zipFrom = 'https://github.com/recompdev/tequila/releases/download/v1.0.0/tequila-win64.zip'; $zipSum = 'fa83e5d848ab4515a8db3a1ff28c05edd40586eb131fa777269af8dbef4d3111'
$port = Join-Path $PSScriptRoot 'port'; $source = Join-Path $PSScriptRoot 'source'; $triple = 'x86_64-pc-windows-msvc'; $who = '7952987A'
function Stop-Here([string]$why) { Write-Host "STOPPED: $why" -ForegroundColor Yellow; exit 1 }
function Invoke-Tool([string]$what, [scriptblock]$run) {
    Write-Host "== $what"
    $was = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    & $run
    $code = $LASTEXITCODE; $ErrorActionPreference = $was
    if ($code -ne 0) { Stop-Here "$what ended with code $code. What it said is above." }
}

# 1. What has to be there.
if (Get-Process tequila, tequila-launcher -ErrorAction SilentlyContinue) { Stop-Here 'the game or a launcher of Tequila is running. Close it first.' }
$Game = $Game.TrimEnd('\')
if (-not (Test-Path -LiteralPath $Game -PathType Container)) { Stop-Here "there is no folder $Game" }
if ($Tequila) { $Tequila = $Tequila.TrimEnd('\'); if (-not (Test-Path -LiteralPath $Tequila -PathType Container)) { Stop-Here "there is no folder $Tequila" } }
foreach ($t in 'git', 'cargo') { if (-not (Get-Command $t -ErrorAction SilentlyContinue)) { Stop-Here "$t is not installed (INSTALL.md, step 1)." } }
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vs = if (Test-Path -LiteralPath $vswhere) { & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
if (-not $vs) { Stop-Here 'the C++ build tools of Visual Studio 2022 are not installed (INSTALL.md, step 1).' }
$dxc = Get-ChildItem -Path (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin\*\x64\dxc.exe') -ErrorAction SilentlyContinue | Sort-Object FullName -Descending |
    Where-Object { (Test-Path -LiteralPath (Join-Path $_.DirectoryName 'dxcompiler.dll')) -and (Test-Path -LiteralPath (Join-Path $_.DirectoryName 'dxil.dll')) } | Select-Object -First 1 -ExpandProperty FullName
if (-not $dxc) { Stop-Here 'the Windows SDK with its shader compiler (dxc.exe) was not found. It comes with "Desktop development with C++" (INSTALL.md, step 1).' }
. (Join-Path $PSScriptRoot 'tools\pick-card.ps1')
$pc = Get-PcFacts
if (-not $Card) {
    if (-not $pc.Card) { Stop-Here 'no NVIDIA card was found. This port is for NVIDIA RTX cards (README.md, "Which cards"). If you do have one, say -Card 50 or -Card 40.' }
    if ($pc.Card -notmatch 'RTX') { Stop-Here "$($pc.Card) cannot run it: RTX cards only (README.md, `"Which cards`")." }
    $Card = if ($pc.Card -match 'RTX\s+50\d\d|Blackwell') { '50' } else { '40' }
}
# (What Tequila calls these cards: groups of 32 threads, numbers of 16 bits, and what only the newest ones have.)
$kind = if ($Card -eq '50') { 'nvidia-32+half+blackwell' } else { 'nvidia-32+half' }

# 2. The official Tequila: its launcher, and what else the port leaves as it is.
$official = Join-Path $PSScriptRoot 'official'
if (-not (Test-Path -LiteralPath (Join-Path $official 'tequila.exe'))) {
    Write-Host '== fetching the official release of Tequila 1.0.0 (76 MB)'
    $zip = Join-Path $PSScriptRoot 'tequila-win64.zip'
    if (-not (Test-Path -LiteralPath $zip)) {
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -UseBasicParsing -Uri $zipFrom -OutFile $zip
    }
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $zipSum) { Stop-Here "$zip is not the release this was made for. Delete it and run this again." }
    Expand-Archive -LiteralPath $zip -DestinationPath $official -Force
    if (-not (Test-Path -LiteralPath (Join-Path $official 'tequila.exe'))) {
        $in = Get-ChildItem -LiteralPath $official -Recurse -Filter tequila.exe | Select-Object -First 1
        if (-not $in) { Stop-Here 'the release has no tequila.exe' }
        Get-ChildItem -LiteralPath $in.DirectoryName -Force | Move-Item -Destination $official -Force
    }
}
$core = Join-Path $official 'D3D12\D3D12Core.dll'
if (-not (Test-Path -LiteralPath $core)) { Stop-Here 'the release has no D3D12\D3D12Core.dll' }

# 3. Tequila's source at the version this was made for, and our changes on top.
if (-not (Test-Path -LiteralPath (Join-Path $source '.git'))) { Invoke-Tool 'fetching the source of Tequila' { git -c core.autocrlf=false clone https://github.com/recompdev/tequila.git $source } }
Invoke-Tool 'the version this was made for' { git -C $source -c core.autocrlf=false checkout --quiet --force $commit }
Invoke-Tool 'nothing left of an earlier try' { git -C $source clean -fdq -e target -e native/target }
Invoke-Tool 'our changes' { git -C $source apply --whitespace=nowarn (Join-Path $PSScriptRoot 'patches\tequila.patch') }
Copy-Item -Path (Join-Path $PSScriptRoot 'new\*') -Destination $source -Recurse -Force

# 4. The library, the program that carries it, and what makes the card's programs.
cmd /c "`"$(Join-Path $vs 'VC\Auxiliary\Build\vcvars64.bat')`" >nul 2>&1 && set" | ForEach-Object { if ($_ -match '^([^=]+)=(.*)$') { Set-Item -Path "Env:$($Matches[1])" -Value $Matches[2] } }
$built = Join-Path $source 'target\port'; $null = New-Item -ItemType Directory -Force $built
$env:RUSTFLAGS = '-C target-cpu=x86-64-v3'; $env:DXC = $dxc
$env:CARGO_PROFILE_RELEASE_LTO = if ($Fast) { 'off' } else { 'fat' }
function Build([string]$dir, [string]$what, [string]$to, [string]$say) {
    Write-Host "== building $say"
    $env:CARGO_TARGET_DIR = Join-Path $built $to; $said = Join-Path $built "$to.log"; $code = 1
    Push-Location $dir
    try {
        # (A virus scanner now and then holds a file the C compiler has just written, error C1056. What is built stays, so another try goes on from there.)
        foreach ($try in 1..8) {
            cmd /c "cargo build --release --locked $what --target $triple 2>&1" | Tee-Object -FilePath $said | Where-Object { $_ -match '^\s*(error|Finished)' }
            $code = $LASTEXITCODE
            if ($code -eq 0 -or -not (Select-String -LiteralPath $said -Pattern 'C1056', 'being used by another process', 'os error 32' -Quiet)) { break }
            Write-Host "== another program held a file; going on (try $($try + 1))" -ForegroundColor Yellow
            Start-Sleep -Seconds 2
        }
    } finally { Pop-Location }
    if ($code -ne 0) { Stop-Here "the build ended with code $code. What it said is in $said." }
}
Build (Join-Path $source 'native') '-p tequila-game --lib' 'native' 'the library (this takes a while)'
Build (Join-Path $source 'native') '-p tequila-game --bin tequila-native' 'native' 'its start program'
$parts = Join-Path $built 'parts'; $null = New-Item -ItemType Directory -Force $parts
Copy-Item (Join-Path $built "native\$triple\release\tequila-native.exe"), (Join-Path $built "native\$triple\release\tequila_native.dll") $parts -Force
$env:TEQUILA_NATIVE_DIR = $parts; $env:TEQUILA_NATIVE_D3D12 = $core
# (The official program carries a list of the game's pipelines, numbers only. Without it the first session stutters. It writes the list out itself.)
$list = Join-Path $built 'carried.pipelines'
if (-not (Test-Path -LiteralPath $list)) {
    $work = Join-Path $built 'list'; $null = New-Item -ItemType Directory -Force $work
    $was = $ErrorActionPreference; $ErrorActionPreference = 'Continue'
    $env:LARP_DATA_DIR = Join-Path $work 'data'; $env:LARP_CACHE_DIR = Join-Path $work 'cache'
    & (Join-Path $official 'tequila.exe') pipeline-list (Join-Path $work 'official.pipelines') *> (Join-Path $work 'said-1.txt')
    & (Join-Path $official 'tequila.exe') pipeline-list --carry $list (Join-Path $work 'official.pipelines') *> (Join-Path $work 'said-2.txt')
    Remove-Item Env:LARP_DATA_DIR, Env:LARP_CACHE_DIR; $ErrorActionPreference = $was
}
if (Test-Path -LiteralPath $list) { $env:TEQUILA_NATIVE_LIST = $list } else { Write-Host 'NOTE: the list of pipelines could not be taken from the official program. The first session will stutter more.' -ForegroundColor Yellow }
Build $source '-p larp --features native-pack' 'main' 'tequila.exe'
Build $source '-p larp-pack' 'pack' 'what makes the programs for your card'

# 5. The folder it is played from.
$home6 = Join-Path $port 'tequila-sunrise'
$null = New-Item -ItemType Directory -Force $port, (Join-Path $port 'native'), (Join-Path $port 'logs'), (Join-Path $port 'cache'), (Join-Path $port 'data'), (Join-Path $home6 'logs')
Get-ChildItem -LiteralPath $official | Where-Object Name -notin 'tequila.exe', 'native' | Copy-Item -Destination $port -Recurse -Force
Copy-Item -LiteralPath (Join-Path $built "main\$triple\release\tequila.exe") $port -Force
foreach ($d in 'dlss', 'streamline') {
    $from = @($(if ($Tequila) { $Tequila; Join-Path $Tequila 'native' }), (Join-Path $Game 'bin')) | Where-Object { $_ } | ForEach-Object { Join-Path $_ $d } | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if ($from -and -not (Test-Path -LiteralPath (Join-Path $port $d))) { Copy-Item -LiteralPath $from (Join-Path $port $d) -Recurse }
}

# 6. The programs for the graphics card: made here, out of your own copy of the game.
$pack = Join-Path $port 'native\render.pack'; $mark = Join-Path $port 'native\render.pack.made-for'
$maker = Join-Path $built "pack\$triple\release\make-pack.exe"; $is = "$kind $((Get-FileHash -LiteralPath $maker -Algorithm SHA256).Hash)"
if (-not (Test-Path -LiteralPath $pack) -or -not (Test-Path -LiteralPath $mark) -or (Get-Content -LiteralPath $mark -Raw).Trim() -ne $is) {
    if ($Threads -le 0) { $Threads = [math]::Max(2, [Environment]::ProcessorCount - 2) }
    Write-Host "== making the programs for your card ($kind) with $Threads threads. 10 to 40 minutes"
    $new = "$pack.new"; $said = Join-Path $port 'logs\make-pack.txt'
    cmd /c "`"$maker`" `"$Game`" `"$new`" --card $kind --threads $Threads > `"$said`" 2>&1"
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $new)) { Stop-Here "the card's programs could not be made. What it said is in $said." }
    Move-Item -LiteralPath $new $pack -Force; Set-Content -LiteralPath $mark $is -Encoding Ascii
}
Write-Host '== our own changes to them (about a minute)'
& "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'programs\make-programs.ps1') -Pack $pack -Dxc (Join-Path (Split-Path $dxc) 'dxcompiler.dll') -To (Join-Path $home6 'programs')
if ($LASTEXITCODE -ne 0) { Write-Host 'NOTE: some programs could not be made, see above. The game runs without them, with less of the gain on the graphics card.' -ForegroundColor Yellow }
# (Four whole programs of ours that bind something else than the pack's. Their sources: programs\own\source, and shaders\replace of Tequila's source.)
Copy-Item -Path (Join-Path $PSScriptRoot 'programs\own\*.own.*') -Destination (Join-Path $home6 'programs') -Force

# 7. Your saves (a copy, once) and the launcher's settings (once).
$to = Join-Path $port "data\$who"
if (-not (Test-Path -LiteralPath $to)) {
    $places = if ($Data) { @($Data) } else { @($(if ($Tequila) { Join-Path $Tequila 'data' }), (Join-Path $Game 'data'), (Join-Path $env:LOCALAPPDATA 'larp\data')) }
    $from = $places | Where-Object { $_ } | ForEach-Object { Join-Path $_ $who } | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
    if ($from) { Write-Host '== copying your saves and settings'; Copy-Item -LiteralPath $from $to -Recurse }
    else { Write-Host 'NOTE: no saves were found. The launcher can take them over, or run this again with -Data.' -ForegroundColor Yellow }
}
$config = Join-Path $port 'launcher-config.json'
if (-not (Test-Path -LiteralPath $config)) {
    $c = [ordered]@{
        paths = [ordered]@{ gameDir = $Game; larpExe = (Join-Path $port 'tequila.exe'); dataDir = (Join-Path $port 'data'); cacheDir = (Join-Path $port 'cache') }
        launch = [ordered]@{ engine = 'native' }
    }
    [IO.File]::WriteAllText($config, ($c | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))
}
foreach ($d in 'dlss', 'streamline') { if (-not (Test-Path -LiteralPath (Join-Path $port $d))) { Write-Host "NOTE: there is no $d yet. Get it on the Runtimes page of the launcher." -ForegroundColor Yellow } }
if ($pc.MappedMiB -ge 0 -and $pc.MappedMiB -le 256) { Write-Host 'NOTE: Resizable BAR is off, or this card has none. Tequila 1.0.0 then starts its older engine, and this port changes nothing there. RTX 30 and newer: switch it on in the BIOS, together with "Above 4G Decoding".' -ForegroundColor Yellow }
Write-Host ''
Write-Host 'DONE. Start with PLAY.bat, or with PLAY-NO-EXTRAS.bat for the speed and picture fixes alone. The first start prepares shaders for a while, once.' -ForegroundColor Green
