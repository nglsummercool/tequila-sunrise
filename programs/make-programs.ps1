<# make-programs.ps1 : makes our programs out of the render.pack on THIS PC and the file of our changes. Nothing is fetched and the pack is only read.
   powershell -ExecutionPolicy Bypass -File make-programs.ps1 -Pack <render.pack> -Dxc <dxcompiler.dll> [-To <folder>]
   dxcompiler.dll and dxil.dll: of a release of Microsoft's DirectXShaderCompiler (bin\x64).
   (-Against, -LikeAnother and -Edits are for our own tests.) #>
param([Parameter(Mandatory = $true)][string]$Pack, [string]$Dxc, [string]$To, [string]$Edits, [string]$Against, [string]$LikeAnother, [int]$Threads = 0)
$ErrorActionPreference = 'Stop'
if (-not $Edits) { $Edits = Join-Path $PSScriptRoot 'programs.edits' }
if (-not $To) { $To = Join-Path $PSScriptRoot 'programs' }
if (-not $Dxc) { $Dxc = Join-Path $PSScriptRoot 'dxcompiler.dll' }
foreach ($f in $Pack, $Dxc, $Edits) { if (-not (Test-Path -LiteralPath $f)) { Write-Host "Not found: $f"; exit 2 } }
if (-not [Environment]::Is64BitProcess) { Write-Host 'Start this with the 64-bit PowerShell.'; exit 2 }
if ($Threads -le 0) { $Threads = [Math]::Max(1, [Math]::Min(8, [Environment]::ProcessorCount - 1)) }
Add-Type -Path (Join-Path $PSScriptRoot 'make-programs.cs')
$full = { param($p) if ($p) { $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($p) } else { $null } }
$there = & $full $To; $note = Join-Path $there 'make-programs.log'
# What an earlier run made goes first: made of another pack it would not fit this one. A folder that is not this script's is left alone.
if (Test-Path -LiteralPath $there) {
    if (Test-Path -LiteralPath $note) {
        Get-ChildItem -LiteralPath $there, (Join-Path $there 'tune') -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^[0-9a-f]{16}\..+\.?(dxil|new)$|^[0-9a-f]{16}\.(lists|leads)$|^[0-9a-f]{16}\.\w+\.constants$' } | ForEach-Object { [IO.File]::Delete($_.FullName) }
    } elseif (Get-ChildItem -LiteralPath $there -Force | Select-Object -First 1) { Write-Host "$there is not empty and was not made by this script. Say another folder with -To."; exit 2 }
}
[void][IO.Directory]::CreateDirectory($there); [IO.File]::WriteAllText($note, "not finished`r`n")
$log = New-Object 'System.Collections.Generic.List[string]'
$like = $null; if ($LikeAnother) { $like = [IO.File]::ReadAllLines((& $full $LikeAnother)) }
$against_ = & $full $Against
$end = [Ours.Work]::Make((& $full $Dxc), (& $full $Pack), (& $full $Edits), $there, $against_, $like, $Threads, $log)
$of = Get-Item -LiteralPath $Pack
$log.Insert(0, ('made of a pack of {0} bytes from {1:u}: {2}' -f $of.Length, $of.LastWriteTimeUtc, $end))
[IO.File]::WriteAllLines($note, $log)
Write-Host $end
Write-Host ('What was left out, and why: ' + $note)
