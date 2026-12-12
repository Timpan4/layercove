# Exercise the normal entry point with a fake Docker CLI and no network.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $root | Out-Null
$installer = Join-Path $PSScriptRoot 'docker-install.ps1'
try {
    foreach ($flag in '--wait','--wait-timeout int','--build') {
        $folder = Join-Path $root 'old-compose'
        $output = & pwsh -NoLogo -NoProfile -NonInteractive -Command {
            param($scriptPath, $directory, $helpText)
            function docker {
                if ("$args" -eq 'compose up --help') { Write-Output $helpText }
                elseif ($args[0] -ne 'info' -and "$args" -ne 'compose version') { throw 'Unexpected Docker command' }
                $global:LASTEXITCODE = 0
            }
            function Invoke-WebRequest { throw 'Installer reached the download step' }
            & $scriptPath -Yes -Port 8123 -TimeZone UTC -InstallPath $directory
            exit $LASTEXITCODE
        } -Args $installer,$folder,$flag 2>&1
        if ($LASTEXITCODE -ne 1 -or "$output" -notmatch 'wait-timeout' -or (Test-Path -LiteralPath $folder)) {
            throw 'Installer accepted Compose without readiness support'
        }
    }
    foreach ($name in 'compose.yaml','compose.yml','docker-compose.yaml','docker-compose.yml','.env','.git') {
        $folder = Join-Path $root "existing-$name"
        New-Item -ItemType Directory -Path $folder | Out-Null
        $marker = Join-Path $folder $name
        Set-Content -LiteralPath $marker -Value 'preserve me'
        $output = & pwsh -NoLogo -NoProfile -NonInteractive -Command {
            param($scriptPath, $directory)
            function docker {
                if ("$args" -eq 'compose up --help') { Write-Output '--wait --wait-timeout int' }
                elseif ($args[0] -ne 'info' -and "$args" -ne 'compose version') { throw 'Unexpected Docker command' }
                $global:LASTEXITCODE = 0
            }
            function Invoke-WebRequest { throw 'Installer reached the download step' }
            & $scriptPath -Yes -Port 8123 -TimeZone UTC -InstallPath $directory
            exit $LASTEXITCODE
        } -Args $installer,$folder 2>&1
        if ($LASTEXITCODE -ne 1 -or "$output" -notmatch 'Existing installation found' -or
            (Get-Content -LiteralPath $marker) -ne 'preserve me') {
            throw "Installer failed to protect $name"
        }
    }
    Write-Output 'All six existing installation markers were protected.'
} finally {
    Remove-Item -LiteralPath $root -Recurse -Force
}
