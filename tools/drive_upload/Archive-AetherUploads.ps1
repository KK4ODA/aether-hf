# Archive-AetherUploads.ps1
# Moves reviewed Aether session uploads from Google Drive to Dropbox.
#
# Needs Google Drive for desktop (My Drive shown as a drive letter) and Dropbox on this PC.
# Copies each upload zip the daily review has covered into
#   <drive>:\Users\Facundo\Dropbox (Personal)\Ham Radio\Software\Aether\Recordings\<yyyy-MM>\
# checks the copy by SHA-256, and only then deletes the original from Drive (with -Delete).
# Without -Delete it copies and checks, and says what it would delete.
#
# "Covered" means: the upload's name starts with its UTC stamp (20261216-073434Z ...) and that
# stamp is before the time in the name of the marker file "reviewed-through <stamp>.txt",
# which the review task renames after each run. No marker, nothing is archived.
#
# After that it asks the upload script which uploads are in Drive's trash, keeps those whose copy is
# in Dropbox, and asks (a Yes/No window) before deleting them for good. That needs the purge key
# (makePurgeKey in Code.gs) in purge-key.txt beside this script; without it the trash is left alone.
#
# Windows PowerShell 5.1. Run by hand:
#   powershell -ExecutionPolicy Bypass -File Archive-AetherUploads.ps1
#   powershell -ExecutionPolicy Bypass -File Archive-AetherUploads.ps1 -Delete

param(
    [switch]$Delete,
    [string]$Source,
    [string]$Destination,
    [string]$UploadUrl = 'https://script.google.com/macros/s/AKfycbw5KhON9utE7jinNxv4g0ndw3k9wyw9miUGAZwPqLhoqh2tNZDBst8CiewQc5Q87avCIg/exec'
)

$ErrorActionPreference = 'Stop'
$roots = Get-PSDrive -PSProvider FileSystem | ForEach-Object { $_.Root }

if (-not $Destination) {
    # Dropbox says where its personal folder is in info.json; else try the usual places.
    $tail = 'Ham Radio\Software\Aether\Recordings'
    $bases = @()
    foreach ($info in @("$env:LOCALAPPDATA\Dropbox\info.json", "$env:APPDATA\Dropbox\info.json")) {
        if (Test-Path -LiteralPath $info) {
            $j = Get-Content -LiteralPath $info -Raw | ConvertFrom-Json
            if ($j.personal) { $bases += $j.personal.path }
        }
    }
    $bases += Join-Path $env:USERPROFILE 'Dropbox (Personal)'
    $bases += $roots | ForEach-Object { Join-Path $_ 'Users\Facundo\Dropbox (Personal)' }
    $Destination = $bases | ForEach-Object { Join-Path $_ $tail } |
        Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
}
if (-not $Source) {
    $Source = $roots | ForEach-Object { Join-Path $_ 'My Drive\Aether HF uploads' } |
        Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
}
if (-not $Destination) { throw 'Dropbox Recordings folder not found. Give it with -Destination "<path>".' }
if (-not $Source) { throw 'Google Drive "My Drive\Aether HF uploads" not found (is Drive for desktop running?).' }

$log = Join-Path $Destination 'archive-log.txt'
function Say([string]$text) {
    $line = '{0:yyyy-MM-dd HH:mm:ss}  {1}' -f (Get-Date), $text
    Write-Output $line
    # Dropbox, or the file open in an editor, can hold the log for a moment.
    # Try again for about five seconds; a log line never stops the run.
    for ($try = 1; $try -le 25; $try++) {
        try { Add-Content -LiteralPath $log -Value $line -ErrorAction Stop; return }
        catch { Start-Sleep -Milliseconds 200 }
    }
    Write-Warning "Could not write to $log; the line above is not in the log."
}

function StampOf([string]$name) {
    if ($name -match '(\d{8}-\d{6})Z') {
        return [datetime]::ParseExact($Matches[1], 'yyyyMMdd-HHmmss',
            [Globalization.CultureInfo]::InvariantCulture)
    }
    return $null
}

$marker = Get-ChildItem -LiteralPath $Source -File -Filter 'reviewed-through *.txt' |
    ForEach-Object { StampOf $_.Name } | Where-Object { $_ } |
    Sort-Object -Descending | Select-Object -First 1
if (-not $marker) { Say "No reviewed-through marker in $Source; nothing archived."; return }

Say ("Run: source {0}, reviewed through {1:yyyy-MM-dd HH:mm}Z, delete {2}" -f $Source, $marker, [bool]$Delete)

$copied = 0; $deleted = 0; $problems = 0; $bytes = 0
$files = Get-ChildItem -LiteralPath $Source -File -Filter '*.zip' |
    Where-Object { $s = StampOf $_.Name; $s -and $_.Name -match '^\d{8}-\d{6}Z ' -and $s -lt $marker } |
    Sort-Object Name

