# Picks what depends on the card and the PC, once, before the game starts. It only reads and answers.
# Used by play.ps1:   . (Join-Path $PSScriptRoot 'tools\pick-card.ps1');  $pc = Get-PcFacts;  $picks = Get-CardPicks $pc
# No choice goes by the card's name, but one: whether it is the card our parts were measured on (else they take turns and the card itself decides).
# On the PC all of this was tuned on (RTX 5080 with 16 GB, 16 cores, 64 GB, 2560x1440) every value is the one it was tuned with.

function Get-PcFacts {
    $f = [ordered]@{ Card = ''; CardMiB = 0; Driver = ''; MappedMiB = -1; Cores = 0; Logical = [Environment]::ProcessorCount; RamGiB = 0.0; Build = [Environment]::OSVersion.Version.Build; Width = 0; Height = 0; Laptop = $false }
    # The NVIDIA card with the most memory. (-1: not known. nvidia-smi comes with the driver.)
    $smi = Join-Path $env:SystemRoot 'System32\nvidia-smi.exe'
    if (Test-Path -LiteralPath $smi) {
        try {
            $rows = @(& $smi '--query-gpu=index,name,memory.total,driver_version' '--format=csv,noheader,nounits' | Where-Object { $_ -match '^\s*\d+\s*,' } | ForEach-Object {
                $p = $_ -split '\s*,\s*'; [pscustomobject]@{ I = [int]$p[0]; Name = $p[1]; MiB = [int]$p[2]; Driver = $p[3] } } | Sort-Object MiB -Descending)
            if ($rows) {
                $f.Card = $rows[0].Name; $f.CardMiB = $rows[0].MiB; $f.Driver = $rows[0].Driver
                $said = (& $smi '-q' '-d' 'MEMORY' '-i' "$($rows[0].I)") -join "`n"
                if ($said -match 'BAR1 Memory Usage\s+Total\s*:\s*(\d+) MiB') { $f.MappedMiB = [int]$Matches[1] }
            }
        } catch { }
    }
    try {
        $f.Cores = [int](Get-CimInstance Win32_Processor -ErrorAction Stop | Measure-Object NumberOfCores -Sum).Sum
        $f.RamGiB = [math]::Round((Get-CimInstance Win32_ComputerSystem -ErrorAction Stop).TotalPhysicalMemory / 1GB, 1)
        $f.Laptop = [bool](Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)
    } catch { }
    # The main screen in its own pixels, whatever Windows scales by.
    try {
        if (-not ('PickCard.Screen' -as [type])) {
            Add-Type -Namespace PickCard -Name Screen -MemberDefinition '[DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr w); [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr w, IntPtr d); [DllImport("gdi32.dll")] public static extern int GetDeviceCaps(IntPtr d, int i);'
        }
        $dc = [PickCard.Screen]::GetDC([IntPtr]::Zero)
        $f.Width = [PickCard.Screen]::GetDeviceCaps($dc, 118); $f.Height = [PickCard.Screen]::GetDeviceCaps($dc, 117)
        $null = [PickCard.Screen]::ReleaseDC([IntPtr]::Zero, $dc)
    } catch { }
    [pscustomobject]$f
}

