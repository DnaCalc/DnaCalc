# Online per-user setup; the MSIs themselves never download or execute custom actions.
# Runtime distribution: https://learn.microsoft.com/microsoft-edge/webview2/concepts/distribution
[CmdletBinding()]
param(
    [switch]$RuntimeOnly,
    [ValidateSet('DNA-Calc', 'DNA-OneCalc', 'Both')][string]$Product = 'Both'
)
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell.' }
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
$principal = New-Object Security.Principal.WindowsPrincipal($identity)
if ($principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run setup as the installing user, without elevation.'
}

function Test-WebView2 {
    $client = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    foreach ($key in @("HKCU:\Software\$client", "HKLM:\SOFTWARE\WOW6432Node\$client")) {
        $pv = (Get-ItemProperty -LiteralPath $key -Name pv -ErrorAction SilentlyContinue).pv
        $parsed = $null
        if ([Version]::TryParse([string]$pv, [ref]$parsed) -and $parsed -gt [Version]'0.0.0.0') { return $true }
    }
    return $false
}

if (-not (Test-WebView2)) {
    $work = Join-Path ([IO.Path]::GetTempPath()) ('DNA-WebView2-' + [Guid]::NewGuid())
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        $setup = Join-Path $work 'MicrosoftEdgeWebview2Setup.exe'
        [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
        Invoke-WebRequest -UseBasicParsing -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $setup
        $signature = Get-AuthenticodeSignature -LiteralPath $setup
        if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(^|,\s*)O=Microsoft Corporation(,|$)') {
            throw 'The WebView2 bootstrapper must have a valid Microsoft signature.'
        }
        $process = Start-Process -FilePath $setup -ArgumentList '/silent /install' -Wait -PassThru
        if ($process.ExitCode -ne 0) { throw "WebView2 bootstrapper exit code $($process.ExitCode)" }
        if (-not (Test-WebView2)) { throw 'WebView2 is still unavailable after bootstrap.' }
    } finally {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
if ($RuntimeOnly) { return }

$manifest = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'installer-manifest.json') -Raw | ConvertFrom-Json
foreach ($entry in $manifest.products) {
    if ($Product -ne 'Both' -and $entry.folder -ne $Product) { continue }
    $msi = Join-Path $PSScriptRoot $entry.msi
    $record = @($manifest.artifacts | Where-Object name -eq $entry.msi)
    if ($record.Count -ne 1 -or (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash -ne $record[0].sha256) {
        throw "MSI hash differs from installer-manifest.json: $msi"
    }
    $log = Join-Path ([IO.Path]::GetTempPath()) ($entry.folder + '-' + [Guid]::NewGuid() + '.log')
    # MSI requires quotes when clearing a public property: ALLUSERS="".
    $arguments = @('/i', "`"$msi`"", 'ALLUSERS=""', 'MSIINSTALLPERUSER=1', '/passive', '/norestart', '/L*v', "`"$log`"")
    # Each build has its own product code and version, and its MajorUpgrade removes any other build
    # of the product, so a plain install is the update. Never REINSTALL: reinstalling a per-user
    # product asked for administrator rights (dc-75bbr). Only this very build, installed already
    # (a rebuild of the same commit), is removed first, as the person who installed it.
    $code = '{' + $entry.product_code + '}'
    if ((New-Object -ComObject WindowsInstaller.Installer).ProductState($code) -eq 5) {
        $removeLog = Join-Path ([IO.Path]::GetTempPath()) ($entry.folder + '-remove-' + [Guid]::NewGuid() + '.log')
        $remove = Start-Process msiexec.exe -ArgumentList @('/x', $code, '/passive', '/norestart', '/L*v', "`"$removeLog`"") -Wait -PassThru
        if ($remove.ExitCode -notin @(0, 3010)) { throw "MSI removal exit code $($remove.ExitCode); log: $removeLog" }
    }
    $process = Start-Process msiexec.exe -ArgumentList $arguments -Wait -PassThru
    if ($process.ExitCode -notin @(0, 3010)) { throw "MSI exit code $($process.ExitCode); log: $log" }
    Write-Host "Installed $($entry.folder); log: $log"
}
