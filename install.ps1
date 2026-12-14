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
function Test-FragrPackage([string] $Directory) {
    foreach ($file in 'localexception.exe','localexception-server.exe','localexception-agent-adapter.exe') {
        if (-not (Test-Path -LiteralPath (Join-Path $Directory $file) -PathType Leaf)) {
            throw "Incomplete Fragr package, missing $file"
        }
    }
}
New-Item -ItemType Directory -Path $stage -Force | Out-Null
try {
    Get-FragrAsset 'latest/download' 'SHA256SUMS.txt'
    $pattern = '^([a-f0-9]{64})\s+(localexception-(v[0-9]+\.[0-9]+\.[0-9]+)-windows-x86_64\.zip)$'
    $rows = @(Get-Content -LiteralPath (Join-Path $stage 'SHA256SUMS.txt') | Where-Object { $_ -cmatch $pattern })
    if ($rows.Count -ne 1 -or $rows[0] -cnotmatch $pattern) { throw 'Expected one Windows release checksum.' }
    $expected, $archive, $tag = $Matches[1], $Matches[2], $Matches[3]
    $dest = Join-Path $root $tag
    if (-not (Test-Path -LiteralPath $dest)) {
        Write-Host "Downloading Fragr $tag (Windows x64)"
        Get-FragrAsset "download/$tag" $archive
        $zip = Join-Path $stage $archive
        if ((Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash -ne $expected) { throw 'Checksum mismatch.' }
        Expand-Archive -LiteralPath $zip -DestinationPath $stage
        $payload = Join-Path $stage ([IO.Path]::GetFileNameWithoutExtension($archive))
        Test-FragrPackage $payload
        Set-Content -LiteralPath (Join-Path $payload 'archive.sha256') -Value $expected -Encoding Ascii
        [IO.Directory]::Move($payload, $dest)
    }
    Test-FragrPackage $dest
    if ((Get-Content -LiteralPath (Join-Path $dest 'archive.sha256') -Raw).Trim() -ne $expected) { throw 'Existing version differs.' }
    Write-Host "Fragr $tag installed."
    Write-Host "Play: $dest\localexception.exe"
    Write-Host "Server: $dest\localexception-server.exe"
} finally {
    Remove-Item -LiteralPath $stage -Recurse -Force
}
