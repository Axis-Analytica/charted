# Signs one file with Azure Artifact Signing: Tauri calls this for charted.exe, the
# installers and the uninstaller (packaging/release.mjs names it as the sign command), and
# release.yml for DuckDB's library.
#   sign-windows.ps1 -Prepare      fetches Microsoft's signing library
#   sign-windows.ps1 <file>        signs it, and fails unless the signature then holds
# Reads AZURE_TENANT_ID, AZURE_CLIENT_ID, AZURE_CLIENT_SECRET (by Microsoft's library
# itself), and AZURE_SIGNING_ENDPOINT, AZURE_SIGNING_ACCOUNT, AZURE_SIGNING_PROFILE.
param([string]$File, [switch]$Prepare)
$ErrorActionPreference = 'Stop'
$tools = Join-Path $env:RUNNER_TEMP 'artifact-signing'
$dlib = Join-Path $tools 'Microsoft.ArtifactSigning.Client\bin\x64\Azure.CodeSigning.Dlib.dll'
$metadata = Join-Path $tools 'metadata.json'

if ($Prepare) {
  nuget install Microsoft.ArtifactSigning.Client -Version 1.0.151 -ExcludeVersion -OutputDirectory $tools
  if ($LASTEXITCODE -ne 0) { throw "couldn't fetch Microsoft's signing library" }
  if (-not (Test-Path $dlib)) { throw "no signing library at $dlib" }
  foreach ($name in 'ENDPOINT', 'ACCOUNT', 'PROFILE') {
    if (-not [Environment]::GetEnvironmentVariable("AZURE_SIGNING_$name")) { throw "AZURE_SIGNING_$name isn't set" }
  }
  @{
    Endpoint               = $env:AZURE_SIGNING_ENDPOINT
    CodeSigningAccountName = $env:AZURE_SIGNING_ACCOUNT
    CertificateProfileName = $env:AZURE_SIGNING_PROFILE
    # Only the credentials given here, never whatever else the machine is signed in to.
    ExcludeCredentials     = @('ManagedIdentityCredential', 'WorkloadIdentityCredential', 'SharedTokenCacheCredential', 'VisualStudioCredential', 'VisualStudioCodeCredential', 'AzureCliCredential', 'AzurePowerShellCredential', 'AzureDeveloperCliCredential', 'InteractiveBrowserCredential')
  } | ConvertTo-Json | Set-Content -Encoding utf8 $metadata
  exit 0
}

if (-not (Test-Path $File)) { throw "no file to sign at '$File'" }
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" |
  Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $signtool) { throw 'the Windows SDK has no signtool here' }
# The certificate lives three days: the time stamp is what keeps the signature good.
& $signtool.FullName sign /v /fd SHA256 /tr 'http://timestamp.acs.microsoft.com' /td SHA256 /d 'charted' /dlib $dlib /dmdf $metadata $File
if ($LASTEXITCODE -ne 0) { throw "signing $File failed" }
& $signtool.FullName verify /pa /tw $File
if ($LASTEXITCODE -ne 0) { throw "$File isn't properly signed" }
