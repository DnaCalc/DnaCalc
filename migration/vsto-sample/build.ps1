# Builds the VSTO sample and registers it for this user, or with -Remove takes everything away again (dc-17spk.9).
#
# Needs Visual Studio with its Office tools. A VSTO add-in has to be signed, so this makes a certificate of its own, trusted nowhere.
# Visual Studio's own build registers the add-in and puts it on this user's list of VSTO add-ins to trust. LoadBehavior is 0, so that
# Excel doesn't load it. Run it in an ordinary terminal: some programs give what they start a registry of their own.
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
$name = 'DnaCalcVstoSample'
$subject = 'CN=DNA Calc VSTO test'
$key = "$PSScriptRoot\${name}_TemporaryKey.pfx"
$addin = "HKCU:\Software\Microsoft\Office\Excel\Addins\$name"
$vsto = 'HKCU:\Software\Microsoft\VSTO'
if ($Remove) {
    if (Test-Path $addin) { Remove-Item $addin -Recurse }
    # Only entries whose address is this add-in's file.
    $ours = "*/$name.vsto"
    Get-ChildItem "$vsto\Security\Inclusion" -ErrorAction Ignore |
        Where-Object { $_.GetValue('Url') -like $ours } | Remove-Item -Recurse
    $metadata = "$vsto\SolutionMetadata"
    if (Test-Path $metadata) {
        foreach ($url in (Get-Item $metadata).GetValueNames() | Where-Object { $_ -like $ours }) {
            $id = (Get-Item $metadata).GetValue($url)
            if ($id -and (Test-Path "$metadata\$id")) { Remove-Item "$metadata\$id" -Recurse }
            Remove-ItemProperty $metadata -Name $url
        }
    }
    # Windows puts a copy without the key among the intermediate authorities.
    foreach ($store in 'My', 'CA') {
        Get-ChildItem "Cert:\CurrentUser\$store" | Where-Object Subject -eq $subject | Remove-Item
    }
    if (Test-Path $key) { Remove-Item $key }
    'Removed.'
    return
}
$certificate = Get-ChildItem Cert:\CurrentUser\My | Where-Object Subject -eq $subject | Select-Object -First 1
if (-not $certificate) {
    $certificate = New-SelfSignedCertificate -Type CodeSigningCert -Subject $subject -CertStoreLocation Cert:\CurrentUser\My `
        -NotAfter (Get-Date).AddYears(1) -KeyAlgorithm RSA -KeyLength 2048 -HashAlgorithm SHA256 `
        -Provider 'Microsoft Enhanced RSA and AES Cryptographic Provider' -KeySpec Signature -KeyExportPolicy Exportable
}
# No password: the key is trusted nowhere, and .gitignore keeps it out of the repository.
[IO.File]::WriteAllBytes($key, $certificate.Export('Pfx', ''))
$where = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$msbuild = & $where -latest -requires Microsoft.VisualStudio.Workload.Office -find 'MSBuild\**\Bin\MSBuild.exe' | Select-Object -First 1
if (-not $msbuild) { throw 'Visual Studio with its Office tools is not here.' }
& $msbuild "$PSScriptRoot\$name.csproj" /t:Build /p:Configuration=Debug /p:LoadBehavior=0 `
    "/p:ManifestCertificateThumbprint=$($certificate.Thumbprint)" /nologo /v:minimal
if ($LASTEXITCODE) { throw "MSBuild ended with $LASTEXITCODE" }
