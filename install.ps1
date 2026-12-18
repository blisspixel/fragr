# Install for the current user. Optionally supply a directory with the release
# zip and SHA256SUMS.txt for an offline install.
param([string] $SourceDirectory)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (-not [Environment]::Is64BitOperatingSystem) { throw 'Fragr requires 64-bit Windows.' }
$root = Join-Path $env:LOCALAPPDATA 'Fragr'
$stage = Join-Path $root ([guid]::NewGuid().ToString())
$release = 'https://github.com/blisspixel/fragr/releases'
function Get-FragrAsset([string] $Route, [string] $Name) {
    $path = Join-Path $stage $Name
    if ($SourceDirectory) {
        Copy-Item -LiteralPath (Join-Path $SourceDirectory $Name) -Destination $path
    } else {
        Invoke-WebRequest -UseBasicParsing -Uri "$release/$Route/$Name" -OutFile $path
    }
}
function Get-FragrItem([string] $Path, [bool] $Folder = $false) {
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
    if (-not $item -or $item.PSIsContainer -ne $Folder -or
            ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            (-not $Folder -and $item.Length -eq 0)) {
        throw "Expected a regular Fragr package item at $Path"
    }
    return $item
}
function Get-FragrFingerprint([string] $Directory) {
    $null = Get-FragrItem $Directory $true
    $hashes = foreach ($file in 'localexception.exe','localexception-server.exe','localexception-agent-adapter.exe') {
        $item = Get-FragrItem (Join-Path $Directory $file)
        (Get-FileHash -Algorithm SHA256 -LiteralPath $item.FullName).Hash
    }
    return ($hashes -join ' ')
}
New-Item -ItemType Directory -Path $stage -Force | Out-Null
try {
    Get-FragrAsset 'latest/download' 'SHA256SUMS.txt'
    $pattern = '^([a-f0-9]{64})\s+(localexception-(v[0-9]+\.[0-9]+\.[0-9]+)-windows-x86_64\.zip)$'
    $rows = @(Get-Content -LiteralPath (Join-Path $stage 'SHA256SUMS.txt') | Where-Object { $_ -cmatch $pattern })
    if ($rows.Count -ne 1 -or $rows[0] -cnotmatch $pattern) { throw 'Expected one Windows release checksum.' }
    $expected, $archive, $tag = $Matches[1], $Matches[2], $Matches[3]
    $dest = Join-Path $root $tag
    $receipt = Join-Path $dest 'files.sha256'
    $existing = Test-Path -LiteralPath $dest
    $damaged = "Cannot verify $dest. Close Fragr, move that version folder aside and rerun the installer."
    if ($existing) {
        try {
            $installed = Get-FragrFingerprint $dest
            $archiveReceipt = Get-FragrItem (Join-Path $dest 'archive.sha256')
            if ([IO.File]::ReadAllText($archiveReceipt.FullName).Trim() -ne $expected) { throw $damaged }
            if (Test-Path -LiteralPath $receipt) {
                $item = Get-FragrItem $receipt
                if ([IO.File]::ReadAllText($item.FullName).Trim() -ne $installed) { throw $damaged }
            }
        } catch { throw $damaged }
    }
    if (-not $existing -or -not (Test-Path -LiteralPath $receipt)) {
        Write-Host "Verifying Fragr $tag (Windows x64)"
        Get-FragrAsset "download/$tag" $archive
        $zip = Join-Path $stage $archive
        if ((Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash -ne $expected) { throw 'Checksum mismatch.' }
        Expand-Archive -LiteralPath $zip -DestinationPath $stage
        $payload = Join-Path $stage ([IO.Path]::GetFileNameWithoutExtension($archive))
        $verified = Get-FragrFingerprint $payload
        $newReceipt = Join-Path $stage 'files.sha256'
        Set-Content -LiteralPath $newReceipt -Value $verified -Encoding Ascii
        if ($existing) {
            if ($installed -ne $verified) { throw $damaged }
            [IO.File]::Move($newReceipt, $receipt)
        } else {
            [IO.File]::Move($newReceipt, (Join-Path $payload 'files.sha256'))
            [IO.File]::WriteAllText((Join-Path $stage 'archive.sha256'), $expected)
            [IO.File]::Move((Join-Path $stage 'archive.sha256'), (Join-Path $payload 'archive.sha256'))
            [IO.Directory]::Move($payload, $dest)
        }
    }
    Write-Host "Fragr $tag ready."
    $quoted = $dest.Replace("'", "''")
    Write-Host "Play: & '$quoted\localexception.exe'"
    Write-Host "Server: & '$quoted\localexception-server.exe'"
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
