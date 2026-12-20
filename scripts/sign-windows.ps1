# Tauri calls this once per Windows binary while bundling, before the updater
# minisign signature is computed. Signing after tauri-action would change the
# installer bytes and the updater would refuse the download.
param(
  [Parameter(Mandatory = $true, Position = 0)]
  [string]$Path
)

$ErrorActionPreference = 'Stop'

foreach ($key in @(
    'AZURE_ARTIFACT_SIGNING_ENDPOINT',
    'AZURE_ARTIFACT_SIGNING_ACCOUNT',
    'AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE'
  )) {
  $value = [Environment]::GetEnvironmentVariable($key)
  if ([string]::IsNullOrWhiteSpace($value)) {
    throw "Windows Artifact Signing cannot sign $Path because $key is empty."
  }
}

if (-not (Test-Path -LiteralPath $Path)) {
  throw "Windows Artifact Signing was asked to sign a missing file: $Path"
}

Import-Module ArtifactSigning -RequiredVersion 0.1.24

# azure/login already opened an Azure CLI session through GitHub OIDC. The other
# DefaultAzureCredential sources are excluded so a leftover client secret cannot
# silently replace that session.
Invoke-ArtifactSigning `
  -Endpoint $env:AZURE_ARTIFACT_SIGNING_ENDPOINT `
  -CodeSigningAccountName $env:AZURE_ARTIFACT_SIGNING_ACCOUNT `
  -CertificateProfileName $env:AZURE_ARTIFACT_SIGNING_CERTIFICATE_PROFILE `
  -Files $Path `
  -FileDigest SHA256 `
  -TimestampRfc3161 'http://timestamp.acs.microsoft.com' `
  -TimestampDigest SHA256 `
  -Description 'Orbiter' `
  -ExcludeEnvironmentCredential `
  -ExcludeWorkloadIdentityCredential `
  -ExcludeManagedIdentityCredential `
  -ExcludeSharedTokenCacheCredential `
  -ExcludeVisualStudioCredential `
  -ExcludeVisualStudioCodeCredential `
  -ExcludeAzurePowerShellCredential `
  -ExcludeAzureDeveloperCliCredential `
  -ExcludeInteractiveBrowserCredential
