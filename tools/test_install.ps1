$ErrorActionPreference = 'Stop'
$previous = $env:LOCALAPPDATA
$tmp = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
$env:LOCALAPPDATA = Join-Path $tmp 'Player One'
try {
    $name = 'localexception-v1.2.3-windows-x86_64'
    $folder = Join-Path $tmp $name
    $zip = "$folder.zip"
    New-Item -ItemType Directory -Path $folder -Force | Out-Null
    $files = 'localexception.exe','localexception-server.exe','localexception-agent-adapter.exe'
    foreach ($file in $files) {
        Set-Content -LiteralPath (Join-Path $folder $file) -Value 'fixture'
    }
    Compress-Archive -LiteralPath $folder -DestinationPath $zip
    $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
    $sums = Join-Path $tmp 'SHA256SUMS.txt'
    Set-Content -LiteralPath $sums -Value "$( '0' * 64 )  $name.zip" -Encoding Ascii
    try {
        & ./install.ps1 $tmp
        throw 'Accepted a bad checksum'
    } catch {
        if ($_.Exception.Message -ne 'Checksum mismatch.') { throw }
    }
    $dest = Join-Path (Join-Path $env:LOCALAPPDATA 'Fragr') 'v1.2.3'
    if (Test-Path -LiteralPath $dest) { throw 'Published a partial install' }
    Set-Content -LiteralPath $sums -Value "$hash  $name.zip" -Encoding Ascii
    & ./install.ps1 $tmp
    Move-Item -LiteralPath $zip -Destination "$zip.saved"
    & ./install.ps1 $tmp
    Move-Item -LiteralPath "$zip.saved" -Destination $zip
    $receipt = Join-Path $dest 'files.sha256'
    Remove-Item -LiteralPath $receipt
    & ./install.ps1 $tmp
    if (-not (Test-Path -LiteralPath $receipt)) { throw 'Missing per-file receipt' }
    foreach ($file in $files) {
        if (-not (Test-Path -LiteralPath (Join-Path $dest $file))) { throw "Missing $file" }
        $installed = Join-Path $dest $file
        Add-Content -LiteralPath $installed -Value 'changed'
        try {
            & ./install.ps1 $tmp
            throw "Accepted changed $file"
        } catch {
            if ($_.Exception.Message -notlike 'Cannot verify *') { throw }
        }
        Copy-Item -LiteralPath (Join-Path $folder $file) -Destination $installed -Force
    }
    & ./install.ps1 $tmp
    Add-Content -LiteralPath $sums -Value "$hash  $name.zip" -Encoding Ascii
    try {
        & ./install.ps1 $tmp
        throw 'Accepted duplicate checksums'
    } catch {
        if ($_.Exception.Message -ne 'Expected one Windows release checksum.') { throw }
    }
    Write-Host 'install.ps1 PASS'
} finally {
    $env:LOCALAPPDATA = $previous
    Remove-Item -LiteralPath $tmp -Recurse -Force
}