# Set: names and values for the environment ($null: the line is left out, the program's own way). Can: what the start script asks before it sets a part. Why: for the log.
function Get-CardPicks($pc) {
    $set = [ordered]@{}; $can = [ordered]@{}; $why = [System.Collections.Generic.List[string]]::new()
    $why.Add("card: $(if ($pc.Card) { $pc.Card } else { 'no NVIDIA card found' }), $($pc.CardMiB) MiB, driver $($pc.Driver), $($pc.MappedMiB) MiB of it mapped; $($pc.Cores) cores, $($pc.Logical) processors, $($pc.RamGiB) GiB; screen $($pc.Width)x$($pc.Height); Windows build $($pc.Build)$(if ($pc.Laptop) { '; a laptop' })")

    # 1. The picture's size: the screen's, or the largest of the game's sizes that fits on it. (Not known: 2560x1440, as before.)
    $sizes = '5120x2160', '5120x1440', '3840x2400', '3840x2160', '3840x1600', '3840x1080', '3440x1440', '2880x1920', '2880x1800', '2560x1600', '2560x1440', '2560x1080', '2160x1440', '1920x1200', '1920x1080', '1680x1050', '1600x900', '1440x900', '1280x800', '1280x720'
    $size = '2560x1440'
    if ($pc.Width -gt 0) {
        $fits = @($sizes | Where-Object { $w, $h = $_ -split 'x'; [int]$w -le $pc.Width -and [int]$h -le $pc.Height } | Sort-Object { $w, $h = $_ -split 'x'; [int]$w * [int]$h } -Descending)
        if ($fits) { $size = $fits[0] }
    }
    $why.Add("screen $size (the picture's size is set in the launcher)")
    $high = [int](($size -split 'x')[1]); $wide = [int](($size -split 'x')[0])

    # 2. Memory of the card the processor writes in place. 256 MiB: Resizable BAR is off, or the card has none (RTX 20). Tequila 1.0.0 looks at that itself.
    if ($pc.MappedMiB -ge 0 -and $pc.MappedMiB -le 256) {
        $why.Add('RESIZABLE BAR IS OFF (or this card has none): Tequila starts its older engine then, and this port changes nothing there. RTX 30 and newer: switch it on in the BIOS, together with Above 4G Decoding')
    }

    # 3. The buffer for compute in front of geometry: 5 x 64 MiB. Under 9 GiB (cards of 8 GB) 5 x 32 (needs the mend in first.rs; without it: the same buffer, half used).
    $small = $pc.CardMiB -gt 0 -and $pc.CardMiB -lt 9216
    $set['LARP_X_FIRST'] = if ($small) { '32' } else { '1' }
    $why.Add("compute first: $(if ($small) { 'half the room, the card has under 9 GiB' } else { 'full room' })")
    # 5. Unpacked pieces kept in the PC's memory. The program takes less if less is free (system\warm.rs), but never under 768 MiB, which is too much for 16 GB.
    $set['LARP_INFLATE_CACHE_MB'] = if ($pc.RamGiB -ge 46) { '8192' } elseif ($pc.RamGiB -ge 28) { '4096' } else { $null }
    $why.Add("unpacked pieces: $(if ($set['LARP_INFLATE_CACHE_MB']) { "$($set['LARP_INFLATE_CACHE_MB']) MiB at the most" } else { 'the program''s own amount for this much memory' })")

    # 6. Threads. Six recording threads need 16 processors (the same line as in engine\threads.rs, default_workers).
    $can['SixthThread'] = $pc.Logical -ge 16
    $room = [math]::Max(0, [int][math]::Floor($pc.Cores / 2) - 2)
    $set['LARP_X_DRIVER_ROOM'] = if ($room -ge 2) { "$([math]::Min(6, $room))" } else { $null }
    $why.Add("threads: $(if ($can['SixthThread']) { 'six' } else { 'the game''s own five' }) that record, room for the driver's: $(if ($set['LARP_X_DRIVER_ROOM']) { "$($set['LARP_X_DRIVER_ROOM']) cores where a half is free" } else { 'the program''s own way' })")

    # 7. Our parts were measured on one card. On another they take turns with the old way for some minutes, and that card's own times decide; port\tequila-sunrise\logs keeps what they said.
    $can['Measured'] = $pc.Card -match 'RTX 5080$'
    if (-not $can['Measured']) {
        $set['LARP_X_SELF_TEST'] = 'first+stain+lights+maps+groups+glass+copies+firsts+light+seams+puddles+tick+places,40'
        $why.Add('our parts were never measured on this card: they take turns with the old way, and only what is not slower stays (LARP_X_SELF_TEST)')
    } else { $why.Add('the card our parts were measured on: all on, no turns') }
    # (What was learned on one card says nothing of another, and both books only tell drivers apart: each card has its own files.)
    $can['Book'] = if ($can['Measured']) { '' } else { '.' + (($pc.Card -replace '^NVIDIA (GeForce )?', '') -replace '[^A-Za-z0-9]+', '-').Trim('-') }
    [pscustomobject]@{ Set = $set; Can = $can; Why = $why }
}
