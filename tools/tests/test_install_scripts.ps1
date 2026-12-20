# Regression tests for the shared custom -InstallDir data-loss fixes in
# tools/install.ps1 and tools/uninstall.ps1. Runs under Windows PowerShell
# 5.1 and PowerShell 7 (incl. Linux pwsh). PATH behaviour is tested against
# stubbed Get-UserPath/Set-UserPath fakes, so a normal run never touches the
# real registry PATH, the real Start Menu shortcut, or running processes.
# The only real-registry end-to-end part is opt-in via the environment
# variable MAXTOKENS_RUN_E2E_INSTALL_TESTS=1 (CI sets it on a disposable
# runner; the Python wrapper explicitly unsets it).
#
#   pwsh -NoProfile -ExecutionPolicy Bypass -File tools/tests/test_install_scripts.ps1
#
# Dot-sourcing the installers defines their helper functions without running
# an install/uninstall: both scripts guard their main body on
# $MyInvocation.InvocationName -ne '.'.
#Requires -Version 5.1
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
if (-not $env:TEMP) { $env:TEMP = [IO.Path]::GetTempPath() }
$script:RepoRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\..')).Path
$script:Checks = 0

function Assert-True([bool]$Condition, [string]$Message) {
    $script:Checks++
    if (-not $Condition) { throw "FAIL: $Message" }
    Write-Host "ok - $Message"
}

function Assert-Equal([string]$Expected, [string]$Actual, [string]$Message) {
    $script:Checks++
    if ($Expected -cne $Actual) { throw "FAIL: $Message (expected '$Expected', got '$Actual')" }
    Write-Host "ok - $Message"
}

