#Requires -Version 7.0
using namespace System.IO
using namespace System.Security.Cryptography

<#
.SYNOPSIS
    Publie la clé publique de Plume ou signe un manifeste de mise à jour portable.
.EXAMPLE
    ./scripts/sign-update.ps1 -Initialize
.EXAMPLE
    ./scripts/sign-update.ps1 -Exe ./Plume.exe -OutFile ./plume-update.json
#>
[CmdletBinding(DefaultParameterSetName = 'Sign', PositionalBinding = $false)]
param(
    [Parameter(Mandatory, ParameterSetName = 'Initialize')]
    [switch] $Initialize,

    [Parameter(Mandatory, ParameterSetName = 'Sign')]
    [ValidateNotNullOrEmpty()]
    [string] $Exe,

    [Parameter(Mandatory, ParameterSetName = 'Sign')]
    [ValidateNotNullOrEmpty()]
    [string] $OutFile
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'Windows CNG est requis pour signer les mises à jour.' }

$root = Split-Path -Parent $PSScriptRoot
$publicPath = Join-Path $root 'src-tauri/update-public-key.bin'
$releasePath = Join-Path $root 'src/releases.json'
$keyName = 'Plume.Portable.Update.P256.v1'
$provider = [CngProvider]::MicrosoftSoftwareKeyStorageProvider
$utf8 = [System.Text.UTF8Encoding]::new($false, $true)

function Write-NewFile([string] $Path, [byte[]] $Bytes) {
    $stream = [File]::Open($Path, [FileMode]::CreateNew, [FileAccess]::Write, [FileShare]::None)
    try {
        $stream.Write($Bytes, 0, $Bytes.Length)
        $stream.Flush($true)
    } finally {
        $stream.Dispose()
    }
}

function Get-ReleasePayload([string] $Path) {
    if ([Path]::GetFileName($Path) -ine 'Plume.exe') { throw 'Fichier Plume.exe attendu.' }
    $records = ConvertFrom-Json -InputObject ([File]::ReadAllText($releasePath, $utf8)) -NoEnumerate
    if ($records -isnot [array] -or $records.Length -eq 0) { throw 'Liste des versions vide ou invalide.' }
    $release = $records[0]
    if ($release.version -isnot [string] -or $release.version -cnotmatch '\A(0|[1-9][0-9]*)(\.(0|[1-9][0-9]*)){2}\z') {
        throw 'Version attendue au format x.y.z.'
    }
    # Mirror updates.rs so a signed release will pass the portable client's limits.
    foreach ($part in $release.version.Split('.')) {
        if ($null -eq ($part -as [uint32])) { throw 'Numéro de version hors limites.' }
    }
    foreach ($lang in 'fr', 'en') {
        $notes = $release.$lang
        if ($notes -isnot [array] -or $notes.Length -notin 1..3) {
            throw "Une à trois notes de version par langue sont requises ($lang)."
        }
        foreach ($note in $notes) {
            if ($note -isnot [string] -or [string]::IsNullOrWhiteSpace($note) -or
                $note -cmatch '\p{Cc}' -or @($note.EnumerateRunes()).Count -gt 180) {
                throw "Chaque note doit tenir sur une ligne de 1 à 180 caractères ($lang)."
            }
        }
    }

    # Hold the same file against replacement and writes for both metadata and hash.
    $stream = [File]::Open($Path, [FileMode]::Open, [FileAccess]::Read, [FileShare]::Read)
    try {
        if ($stream.Length -gt 64MB -or $stream.ReadByte() -ne 0x4D -or $stream.ReadByte() -ne 0x5A) {
            throw 'Exécutable Windows invalide ou trop volumineux (64 Mio maximum).'
        }
        $stream.Position = 0
        $info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($Path)
        if ($info.ProductName -ine 'Plume') {
            throw 'Le produit Windows doit être Plume.'
        }
        if ($info.ProductVersion -cne $release.version -and $info.ProductVersion -cne ($release.version + '.0')) {
            throw "Version du produit incompatible avec src/releases.json ($($release.version))."
        }
        $digest = Get-FileHash -InputStream $stream -Algorithm SHA256
        $payload = [ordered]@{
            version = $release.version
            fr = $release.fr
            en = $release.en
            sha256 = $digest.Hash.ToLowerInvariant()
            size = $stream.Length
        }
        return ConvertTo-Json -InputObject $payload -Compress -Depth 4
    } finally {
        $stream.Dispose()
    }
}

