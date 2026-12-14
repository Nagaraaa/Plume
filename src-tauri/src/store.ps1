$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$start = @{}
try {
    Get-StartApps | ForEach-Object {
        if ($_.AppID.Contains('!')) { $start[$_.AppID.Split('!')[0]] = $_.Name }
    }
} catch {}
$rows = @(Get-AppxPackage -PackageTypeFilter Main | Where-Object {
    -not $_.IsFramework -and -not $_.IsResourcePackage -and $_.SignatureKind -ne 'System'
} | ForEach-Object {
    $label = $start[$_.PackageFamilyName]
    if (-not $label) { $label = ($_.Name -replace '^Microsoft\.', '') }
    $org = [regex]::Match($_.Publisher, '(?:^|, )CN=([^,]+)').Groups[1].Value
    if ($org -match '^[A-Fa-f0-9-]{32,}$') { $org = '' }
    $logo = ''
    try {
        $manifest = Get-AppxPackageManifest -Package $_.PackageFullName
        $app = @($manifest.Package.Applications.Application)[0]
        $logo = [string]$app.VisualElements.Square44x44Logo
        if (!$logo) { $logo = [string]$manifest.Package.Properties.Logo }
    } catch {}
    [pscustomobject]@{
        icon = $logo
        id = ('store:' + $_.PackageFullName)
        name = [string]$label
        publisher = [string]$org
        version = [string]$_.Version
        location = [string]$_.InstallLocation
        family = [string]$_.PackageFamilyName
        protected = [bool]$_.NonRemovable
    }
})
ConvertTo-Json -InputObject $rows -Compress -Depth 3
