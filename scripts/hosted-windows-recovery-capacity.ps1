$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

if (-not $IsWindows -or $env:GITHUB_ACTIONS -cne 'true' -or
    $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or
    $env:GITHUB_REPOSITORY -cne 'boburning/portcove' -or
    $env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or
    $env:GITHUB_JOB -cne 'windows_recovery_capacity' -or
    $env:GITHUB_WORKFLOW_REF -cnotmatch '^boburning/portcove/\.github/workflows/native-design-compatibility\.yml@refs/heads/' -or
    $env:GITHUB_RUN_ID -notmatch '^[1-9][0-9]*$' -or $env:GITHUB_SHA -cnotmatch '^[a-f0-9]{40}$') {
    throw 'The recovery capacity fixture requires its disposable hosted Windows job.'
}

$revision = (& git rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0 -or $revision -cne $env:GITHUB_SHA) { throw 'Unexpected recovery test revision.' }
$changes = & git status --porcelain=v1
if ($LASTEXITCODE -ne 0 -or $changes) { throw 'The recovery test checkout must be clean.' }

$test = 'library_recovery_bundle::execution::tests::a_full_filesystem_leaves_the_exact_recovery_copy_resumable'
$compile = @('scripts/run-rust-tests.mts', '--guard-command', 'cargo', 'test', '--locked', '-p', 'portcove-core', '--lib')
& node @compile --no-run
if ($LASTEXITCODE -ne 0) { throw 'The Windows recovery test executable could not be prepared.' }

$temp = Get-Item -LiteralPath $env:RUNNER_TEMP
if (-not $temp.PSIsContainer -or ($temp.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
    $temp.FullName -notmatch '^[A-Za-z]:\\[^"\r\n]+$') { throw 'Unexpected hosted scratch directory.' }
$work = Join-Path $temp.FullName "recovery-capacity-$([guid]::NewGuid())"
$null = New-Item -ItemType Directory -Path $work
$imagePath = Join-Path $work 'recovery-capacity.vhdx'
$diskpartScript = Join-Path $work 'create-disk.txt'
$diskpart = Join-Path ([Environment]::SystemDirectory) 'diskpart.exe'
$before = @(Get-Disk | Select-Object -ExpandProperty Number)

try {
    "create vdisk file=`"$imagePath`" maximum=96 type=expandable" |
        Set-Content -LiteralPath $diskpartScript -Encoding ascii
    & $diskpart /s $diskpartScript
    if ($LASTEXITCODE -ne 0) { throw "DiskPart failed with exit $LASTEXITCODE." }
    $file = Get-Item -LiteralPath $imagePath
    if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'The created image is not a regular file.'
    }
    $image = Mount-DiskImage -ImagePath $imagePath -NoDriveLetter -Access ReadWrite -PassThru
    if (-not $image.Attached -or $image.ImagePath -ine $imagePath -or $image.Size -ne 96MB) {
        throw 'The mounted image does not match the bounded fixture.'
    }
    $disks = @($image | Get-Disk)
    if ($disks.Count -ne 1) { throw 'The image did not identify one disk.' }
    $disk = $disks[0]
    if ($disk.Number -in $before -or $disk.Size -ne 96MB -or $disk.PartitionStyle -ne 'RAW' -or
        $disk.IsBoot -or $disk.IsSystem -or $disk.IsReadOnly -or $disk.IsOffline) {
        throw 'The disk is outside the new writable image boundary.'
    }
    $partition = $disk | Initialize-Disk -PartitionStyle MBR -PassThru |
        New-Partition -UseMaximumSize -AssignDriveLetter
    if ($partition.DiskNumber -ne $disk.Number -or [string]$partition.DriveLetter -notmatch '^[A-Z]$') {
        throw 'Unexpected partition identity.'
    }
    $volume = Format-Volume -Partition $partition -FileSystem NTFS -NewFileSystemLabel 'PortcoveRecoveryTest' -Confirm:$false
    if ($volume.DriveLetter -ne $partition.DriveLetter -or $volume.FileSystem -ne 'NTFS' -or
        $volume.Size -gt 96MB -or $volume.SizeRemaining -lt 64MB) {
        throw 'Unexpected formatted fixture volume.'
    }
    $fixture = "$($partition.DriveLetter):\portcove-recovery-test"
    $null = New-Item -ItemType Directory -Path $fixture
    $env:PORTCOVE_RECOVERY_TEST_MOUNT = $fixture
    [ordered]@{
        revision = $revision
        image_os = $env:ImageOS
        image_version = $env:ImageVersion
        run = $env:GITHUB_RUN_ID
        disk_bytes = $disk.Size
        volume_bytes = $volume.Size
        available_bytes = $volume.SizeRemaining
        filesystem = $volume.FileSystem
    } | ConvertTo-Json
    & node @compile $test -- --ignored --exact 2>&1 |
        Tee-Object -Variable output | ForEach-Object { Write-Host $_ }
    $status = $LASTEXITCODE
    if ($status -ne 0 -or -not ($output -match "^test $test \.\.\. ok$") -or
        -not ($output -match '^test result: ok\. 1 passed; 0 failed;')) {
        throw 'The exact Windows recovery capacity test did not pass.'
    }
} finally {
    Remove-Item Env:PORTCOVE_RECOVERY_TEST_MOUNT -ErrorAction SilentlyContinue
    if (Test-Path -LiteralPath $imagePath -PathType Leaf) {
        $image = Get-DiskImage -ImagePath $imagePath
        if ($image.ImagePath -ine $imagePath) { throw 'Image identity changed before cleanup.' }
        if ($image.Attached) { Dismount-DiskImage -ImagePath $imagePath | Out-Null }
        if ((Get-DiskImage -ImagePath $imagePath).Attached) { throw 'The test image is still attached.' }
        Write-Host 'The owned recovery test image is detached.'
    }
}
