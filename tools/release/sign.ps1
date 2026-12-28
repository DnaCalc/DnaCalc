<#
.SYNOPSIS
  Owner-only signing of the Windows downloads (dc-iqu0m; docs/plan/INSTALLATION.md section 7).

.DESCRIPTION
  The OWNER runs this on Windows, in a normal interactive console, with the "DNA Kode" code-signing
  certificate available in the CurrentUser\My certificate store (a hardware token's certificate
  appears there while the token is plugged in). Agents never run it: it stops when it finds an
  agent launcher's environment. It never reads a key file and never takes a password or PIN; the
  token or the store asks for those itself.

  Two phases, with one Linux step between them:

    1. .\sign.ps1 -Phase Payload -PackageDir <folder>
       <folder> is the output of `cargo xtask package onecalc`: DNA-Calc\, DNA-OneCalc\,
       package-manifest.json and the zips. Checks every file against package-manifest.json, signs
       the executables and libraries (in DNA Kode's folder only those without a signature of
       their maker), writes the signed sizes and SHA-256 back into
       package-manifest.json and rebuilds the zips from the signed folders.

    2. ON LINUX (wixl is not available on Windows): copy <folder> to the build host and run
         cargo xtask package installer --package <folder> --out <installer-folder>
       It verifies the signed files against the updated manifest and builds the two MSIs,
       Install.ps1, installer-manifest.json and SHA256SUMS. Copy <installer-folder> back.

    3. .\sign.ps1 -Phase Msi -PackageDir <folder> -InstallerDir <installer-folder>
       Checks that the MSIs were built from this signed package, signs the MSIs and Install.ps1,
       writes their signed hashes into installer-manifest.json, copies the zips beside them and
       regenerates SHA256SUMS. <installer-folder> is then the release folder.

  Choose the certificate with -Thumbprint (SHA-1 thumbprint, spaces allowed) or -Subject (part of
  the subject name; default "DNA Kode"). Exactly one valid code-signing certificate must match.
  Timestamps are RFC 3161 from http://timestamp.sectigo.com.

.EXAMPLE
  .\tools\release\sign.ps1 -Phase Payload -PackageDir C:\Release\0.2.0\package -Subject 'DNA Kode'
.EXAMPLE
  .\tools\release\sign.ps1 -Phase Msi -PackageDir C:\Release\0.2.0\package -InstallerDir C:\Release\0.2.0\installer -Thumbprint '<thumbprint>'
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)][ValidateSet('Payload', 'Msi')][string]$Phase,
    [Parameter(Mandatory = $true)][string]$PackageDir,
    [string]$InstallerDir,
    [string]$Thumbprint,
    [string]$Subject = 'DNA Kode',
    [string]$TimestampUrl = 'http://timestamp.sectigo.com',
    [string]$SignTool,
    [string]$Description = 'DNA Calc',
    [string]$DescriptionUrl = 'https://dnacalc.com',
    # Sectigo asks automated callers to leave time between timestamp requests.
    [int]$TimestampPauseSeconds = 15
)
Set-StrictMode -Version 2.0
$ErrorActionPreference = 'Stop'

$Folders = @(
    @{ Name = 'DNA-Calc'; Field = 'calc_files' },
    @{ Name = 'DNA-OneCalc'; Field = 'files' }
)

# ---- helpers (no signing material is touched here) ---------------------------------------------

