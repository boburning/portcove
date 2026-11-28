$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (-not $IsWindows -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
    $env:GITHUB_REPOSITORY -cne 'boburning/portcove' -or
    $env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
    $env:GITHUB_JOB -cne 'windows_recovery_secure_store' -or
    $env:GITHUB_WORKFLOW_REF -cnotmatch '^boburning/portcove/\.github/workflows/native-design-compatibility\.yml@refs/heads/' -or
    $env:GITHUB_RUN_ID -notmatch '^[1-9][0-9]*$' -or $env:GITHUB_SHA -cnotmatch '^[a-f0-9]{40}$') {
    throw 'The recovery secure-store fixture requires its disposable hosted Windows job.'
}

$revision = (& git rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0 -or $revision -cne $env:GITHUB_SHA) { throw 'Unexpected recovery test revision.' }
$changes = & git status --porcelain=v1
if ($LASTEXITCODE -ne 0 -or $changes) { throw 'The recovery test checkout must be clean.' }

$guard = @('scripts/run-rust-tests.mts', '--guard-command', 'cargo')
$example = @('--locked', '-p', 'portcove-core', '--features', 'qualification-fixtures', '--example', 'windows-recovery-secure-store')
& node @guard build @example
if ($LASTEXITCODE -ne 0) { throw 'The Windows credential store observation could not be prepared.' }

$temp = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $temp.PSIsContainer -or ($temp.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Unexpected hosted scratch directory.'
}
$root = Join-Path $temp.FullName "recovery-store-$([guid]::NewGuid())"
$null = New-Item -ItemType Directory -Path $root
$account = 'pcrs-' + ([guid]::NewGuid().ToString('N').Substring(0, 10))
$password = [guid]::NewGuid().ToString('N') + 'aA9!'
$sid = $null

try {
    $env:PORTCOVE_RECOVERY_STORE_ROOT = $root
    & node @guard run @example -- prepare
    if ($LASTEXITCODE -ne 0) { throw 'The positive recovery bundle control could not be prepared.' }

    $secret = [Security.SecureString]::new()
    foreach ($character in $password.ToCharArray()) { $secret.AppendChar($character) }
    $secret.MakeReadOnly()
    $created = New-LocalUser -Name $account -Password $secret -Description 'Disposable Portcove recovery test'
    $sid = $created.SID
    $bundle = Join-Path $root 'bundle'
    $receipt = Join-Path $bundle 'portcove-recovery-bundle.json'
    foreach ($path in @($root, $bundle, $receipt)) {
        $item = Get-Item -LiteralPath $path
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) {
            throw 'Unexpected redirected recovery fixture.'
        }
        $acl = Get-Acl -LiteralPath $path
        # Read only these objects. The source, staging, and bundle content stay private.
        $read = [Security.AccessControl.FileSystemAccessRule]::new($sid, 'ReadAndExecute', 'Allow')
        $acl.AddAccessRule($read)
        Set-Acl -LiteralPath $path -AclObject $acl
    }

    $env:PORTCOVE_RECOVERY_STORE_ACCOUNT = $account
    $env:PORTCOVE_RECOVERY_STORE_PASSWORD = $password
    & node @guard run @example -- observe 2>&1 | Tee-Object -Variable output
    if ($LASTEXITCODE -ne 0 -or -not ($output -match '"outcome":"recovery_secure_store_denial_verified"')) {
        throw 'The production Core secure-store denial and explicit readback were not verified.'
    }
} finally {
    Remove-Item Env:PORTCOVE_RECOVERY_STORE_ROOT -ErrorAction SilentlyContinue
    Remove-Item Env:PORTCOVE_RECOVERY_STORE_ACCOUNT -ErrorAction SilentlyContinue
    Remove-Item Env:PORTCOVE_RECOVERY_STORE_PASSWORD -ErrorAction SilentlyContinue
    if ($null -ne $sid) {
        $user = Get-LocalUser -Name $account
        if ($user.SID.Value -cne $sid.Value) { throw 'The disposable account identity changed before cleanup.' }
        Remove-LocalUser -SID $sid
        if (Get-LocalUser -SID $sid -ErrorAction SilentlyContinue) { throw 'The disposable account still exists.' }
        Write-Output 'The disposable Windows account was removed.'
    }
}