if ($PSCmdlet.ParameterSetName -eq 'Initialize') {
    if (-not $Initialize.IsPresent) { throw 'Initialisation non demandée.' }
    if (Test-Path -LiteralPath $publicPath) { throw "La clé publique existe déjà dans $publicPath." }
    # Reuse a previous initialization if publishing the public file failed.
    # No MachineKey, OverwriteExistingKey, or private export permission.
    if ([CngKey]::Exists($keyName, $provider, [CngKeyOpenOptions]::UserKey)) {
        $key = [CngKey]::Open($keyName, $provider, [CngKeyOpenOptions]::UserKey)
    } else {
        $options = [CngKeyCreationParameters]::new()
        $options.Provider = $provider
        $options.KeyCreationOptions = [CngKeyCreationOptions]::None
        $options.ExportPolicy = [CngExportPolicies]::None
        $options.KeyUsage = [CngKeyUsages]::Signing
        $key = [CngKey]::Create([CngAlgorithm]::ECDsaP256, $keyName, $options)
    }
} else {
    $source = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Exe)
    $target = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutFile)
    if (Test-Path -LiteralPath $target) { throw "Le fichier existe déjà dans $target." }
    $expected = [File]::ReadAllBytes($publicPath)
    if ($expected.Length -ne 72) { throw 'Clé publique Plume invalide.' }
    $payload = $utf8.GetBytes((Get-ReleasePayload $source))
    $key = [CngKey]::Open($keyName, $provider, [CngKeyOpenOptions]::UserKey)
}

try {
    if ($key.IsEphemeral -or $key.IsMachineKey -or $key.KeySize -ne 256 -or
        $key.AlgorithmGroup -ne [CngAlgorithmGroup]::ECDsa -or
        $key.ExportPolicy -ne [CngExportPolicies]::None -or $key.KeyUsage -ne [CngKeyUsages]::Signing) {
        throw 'La clé CNG doit être une clé personnelle ECDSA P-256 de signature non exportable.'
    }
    $public = $key.Export([CngKeyBlobFormat]::EccPublicBlob)
    if ($public.Length -ne 72 -or [BitConverter]::ToString($public, 0, 8) -cne '45-43-53-31-20-00-00-00') {
        throw 'Format BCRYPT_ECCPUBLIC_BLOB P-256 attendu.'
    }
    if ($Initialize.IsPresent) {
        Write-NewFile -Path $publicPath -Bytes $public
        return
    }

    if ([Convert]::ToBase64String($public) -cne [Convert]::ToBase64String($expected)) {
        throw 'La clé CNG ne correspond pas à la clé publique de Plume.'
    }

    $signer = [ECDsaCng]::new($key)
    try {
        $hash = [HashAlgorithmName]::SHA256
        if ('System.Security.Cryptography.DSASignatureFormat' -as [type]) {
            $format = [DSASignatureFormat]::IeeeP1363FixedFieldConcatenation
            $signature = $signer.SignData($payload, $hash, $format)
            $verified = $signer.VerifyData($payload, $signature, $hash, $format)
        } else {
            # PowerShell 7.0 on .NET Core 3.1 exposes the fixed-width CNG format only.
            $signature = $signer.SignData($payload, $hash)
            $verified = $signer.VerifyData($payload, $signature, $hash)
        }
        if (-not $verified -or $signature.Length -ne 64) { throw 'Signature P1363 invalide.' }
    } finally {
        $signer.Dispose()
    }
} finally {
    $key.Dispose()
}

$envelope = [ordered]@{
    payload = [Convert]::ToBase64String($payload)
    signature = [Convert]::ToBase64String($signature)
}
$json = ConvertTo-Json -InputObject $envelope -Compress
$bytes = $utf8.GetBytes($json)
if ($bytes.Length -gt 16KB) { throw 'Manifeste trop volumineux (16 Kio maximum).' }
Write-NewFile -Path $target -Bytes $bytes