function Get-Sha256([string]$Path) {
    (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Get-FileRow([string]$Dir, [string]$Name) {
    $path = Join-Path $Dir $Name
    [pscustomobject]@{ name = $Name; bytes = (Get-Item -LiteralPath $path).Length; sha256 = Get-Sha256 $path }
}

function Read-Json([string]$Path) {
    [IO.File]::ReadAllText($Path) | ConvertFrom-Json
}

function Write-Json([string]$Path, $Value) {
    # UTF-8 without a byte-order mark: the Rust reader (serde_json) refuses a BOM.
    $text = ($Value | ConvertTo-Json -Depth 32) -replace "`r`n", "`n"
    [IO.File]::WriteAllText($Path, $text + "`n", (New-Object Text.UTF8Encoding $false))
}

function Test-Row($Row, [string]$Dir) {
    $actual = Get-FileRow $Dir $Row.name
    ($actual.bytes -eq $Row.bytes) -and ($actual.sha256 -eq ([string]$Row.sha256).ToLowerInvariant())
}

function Update-Row($Row, [string]$Dir) {
    $actual = Get-FileRow $Dir $Row.name
    $Row.bytes = $actual.bytes
    $Row.sha256 = $actual.sha256
}

function New-FolderZip([string]$Root, [string]$Folder, [string[]]$Names, [string]$ZipPath) {
    # Entries are "<Folder>/<name>" in the manifest's order, as `cargo xtask package onecalc` writes them.
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    if (Test-Path -LiteralPath $ZipPath) { Remove-Item -LiteralPath $ZipPath }
    $zip = [IO.Compression.ZipFile]::Open($ZipPath, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($name in $Names) {
            $source = Join-Path (Join-Path $Root $Folder) $name
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $source, "$Folder/$name", [IO.Compression.CompressionLevel]::Optimal)
        }
    } finally {
        $zip.Dispose()
    }
}

function Write-Sums([string]$Dir, [string[]]$Names) {
    $lines = foreach ($name in $Names) { '{0}  {1}' -f (Get-Sha256 (Join-Path $Dir $name)), $name }
    [IO.File]::WriteAllText((Join-Path $Dir 'SHA256SUMS'), (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
}

# ---- signing (owner only) ----------------------------------------------------------------------

function Assert-Owner {
    if ($env:DNACALC_AGENT_LOG) { throw 'This is an agent session (DNACALC_AGENT_LOG is set). Signing is the owner''s step; agents never run sign.ps1.' }
    if (-not [Environment]::UserInteractive) { throw 'Run sign.ps1 in an interactive console.' }
}

function Find-SignTool {
    if ($SignTool) {
        if (-not (Test-Path -LiteralPath $SignTool)) { throw "signtool not found: $SignTool" }
        return (Resolve-Path -LiteralPath $SignTool).Path
    }
    $onPath = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($onPath) { return $onPath.Source }
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
    $found = @(Get-ChildItem -Path (Join-Path $kits '*\x64\signtool.exe') -ErrorAction SilentlyContinue | Sort-Object { [version]$_.Directory.Parent.Name } -Descending)
    if ($found.Count -eq 0) { throw 'signtool.exe not found. Install the Windows SDK signing tools or pass -SignTool <path>.' }
    $found[0].FullName
}

function Select-Certificate {
    $all = @(Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert)
    if ($Thumbprint) {
        $wanted = ($Thumbprint -replace '[^0-9A-Fa-f]', '').ToUpperInvariant()
        $match = @($all | Where-Object { $_.Thumbprint -eq $wanted })
    } else {
        $match = @($all | Where-Object { $_.Subject -like "*$Subject*" })
    }
    $now = Get-Date
    $match = @($match | Where-Object { $_.HasPrivateKey -and $_.NotBefore -le $now -and $_.NotAfter -gt $now })
    if ($match.Count -ne 1) {
        throw "Expected exactly one valid code-signing certificate in CurrentUser\My, found $($match.Count). Plug in the token, or select with -Thumbprint."
    }
    $cert = $match[0]
    Write-Host ''
    Write-Host "Certificate : $($cert.Subject)"
    Write-Host "Issuer      : $($cert.Issuer)"
    Write-Host "Thumbprint  : $($cert.Thumbprint)"
    Write-Host "Valid until : $($cert.NotAfter.ToString('yyyy-MM-dd'))"
    if ((Read-Host 'Sign with this certificate? Type yes') -ne 'yes') { throw 'Stopped: certificate not confirmed.' }
    $cert
}

function Test-SignedBy([string]$Path, $Cert) {
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    ($signature.Status -eq 'Valid') -and ($signature.SignerCertificate.Thumbprint -eq $Cert.Thumbprint) -and ($null -ne $signature.TimeStamperCertificate)
}

# A library in DNA Kode's folder that its own maker signed, such as Microsoft, keeps that signature. Signing it again would
# also change the file in every release, and updates would have to bring it each time.
function Test-SignedByMaker([string]$Path, [string]$Name) {
    ($Name -match '[\\/]') -and ((Get-AuthenticodeSignature -LiteralPath $Path).Status -eq 'Valid')
}

$script:Signed = 0
function Invoke-Sign([string]$Path, $Cert, [string]$Tool) {
    if ($script:Signed -gt 0 -and $TimestampPauseSeconds -gt 0) { Start-Sleep -Seconds $TimestampPauseSeconds }
    if ([IO.Path]::GetExtension($Path) -eq '.ps1') {
        $result = Set-AuthenticodeSignature -LiteralPath $Path -Certificate $Cert -HashAlgorithm SHA256 -TimestampServer $TimestampUrl
        if ($result.Status -ne 'Valid') { throw "Signing failed: $Path ($($result.StatusMessage))" }
    } else {
        & $Tool sign /fd SHA256 /sha1 $Cert.Thumbprint /tr $TimestampUrl /td SHA256 /d $Description /du $DescriptionUrl $Path
        if ($LASTEXITCODE -ne 0) { throw "signtool sign failed ($LASTEXITCODE): $Path" }
        & $Tool verify /pa /tw $Path
        if ($LASTEXITCODE -ne 0) { throw "signtool verify failed ($LASTEXITCODE): $Path" }
    }
    if (-not (Test-SignedBy $Path $Cert)) { throw "No valid timestamped signature by the chosen certificate: $Path" }
    $script:Signed++
    Write-Host "signed  $Path"
}

# ---- phases ------------------------------------------------------------------------------------

function Invoke-PayloadPhase($Cert, [string]$Tool) {
    $manifestPath = Join-Path $PackageDir 'package-manifest.json'
    $manifest = Read-Json $manifestPath
    $pe = @()
    foreach ($folder in $Folders) {
        $dir = Join-Path $PackageDir $folder.Name
        foreach ($row in $manifest.($folder.Field)) {
            $path = Join-Path $dir $row.name
            $isPe = @('.exe', '.dll', '.xll') -contains [IO.Path]::GetExtension($row.name).ToLowerInvariant()
            if (Test-Row $row $dir) {
                if ($isPe -and (Test-SignedByMaker $path $row.name)) { Write-Host "signed by its maker  $path" }
                elseif ($isPe) { $pe += [pscustomobject]@{ Path = $path; Unsigned = $row.sha256 } }
            } elseif ($isPe -and (Test-SignedBy $path $Cert)) {
                Write-Host "already signed  $path"       # a second run after an interruption
            } else {
                throw "$path differs from package-manifest.json and is not signed by this certificate. Sign only what the build produced."
            }
        }
    }
    # Identical unsigned files (dna-calc-desktop.exe and XLCALL32.DLL are in both folders) are signed
    # once and copied, so both folders keep byte-identical files.
    foreach ($group in ($pe | Group-Object Unsigned)) {
        $first = $group.Group[0].Path
        Invoke-Sign $first $Cert $Tool
        foreach ($other in ($group.Group | Select-Object -Skip 1)) {
            Copy-Item -LiteralPath $first -Destination $other.Path -Force
            if (-not (Test-SignedBy $other.Path $Cert)) { throw "Copy of the signed file is not valid: $($other.Path)" }
            Write-Host "copied  $($other.Path)"
        }
    }
    foreach ($folder in $Folders) {
        $dir = Join-Path $PackageDir $folder.Name
        foreach ($row in $manifest.($folder.Field)) { Update-Row $row $dir }
        $zip = @(Get-ChildItem -LiteralPath $PackageDir -Filter "$($folder.Name)-*-win-x64.zip")
        if ($zip.Count -gt 1) { throw "More than one $($folder.Name) zip in $PackageDir" }
        if ($zip.Count -eq 1) {
            New-FolderZip $PackageDir $folder.Name @($manifest.($folder.Field) | ForEach-Object { $_.name }) $zip[0].FullName
            $zipRow = Get-FileRow $PackageDir $zip[0].Name
            if (($manifest.PSObject.Properties.Name -contains 'zip') -and $manifest.zip.name -eq $zip[0].Name) {
                $manifest.zip.bytes = $zipRow.bytes
                $manifest.zip.sha256 = $zipRow.sha256
            }
            Write-Host "zip     $($zipRow.name)  $($zipRow.bytes) bytes  $($zipRow.sha256)"
        }
    }
    Write-Json $manifestPath $manifest
    Write-Host ''
    Write-Host "Payload signed; package-manifest.json holds the signed hashes."
    Write-Host 'NEXT, ON LINUX (wixl is not available on Windows): copy this folder to the build host and run'
    Write-Host '  cargo xtask package installer --package <this folder> --out <installer folder>'
    Write-Host 'then copy the installer folder back and run'
    Write-Host '  .\sign.ps1 -Phase Msi -PackageDir <this folder> -InstallerDir <installer folder>'
}

function Invoke-MsiPhase($Cert, [string]$Tool) {
    if (-not $InstallerDir) { throw '-Phase Msi needs -InstallerDir.' }
    $manifestPath = Join-Path $InstallerDir 'installer-manifest.json'
    $manifest = Read-Json $manifestPath
    # The MSIs must come from the signed package: the installer manifest records the package manifest it read.
    $packageHash = Get-Sha256 (Join-Path $PackageDir 'package-manifest.json')
    if ($manifest.package_manifest_sha256 -ne $packageHash) {
        throw 'installer-manifest.json was not built from this package-manifest.json. Rebuild the MSIs on Linux from the signed package (--package).'
    }
    $package = Read-Json (Join-Path $PackageDir 'package-manifest.json')
    foreach ($folder in $Folders) {
        $dir = Join-Path $PackageDir $folder.Name
        foreach ($row in $package.($folder.Field)) {
            if (-not (Test-Row $row $dir)) { throw "$($folder.Name)\$($row.name) differs from package-manifest.json." }
            $isPe = @('.exe', '.dll', '.xll') -contains [IO.Path]::GetExtension($row.name).ToLowerInvariant()
            $path = Join-Path $dir $row.name
            if ($isPe -and -not (Test-SignedBy $path $Cert) -and -not (Test-SignedByMaker $path $row.name)) { throw "$($folder.Name)\$($row.name) is not signed. Run -Phase Payload first." }
        }
    }
    foreach ($row in $manifest.artifacts) {
        $path = Join-Path $InstallerDir $row.name
        if (Test-Row $row $InstallerDir) {
            Invoke-Sign $path $Cert $Tool
        } elseif (Test-SignedBy $path $Cert) {
            Write-Host "already signed  $path"
        } else {
            throw "$path differs from installer-manifest.json and is not signed by this certificate."
        }
        Update-Row $row $InstallerDir
    }
    $manifest.signed = $true
    $manifest | Add-Member -Force -NotePropertyName signer -NotePropertyValue ([pscustomobject]@{
            subject = $Cert.Subject; thumbprint = $Cert.Thumbprint; timestamp = $TimestampUrl })
    Write-Json $manifestPath $manifest
    $names = @($manifest.artifacts | ForEach-Object { $_.name }) + 'installer-manifest.json'
    foreach ($zip in (Get-ChildItem -LiteralPath $PackageDir -Filter '*-win-x64.zip' | Sort-Object Name)) {
        Copy-Item -LiteralPath $zip.FullName -Destination (Join-Path $InstallerDir $zip.Name) -Force
        $names += $zip.Name
    }
    Write-Sums $InstallerDir $names
    Write-Host ''
    Get-Content -LiteralPath (Join-Path $InstallerDir 'SHA256SUMS') | Write-Host
    Write-Host ''
    Write-Host "Release folder ready: $InstallerDir (SHA256SUMS regenerated; installer-manifest.json says signed)."
    Write-Host 'Give these digests and the signer to the release notes (docs/plan/RELEASES.md section 6), then publish.'
}

Assert-Owner
$PackageDir = (Resolve-Path -LiteralPath $PackageDir).Path
if ($InstallerDir) { $InstallerDir = (Resolve-Path -LiteralPath $InstallerDir).Path }
$tool = Find-SignTool
Write-Host "signtool    : $tool"
$certificate = Select-Certificate
if ($Phase -eq 'Payload') { Invoke-PayloadPhase $certificate $tool } else { Invoke-MsiPhase $certificate $tool }
