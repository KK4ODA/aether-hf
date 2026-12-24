# The screening record for ARSFI on one frozen build, unattended on HAM-MiniPC (Windows
# PowerShell 5.1). The live gateway must be stopped first: batch.py refuses to start a daemon
# beside it. Order and rules were fixed before any run (2026-12-24, thread "Submit Aether to
# ARSFI"): a clean check (one trial each way, not scored), the speed screen (45 trials), the
# weak screen (MPG and MPP, 5 trials each), and only if it passes, trials 6 to 20 of each (our
# own Path B-sized check), then five WGN trials at 0 dB. A miss stops the run: nothing is fixed
# and run again inside the record.
#
#   powershell -ExecutionPolicy Bypass -File bench\arsfi\wle\submission.ps1
param(
    [string]$Version = "0.3.0-beta.26",
    [string]$ExeSha256 = "70dc396724d08ce352e2b89d9638590556b949816f061063dd559ddec0f847f8",
    [string]$Prefix = "sub26"
)
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
Set-Location $repo
$home_ = "C:\Dev\AetherBench\arsfi-wle\daemons\$Version"
$exe = Join-Path $home_ "aetherd.exe"
if (-not (Test-Path $exe)) {
    New-Item -ItemType Directory -Force $home_ | Out-Null
    $zip = Join-Path $home_ "aetherd.zip"
    $url = "https://github.com/KK4ODA/aether-hf/releases/download/v$Version/aetherd-$Version-x86_64-pc-windows-msvc.zip"
    Invoke-WebRequest -UseBasicParsing $url -OutFile $zip
    Expand-Archive -Force $zip $home_
    Get-ChildItem -Recurse $home_ -Filter aetherd.exe | Select-Object -First 1 | Move-Item -Destination $exe -Force
}
$got = (Get-FileHash -Algorithm SHA256 $exe).Hash.ToLower()
if ($got -ne $ExeSha256) { throw "aetherd.exe is $got, not the frozen build $ExeSha256" }
"daemon $Version $got" | Write-Host

function Batch([string]$name, [string[]]$rest) {
    $args_ = @("run", "python", "bench/arsfi/wle/batch.py", "run") + $rest + @("--batch", "$Prefix-$name", "--daemon", $exe)
    & python -m uv @args_
    if ($LASTEXITCODE -ne 0) { throw "batch $name stopped ($LASTEXITCODE)" }
}
function Verdict([string]$name, [string]$points, [int]$trials, [string[]]$more = @()) {
    $csv = "bench\arsfi\runs\wle-auto\$Prefix-$name\results.csv"
    & python -I bench\arsfi\wle\verdict.py $csv $points --trials $trials @more | Write-Host
    return $LASTEXITCODE
}
$templates = "C:\Dev\AetherBench\arsfi-wle\auto\templates"
foreach ($size in 120000, 32000) {
    if (-not (Test-Path "$templates\b-$size")) {
        & python -m uv run python bench/arsfi/wle/batch.py compose $size --sender b
        if ($LASTEXITCODE -ne 0) { throw "template b-$size not made" }
    }
}
Batch "check" @("WGN+30", "--trials", "2")
if ((Verdict "check" "WGN+30" 2 @("--need-delivered")) -ne 0) { Write-Host "clean check: not both delivered; stopping"; exit 2 }
Batch "speed" @("A")
if ((Verdict "speed" "A" 5) -ne 0) { Write-Host "speed screen fails; stopping"; exit 3 }
Batch "weak" @("MPG+0,MPP+0", "--trials", "5")
if ((Verdict "weak" "MPG+0,MPP+0" 5) -ne 0) { Write-Host "weak screen fails; stopping"; exit 4 }
Batch "weak" @("MPG+0,MPP+0", "--trials", "20")
Verdict "weak" "MPG+0,MPP+0" 20 | Out-Null
Batch "wgn0" @("WGN+0", "--trials", "5")
Verdict "wgn0" "WGN+0" 5 | Out-Null
Write-Host "the screening record is complete"
