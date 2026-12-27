# Installs the latest qtask for the current user, without administrator rights:
#
#   irm https://leofdezzz.github.io/qtask/install.ps1 | iex
#
# $env:QTASK_VERSION picks a version, such as v0.2.0.

& {
    $ErrorActionPreference = 'Stop'
    # The progress bar makes downloads several times slower.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

    $releases = 'https://github.com/leofdezzz/qtask/releases'
    $url = if ($env:QTASK_VERSION) { "$releases/download/$env:QTASK_VERSION" } else { "$releases/latest/download" }
    $name = 'qtask-x86_64-pc-windows-msvc'
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\qtask'
    $temp = Join-Path ([IO.Path]::GetTempPath()) "qtask-$([Guid]::NewGuid())"
    New-Item -ItemType Directory -Path $temp | Out-Null
    try {
        Write-Host "Downloading $name"
        Invoke-WebRequest "$url/$name.zip" -OutFile "$temp\$name.zip" -UseBasicParsing
        Invoke-WebRequest "$url/SHA256SUMS" -OutFile "$temp\SHA256SUMS" -UseBasicParsing
        $line = Get-Content "$temp\SHA256SUMS" | Where-Object { $_ -match "\s$([regex]::Escape($name)).zip$" }
        $hash = (Get-FileHash "$temp\$name.zip" -Algorithm SHA256).Hash
        if (-not $line -or ($line -split '\s+')[0] -ne $hash) {
            throw 'the download is damaged: its checksum does not match'
        }
        Expand-Archive "$temp\$name.zip" -DestinationPath $temp
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        # Windows does not let a running program be replaced, but it can be renamed.
        if (Test-Path "$dir\qtask.exe") {
            Remove-Item "$dir\qtask.old.exe" -Force -ErrorAction SilentlyContinue
            Move-Item "$dir\qtask.exe" "$dir\qtask.old.exe" -Force
        }
        Copy-Item "$temp\$name\qtask.exe" $dir
    } finally {
        Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Write-Host "Installed $(& "$dir\qtask.exe" --version) in $dir"

    $path = [Environment]::GetEnvironmentVariable('Path', 'User')
    if (($path -split ';') -notcontains $dir) {
        [Environment]::SetEnvironmentVariable('Path', (@($path, $dir) | Where-Object { $_ }) -join ';', 'User')
        $env:Path += ";$dir"
        Write-Host 'Added that folder to your PATH. Other terminals see it once reopened.'
    }
    Write-Host ''
    Write-Host 'Try: qtask add Call the bank friday at 16:00'
    Write-Host '     qtask panel'
}