function Write-TestFile([string]$Path, [string]$Content) {
    $parent = Split-Path -Parent $Path
    if ($parent -and -not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    Set-Content -LiteralPath $Path -Value $Content -Encoding UTF8
}

function Read-TestFile([string]$Path) {
    return ((Get-Content -LiteralPath $Path -Raw).Trim())
}

$Root = Join-Path $env:TEMP ('maxtokens-script-tests-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $Root -Force | Out-Null
$origUserPath = $null
$shortcutBackup = $null
$shortcutExistedBefore = $false

try {
    . (Join-Path $script:RepoRoot 'tools\install.ps1')
    . (Join-Path $script:RepoRoot 'tools\uninstall.ps1')

    # Parse check (same gate as CI, harmless on any host).
    foreach ($name in 'install.ps1', 'uninstall.ps1') {
        $tokens = $null; $errors = $null
        [void][System.Management.Automation.Language.Parser]::ParseFile((Join-Path $script:RepoRoot "tools\$name"), [ref]$tokens, [ref]$errors)
        Assert-True ($errors.Count -eq 0) "$name parses"
    }

    # ---- binDir payload (what a release zip ships) ------------------------
    $binDir = Join-Path $Root 'bin'
    Write-TestFile (Join-Path $binDir 'LICENSE') 'ours license v1'
    Write-TestFile (Join-Path $binDir 'README.md') 'ours readme v1'
    Write-TestFile (Join-Path $binDir 'helper.dll') 'ours dll v1'

    # ---- 1. shared folder, no receipt: sentinels must survive an install --
    $shared = Join-Path $Root 'shared'
    Write-TestFile (Join-Path $shared 'LICENSE') 'SENTINEL license'
    Write-TestFile (Join-Path $shared 'README.md') 'SENTINEL readme'
    Write-TestFile (Join-Path $shared 'helper.dll') 'SENTINEL dll'
    Write-TestFile (Join-Path $shared 'update.log') 'SENTINEL log'
    Write-TestFile (Join-Path $shared 'maxtokens.exe.new') 'SENTINEL staging'
    $recorded = @{}
    foreach ($doc in @('LICENSE', 'README.md', 'helper.dll')) {
        Copy-OwnedAuxFile -Source (Join-Path $binDir $doc) -DestDir $shared -Name $doc -Receipt $null -IsDefaultDir $false -Recorded $recorded
    }
    Assert-Equal 'SENTINEL license' (Read-TestFile (Join-Path $shared 'LICENSE')) 'install leaves unrelated LICENSE alone'
    Assert-Equal 'SENTINEL readme' (Read-TestFile (Join-Path $shared 'README.md')) 'install leaves unrelated README.md alone'
    Assert-Equal 'SENTINEL dll' (Read-TestFile (Join-Path $shared 'helper.dll')) 'install leaves unrelated DLL alone'
    Assert-True (-not $recorded.ContainsKey('LICENSE')) 'skipped LICENSE is not recorded as ours'

    # ---- 1b. identical content still does not prove ownership -------------
    # A pre-existing byte-identical file in a shared folder must NOT be
    # adopted (recorded): uninstall would then delete someone else's file.
    $identical = Join-Path $Root 'identical'
    Write-TestFile (Join-Path $identical 'maxtokens.exe') 'exe'
    Write-TestFile (Join-Path $identical 'LICENSE') 'ours license v1'
    $recordedIdentical = @{}
    Copy-OwnedAuxFile -Source (Join-Path $binDir 'LICENSE') -DestDir $identical -Name 'LICENSE' -Receipt $null -IsDefaultDir $false -Recorded $recordedIdentical
    Assert-True (-not $recordedIdentical.ContainsKey('LICENSE')) 'byte-identical pre-existing LICENSE is not adopted in a shared folder'
    Write-InstallReceipt -Dir $identical -Files $recordedIdentical -PathAdded $false
    Remove-InstallFiles -Dir $identical -Receipt (Read-InstallReceipt $identical) -IsDefaultDir $false
    Assert-Equal 'ours license v1' (Read-TestFile (Join-Path $identical 'LICENSE')) 'unadopted identical LICENSE survives uninstall'

    # ---- 2. fresh folder: install records; owned upgrade replaces ---------
    $fresh = Join-Path $Root 'fresh'
    New-Item -ItemType Directory -Path $fresh -Force | Out-Null
    $recorded = @{}
    foreach ($doc in @('LICENSE', 'README.md', 'helper.dll')) {
        Copy-OwnedAuxFile -Source (Join-Path $binDir $doc) -DestDir $fresh -Name $doc -Receipt $null -IsDefaultDir $false -Recorded $recorded
    }
    Assert-Equal 'ours readme v1' (Read-TestFile (Join-Path $fresh 'README.md')) 'install into empty folder copies README.md'
    Write-InstallReceipt -Dir $fresh -Files $recorded -PathAdded $false
    $receipt = Read-InstallReceipt $fresh
    Assert-True ($null -ne $receipt) 'receipt round-trips'
    Assert-True ($receipt.pathAdded -eq $false) 'receipt pathAdded round-trips'
    Assert-True ((Get-ReceiptFileHash $receipt 'README.md') -eq (Get-FileSha256 (Join-Path $fresh 'README.md'))) 'receipt records the README.md hash'

    Write-TestFile (Join-Path $binDir 'README.md') 'ours readme v2'
    Copy-OwnedAuxFile -Source (Join-Path $binDir 'README.md') -DestDir $fresh -Name 'README.md' -Receipt $receipt -IsDefaultDir $false -Recorded $recorded
    Assert-Equal 'ours readme v2' (Read-TestFile (Join-Path $fresh 'README.md')) 'upgrade replaces a receipt-owned README.md'

    # A user edit after install breaks ownership: never clobber it.
    $receipt = Read-InstallReceipt $fresh
    Write-TestFile (Join-Path $fresh 'README.md') 'user edited readme'
    Write-TestFile (Join-Path $binDir 'README.md') 'ours readme v3'
    Copy-OwnedAuxFile -Source (Join-Path $binDir 'README.md') -DestDir $fresh -Name 'README.md' -Receipt $receipt -IsDefaultDir $false -Recorded $recorded
    Assert-Equal 'user edited readme' (Read-TestFile (Join-Path $fresh 'README.md')) 'install never overwrites a user-modified file'

    # ---- 3. uninstall, shared legacy (no receipt): only the exe goes ------
    $legacyShared = Join-Path $Root 'legacy-shared'
    Write-TestFile (Join-Path $legacyShared 'maxtokens.exe') 'exe'
    Write-TestFile (Join-Path $legacyShared 'LICENSE') 'SENTINEL license'
    Write-TestFile (Join-Path $legacyShared 'README.md') 'SENTINEL readme'
    Write-TestFile (Join-Path $legacyShared 'update.log') 'SENTINEL log'
    Write-TestFile (Join-Path $legacyShared 'maxtokens.exe.new') 'SENTINEL staging'
    Write-TestFile (Join-Path $legacyShared ('maxtokens.exe.new.' + [guid]::NewGuid().ToString('N'))) 'our staging leftover'
    Write-TestFile (Join-Path $legacyShared 'keep.txt') 'keep'
    Remove-InstallFiles -Dir $legacyShared -Receipt $null -IsDefaultDir $false
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $legacyShared 'maxtokens.exe'))) 'legacy shared uninstall removes the exe'
    Assert-Equal 'SENTINEL license' (Read-TestFile (Join-Path $legacyShared 'LICENSE')) 'legacy shared uninstall leaves LICENSE'
    Assert-Equal 'SENTINEL readme' (Read-TestFile (Join-Path $legacyShared 'README.md')) 'legacy shared uninstall leaves README.md'
    Assert-Equal 'SENTINEL log' (Read-TestFile (Join-Path $legacyShared 'update.log')) 'legacy shared uninstall leaves update.log'
    Assert-Equal 'SENTINEL staging' (Read-TestFile (Join-Path $legacyShared 'maxtokens.exe.new')) 'legacy shared uninstall leaves the fixed-name staging file'
    # NB: -Filter 'maxtokens.exe.new.*' also matches the sentinel in PS 5.1
    # (legacy wildcard semantics), so count by the GUID regex directly. In a
    # shared folder even a GUID-shaped staging name may be someone else's
    # file: it must be left alone.
    Assert-True (@(Get-ChildItem -LiteralPath $legacyShared | Where-Object { $_.Name -match '^maxtokens\.exe\.new\.[0-9a-fA-F]{32}$' }).Count -eq 1) 'GUID-shaped staging file in a shared folder is left alone'
    Assert-True (Test-Path -LiteralPath $legacyShared) 'non-empty shared folder itself is left in place'

    # ---- 4. uninstall with receipt: owned files go, the rest stays --------
    $ownedDir = Join-Path $Root 'owned'
    New-Item -ItemType Directory -Path $ownedDir -Force | Out-Null
    Write-TestFile (Join-Path $ownedDir 'maxtokens.exe') 'exe'
    Write-TestFile (Join-Path $ownedDir 'LICENSE') 'ours license v1'
    Write-TestFile (Join-Path $ownedDir 'helper.dll') 'ours dll v1'
    Write-TestFile (Join-Path $ownedDir 'README.md') 'SENTINEL readme (predates install)'
    Write-TestFile (Join-Path $ownedDir 'update.log') 'someone elses log'
    $ownedFiles = @{
        'LICENSE'    = Get-FileSha256 (Join-Path $ownedDir 'LICENSE')
        'helper.dll' = Get-FileSha256 (Join-Path $ownedDir 'helper.dll')
    }
    Write-InstallReceipt -Dir $ownedDir -Files $ownedFiles -PathAdded $false
    Remove-InstallFiles -Dir $ownedDir -Receipt (Read-InstallReceipt $ownedDir) -IsDefaultDir $false
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $ownedDir 'maxtokens.exe'))) 'owned uninstall removes the exe'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $ownedDir 'LICENSE'))) 'owned uninstall removes the recorded LICENSE'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $ownedDir 'helper.dll'))) 'owned uninstall removes the recorded DLL'
    # The app writes update.log only in the default dir, so a custom-dir
    # update.log is never ours - not even one that appeared after install.
    Assert-Equal 'someone elses log' (Read-TestFile (Join-Path $ownedDir 'update.log')) 'custom update.log is never deleted, even when it appeared later'
    Assert-Equal 'SENTINEL readme (predates install)' (Read-TestFile (Join-Path $ownedDir 'README.md')) 'owned uninstall leaves the unrecorded README.md'
    Assert-True (-not (Test-Path -LiteralPath (Get-ReceiptPath $ownedDir))) 'owned uninstall removes the receipt itself'

    # ---- 5. uninstall, dedicated default folder, legacy (no receipt) ------
    $defaultLike = Join-Path $Root 'default-like'
    Write-TestFile (Join-Path $defaultLike 'maxtokens.exe') 'exe'
    Write-TestFile (Join-Path $defaultLike 'LICENSE') 'ours license'
    Write-TestFile (Join-Path $defaultLike 'README.md') 'ours readme'
    Write-TestFile (Join-Path $defaultLike 'update.log') 'app log'
    Write-TestFile (Join-Path $defaultLike 'maxtokens.exe.new') 'legacy staging'
    Write-TestFile (Join-Path $defaultLike ('maxtokens.exe.new.' + [guid]::NewGuid().ToString('N'))) 'guid staging'
    Remove-InstallFiles -Dir $defaultLike -Receipt $null -IsDefaultDir $true
    Assert-True (-not (Test-Path -LiteralPath $defaultLike)) 'legacy default uninstall removes our files (incl. update.log and staging) and the now-empty folder'

    # ---- 5c. default folder with receipt: log/staging cleanup applies -----
    $defaultReceipt = Join-Path $Root 'default-receipt'
    Write-TestFile (Join-Path $defaultReceipt 'maxtokens.exe') 'exe'
    Write-TestFile (Join-Path $defaultReceipt 'LICENSE') 'ours license'
    Write-TestFile (Join-Path $defaultReceipt 'update.log') 'app log'
    Write-TestFile (Join-Path $defaultReceipt ('maxtokens.exe.new.' + [guid]::NewGuid().ToString('N'))) 'guid staging'
    $defaultFiles = @{ 'LICENSE' = Get-FileSha256 (Join-Path $defaultReceipt 'LICENSE') }
    Write-InstallReceipt -Dir $defaultReceipt -Files $defaultFiles -PathAdded $false
    Remove-InstallFiles -Dir $defaultReceipt -Receipt (Read-InstallReceipt $defaultReceipt) -IsDefaultDir $true
    Assert-True (-not (Test-Path -LiteralPath $defaultReceipt)) 'default-folder uninstall removes update.log and GUID staging (the app owns both there)'

    # ---- 5d. receipt names are untrusted: plain names only, malformed = none
    foreach ($case in @(
            @{ Name = 'LICENSE'; Ok = $true },
            @{ Name = 'helper.dll'; Ok = $true },
            @{ Name = '../evil.dll'; Ok = $false },
            @{ Name = 'sub\evil.dll'; Ok = $false },
            @{ Name = 'a/b.dll'; Ok = $false },
            @{ Name = 'C:\evil.dll'; Ok = $false },
            @{ Name = 'C:evil.dll'; Ok = $false },
            @{ Name = '*.dll'; Ok = $false },
            @{ Name = 'evil?.dll'; Ok = $false },
            @{ Name = 'CON.dll'; Ok = $false },
            @{ Name = 'evil.dll '; Ok = $false },
            @{ Name = 'evil.dll.'; Ok = $false },
            @{ Name = '..'; Ok = $false },
            @{ Name = ''; Ok = $false }
        )) {
        Assert-True ((Test-PlainFileName $case.Name) -eq $case.Ok) "plain-name check: '$($case.Name)'"
    }

    # A hand-crafted receipt with traversal/drive/wildcard entries must be
    # rejected wholesale: nothing is resolved outside the folder, and even
    # the well-formed entry in it is not acted on.
    $traversalDir = Join-Path $Root 'traversal'
    Write-TestFile (Join-Path $traversalDir 'maxtokens.exe') 'exe'
    Write-TestFile (Join-Path $traversalDir 'good.dll') 'good dll'
    Write-TestFile (Join-Path $traversalDir 'sub\evil.dll') 'nested sentinel'
    Write-TestFile (Join-Path $Root 'evil.dll') 'parent sentinel'
    $evilHash = Get-FileSha256 (Join-Path $Root 'evil.dll')
    $goodHash = Get-FileSha256 (Join-Path $traversalDir 'good.dll')
    $crafted = '{"format":1,"pathAdded":true,"files":{"../evil.dll":"' + $evilHash +
        '","sub\\evil.dll":"' + $evilHash + '","C:\\evil.dll":"' + $evilHash +
        '","*.dll":"' + $evilHash + '","good.dll":"' + $goodHash + '"}}'
    Write-TestFile (Get-ReceiptPath $traversalDir) $crafted
    $craftedReceipt = Read-InstallReceipt $traversalDir
    Assert-True ($null -eq $craftedReceipt) 'receipt with traversal/drive/wildcard names is rejected wholesale'
    Remove-InstallFiles -Dir $traversalDir -Receipt $craftedReceipt -IsDefaultDir $false
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $traversalDir 'maxtokens.exe'))) 'rejected-receipt uninstall still removes the exe (explicit target)'
    Assert-Equal 'parent sentinel' (Read-TestFile (Join-Path $Root 'evil.dll')) 'parent folder untouched by traversal receipt entry'
    Assert-Equal 'nested sentinel' (Read-TestFile (Join-Path $traversalDir 'sub\evil.dll')) 'nested sentinel untouched by traversal receipt entry'
    Assert-Equal 'good dll' (Read-TestFile (Join-Path $traversalDir 'good.dll')) 'well-formed entry in a malformed receipt is not acted on'

    # Hand-built (unvalidated) receipt object: ownership checks still refuse
    # non-plain names before ever resolving a path.
    $manualReceipt = [pscustomobject]@{ format = 1; pathAdded = $true; files = [pscustomobject]@{ '../evil.dll' = $evilHash } }
    Assert-True (-not (Test-ReceiptOwnsFile $manualReceipt $traversalDir '../evil.dll')) 'ownership check refuses a traversal name outright'
    Assert-True ($null -eq (Get-ReceiptFileHash $manualReceipt '../evil.dll')) 'hash lookup refuses a traversal name outright'

    # Other malformed shapes also read as no receipt.
    $malformedDir = Join-Path $Root 'malformed'
    New-Item -ItemType Directory -Path $malformedDir -Force | Out-Null
    foreach ($json in @(
            '{"format":1,"files":"oops","pathAdded":false}',
            '{"format":1,"files":{},"pathAdded":"yes"}',
            '{"format":1,"files":{"x.dll":"nothex"},"pathAdded":false}',
            '{"format":2,"files":{},"pathAdded":false}',
            'not json at all'
        )) {
        Write-TestFile (Get-ReceiptPath $malformedDir) $json
        Assert-True ($null -eq (Read-InstallReceipt $malformedDir)) "malformed receipt rejected: $json"
    }

    # ---- 5b. PATH entry matching (pure; no registry) ----------------------
    $env:MTTESTDIR = Join-Path $Root 'pathtarget'
    Assert-True (Test-PathEntryMatches $env:MTTESTDIR $env:MTTESTDIR) 'PATH match: identical entry'
    Assert-True (Test-PathEntryMatches "$env:MTTESTDIR\" $env:MTTESTDIR) 'PATH match: trailing separator ignored'
    Assert-True (Test-PathEntryMatches ('"' + $env:MTTESTDIR + '"') $env:MTTESTDIR) 'PATH match: quoted entry'
    Assert-True (Test-PathEntryMatches '%MTTESTDIR%' $env:MTTESTDIR) 'PATH match: %VAR% entry expands'
    Assert-True (-not (Test-PathEntryMatches (Join-Path $Root 'other') $env:MTTESTDIR)) 'PATH match: different folder does not match'
    Remove-Item Env:MTTESTDIR

    # ---- 6. PATH behaviour against stubbed registry fakes ---------------
    # Replacing Get-UserPath/Set-UserPath here affects every helper called
    # below (PowerShell resolves commands dynamically): nothing in this
    # section touches the real HKCU PATH. Runs on any host incl. Linux pwsh.
    $script:StubPathValue = 'C:\Windows;C:\Tools'
    $script:StubPathKind = 'ExpandString'
    $script:StubPathWrites = 0
    function Get-UserPath { return [pscustomobject]@{ Value = $script:StubPathValue; Kind = $script:StubPathKind } }
    function Set-UserPath([string]$value, [string]$kind) {
        $script:StubPathValue = $value
        $script:StubPathKind = $kind
        $script:StubPathWrites = $script:StubPathWrites + 1
    }
    Assert-True (Add-InstallDirToUserPath 'D:\Apps\MaxTokens') 'stub PATH: installer adds a missing entry and reports it'
    Assert-True (Test-UserPathHas 'D:\Apps\MaxTokens') 'stub PATH: added entry is present'
    Assert-True (-not (Add-InstallDirToUserPath 'D:\Apps\MaxTokens')) 'stub PATH: adding an existing entry is a no-op'
    $stubWrites = $script:StubPathWrites
    $receiptNoAdd = [pscustomobject]@{ format = 1; files = [pscustomobject]@{}; pathAdded = $false }
    Remove-OwnedPathEntry -Dir 'D:\Apps\MaxTokens' -Receipt $receiptNoAdd -IsDefaultDir $false
    Assert-True (Test-UserPathHas 'D:\Apps\MaxTokens') 'stub PATH: pre-existing entry kept when receipt says installer did not add it'
    Assert-True ($script:StubPathWrites -eq $stubWrites) 'stub PATH: keeping an entry performs no registry write'
    $receiptAdded = [pscustomobject]@{ format = 1; files = [pscustomobject]@{}; pathAdded = $true }
    Remove-OwnedPathEntry -Dir 'D:\Apps\MaxTokens' -Receipt $receiptAdded -IsDefaultDir $false
    Assert-True (-not (Test-UserPathHas 'D:\Apps\MaxTokens')) 'stub PATH: entry removed when receipt says the installer added it'
    Assert-True (Test-UserPathHas 'C:\Tools') 'stub PATH: unrelated entries are kept'
    Remove-OwnedPathEntry -Dir 'C:\Tools' -Receipt $null -IsDefaultDir $false
    Assert-True (Test-UserPathHas 'C:\Tools') 'stub PATH: no-receipt custom folder entry is kept'
    Remove-OwnedPathEntry -Dir 'C:\Tools' -Receipt $null -IsDefaultDir $true
    Assert-True (-not (Test-UserPathHas 'C:\Tools')) 'stub PATH: no-receipt default folder entry is removed (legacy)'

    # ---- 6b. opt-in end-to-end (real registry/shortcut/processes) --------
    # Only with MAXTOKENS_RUN_E2E_INSTALL_TESTS=1, e.g. on a disposable CI
    # runner. A normal local or Python-wrapper run never modifies the real
    # user PATH, the real shortcut, or any running process.
    $isWindowsHost = ($env:OS -eq 'Windows_NT')
    $e2eOptIn = ($env:MAXTOKENS_RUN_E2E_INSTALL_TESTS -eq '1')
    $foreignRunning = @()
    if ($isWindowsHost -and $e2eOptIn) {
        $foreignRunning = @(Get-Process -Name 'maxtokens' -ErrorAction SilentlyContinue | Where-Object { $_.Path -and -not $_.Path.StartsWith($Root) })
    }
    if ($isWindowsHost -and $e2eOptIn -and $foreignRunning.Count -eq 0) {
        # Restore the real PATH functions (section 6 replaced them with stubs).
        . (Join-Path $script:RepoRoot 'tools\uninstall.ps1')
        $origUserPath = Get-UserPath
        $shortcutPath = Join-Path ([Environment]::GetFolderPath('Programs')) 'MaxTokens.lnk'
        if (Test-Path -LiteralPath $shortcutPath) {
            $shortcutExistedBefore = $true
            $shortcutBackup = Join-Path $Root 'MaxTokens.lnk.bak'
            Copy-Item -LiteralPath $shortcutPath -Destination $shortcutBackup -Force
        }
        $hostExe = (Get-Process -Id $PID).Path
        $uninstallPs1 = Join-Path $script:RepoRoot 'tools\uninstall.ps1'

        # 6a. Shared PATH entry that predates the install must survive.
        $e2eShared = Join-Path $Root 'e2e-shared'
        Write-TestFile (Join-Path $e2eShared 'maxtokens.exe') 'exe'
        Write-TestFile (Join-Path $e2eShared 'README.md') 'SENTINEL readme'
        Write-TestFile (Join-Path $e2eShared 'update.log') 'SENTINEL log'
        $basePath = ((@($origUserPath.Value -split ';') | Where-Object { $_ -and -not (Test-PathEntryMatches $_ $e2eShared) }) -join ';')
        Set-UserPath (@($basePath, $e2eShared) -join ';') $origUserPath.Kind
        & $hostExe -NoProfile -ExecutionPolicy Bypass -File $uninstallPs1 -InstallDir $e2eShared | Out-Null
        Assert-True ($LASTEXITCODE -eq 0) 'end-to-end shared uninstall exits 0'
        Assert-True (-not (Test-Path -LiteralPath (Join-Path $e2eShared 'maxtokens.exe'))) 'end-to-end shared uninstall removes the exe'
        Assert-Equal 'SENTINEL readme' (Read-TestFile (Join-Path $e2eShared 'README.md')) 'end-to-end shared uninstall leaves README.md'
        Assert-Equal 'SENTINEL log' (Read-TestFile (Join-Path $e2eShared 'update.log')) 'end-to-end shared uninstall leaves update.log'
        Assert-True (Test-UserPathHas $e2eShared) 'end-to-end shared uninstall leaves the pre-existing PATH entry'

        # 6b. Receipt says WE added the PATH entry: it is removed, and only it.
        $e2eOwned = Join-Path $Root 'e2e-owned'
        Write-TestFile (Join-Path $e2eOwned 'maxtokens.exe') 'exe'
        Write-TestFile (Join-Path $e2eOwned 'LICENSE') 'ours license'
        $e2eFiles = @{ 'LICENSE' = Get-FileSha256 (Join-Path $e2eOwned 'LICENSE') }
        Write-InstallReceipt -Dir $e2eOwned -Files $e2eFiles -PathAdded $true
        $basePath = ((@($origUserPath.Value -split ';') | Where-Object { $_ -and -not (Test-PathEntryMatches $_ $e2eOwned) }) -join ';')
        Set-UserPath (@($basePath, $e2eOwned) -join ';') $origUserPath.Kind
        & $hostExe -NoProfile -ExecutionPolicy Bypass -File $uninstallPs1 -InstallDir $e2eOwned | Out-Null
        Assert-True ($LASTEXITCODE -eq 0) 'end-to-end owned uninstall exits 0'
        Assert-True (-not (Test-Path -LiteralPath $e2eOwned)) 'end-to-end owned uninstall removes our files, the receipt and the empty folder'
        Assert-True (-not (Test-UserPathHas $e2eOwned)) 'end-to-end owned uninstall removes the PATH entry the installer added'
    }
    else {
        Write-Host 'skip - real-registry end-to-end checks (opt in with MAXTOKENS_RUN_E2E_INSTALL_TESTS=1 on a disposable Windows runner)'
    }
}
finally {
    if ($null -ne $origUserPath) {
        try { Set-UserPath $origUserPath.Value $origUserPath.Kind } catch { Write-Warning "could not restore the user PATH: $_" }
    }
    # GetFolderPath('Programs') is '' on Linux pwsh: guard before Join-Path.
    $programsFolder = [Environment]::GetFolderPath('Programs')
    if ($programsFolder) {
        $programsShortcut = Join-Path $programsFolder 'MaxTokens.lnk'
        if ($shortcutBackup -and (Test-Path -LiteralPath $shortcutBackup)) {
            try { Copy-Item -LiteralPath $shortcutBackup -Destination $programsShortcut -Force } catch { }
        }
        elseif ((Test-Path -LiteralPath $programsShortcut) -and -not $shortcutExistedBefore -and $origUserPath) {
            # The e2e uninstaller removed the shortcut; only delete one the
            # test itself could have created (no pre-existing one to restore).
            try { Remove-Item -LiteralPath $programsShortcut -Force } catch { }
        }
    }
    if (Test-Path -LiteralPath $Root) {
        try { Remove-Item -LiteralPath $Root -Recurse -Force } catch { }
    }
}

Write-Host ''
Write-Host "All $($script:Checks) checks passed."