foreach ($f in $files) {
    $month = (StampOf $f.Name).ToString('yyyy-MM')
    $dir = Join-Path $Destination $month
    if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir | Out-Null }
    $target = Join-Path $dir $f.Name
    try {
        $srcHash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash
        if (Test-Path -LiteralPath $target) {
            $dstHash = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash
            if ($dstHash -ne $srcHash) {
                Say "DIFFERENT copy already in Dropbox, left both: $($f.Name)"
                $problems++; continue
            }
        } else {
            $part = "$target.partial"
            Copy-Item -LiteralPath $f.FullName -Destination $part -Force
            $dstHash = (Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash
            if ($dstHash -ne $srcHash) {
                Remove-Item -LiteralPath $part -Force
                Say "COPY FAILED CHECK, original kept: $($f.Name)"
                $problems++; continue
            }
            Move-Item -LiteralPath $part -Destination $target
            $copied++; $bytes += $f.Length
            Say ("copied {0} ({1:N1} MB)" -f $f.Name, ($f.Length / 1MB))
        }
        if ($Delete) {
            Remove-Item -LiteralPath $f.FullName -Force
            $deleted++
            Say "deleted from Drive: $($f.Name)"
        } else {
            Say "would delete from Drive: $($f.Name)"
        }
    } catch {
        Say "ERROR on $($f.Name): $($_.Exception.Message)"
        $problems++
    }
}

Say ("Done: {0} copied ({1:N0} MB), {2} deleted, {3} problems, {4} uploads left for later." -f `
    $copied, ($bytes / 1MB), $deleted, $problems,
    @(Get-ChildItem -LiteralPath $Source -File -Filter '*.zip').Count)

# ── Drive's trash: delete for good, with confirmation ──────────────────────────────────────────
$keyFile = Join-Path $PSScriptRoot 'purge-key.txt'
if (-not (Test-Path -LiteralPath $keyFile)) { Say 'No purge-key.txt beside the script; Drive trash left alone.'; return }
$key = (Get-Content -LiteralPath $keyFile -Raw).Trim()

function Ask($body) {
    $json = $body | ConvertTo-Json -Compress
    $answer = Invoke-RestMethod -Uri $UploadUrl -Method Post -Body $json -ContentType 'text/plain'
    if (-not $answer.ok) { throw "Upload script: $($answer.error)" }
    return $answer
}

# Drive for desktop passes a deletion on to Drive some seconds or minutes later, so the files
# deleted in this run may not be in Drive's trash yet: wait for them, five minutes at most.
$waitUntil = (Get-Date).AddMinutes(5); $waited = $false
while ($true) {
    try {
        $listed = Ask @{ action = 'purge'; key = $key; dry = $true }
    } catch {
        Say "Could not list Drive's trash: $($_.Exception.Message)"; return
    }
    if (@($listed.files).Count -ge $deleted -or (Get-Date) -gt $waitUntil) { break }
    if (-not $waited) {
        Write-Output "Waiting for Drive for desktop to pass on the $deleted deletion(s)..."
        $waited = $true
    }
    Start-Sleep -Seconds 15
}
$safe = @($listed.files | Where-Object {
    $s = StampOf $_.name
    $s -and (Test-Path -LiteralPath (Join-Path (Join-Path $Destination $s.ToString('yyyy-MM')) $_.name))
})
$notCopied = @($listed.files).Count - $safe.Count
if ($notCopied -gt 0) { Say "$notCopied upload(s) in Drive's trash have no Dropbox copy; left in the trash." }
if ($safe.Count -eq 0) { Say "Nothing in Drive's trash to delete."; return }

$mb = ($safe | Measure-Object -Property size -Sum).Sum / 1MB
Add-Type -AssemblyName System.Windows.Forms
$text = "Delete {0} archived upload(s), {1:N0} MB, from Google Drive's trash for good?`n`nEach has a copy in Dropbox." -f $safe.Count, $mb
$choice = [System.Windows.Forms.MessageBox]::Show($text, 'Aether uploads', 'YesNo', 'Question')
if ($choice -ne 'Yes') { Say 'Emptying the trash declined; left as it is.'; return }

try {
    $done = Ask @{ action = 'purge'; key = $key; dry = $false; ids = @($safe | ForEach-Object { $_.id }) }
    $freed = (@($done.files) | Measure-Object -Property size -Sum).Sum / 1MB
    Say ("Deleted for good from Drive's trash: {0} upload(s), {1:N0} MB; {2} failed." -f @($done.files).Count, $freed, @($done.failed).Count)
} catch {
    Say "Emptying the trash failed: $($_.Exception.Message)"
}
