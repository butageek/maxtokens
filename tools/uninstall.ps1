# MaxTokens uninstaller - removes what tools/install.ps1 created: the exe (and
# the LICENSE, README.md, update.log next to it), the Start Menu shortcut, the
# user PATH entry, and the install dir once it is empty. No admin needed.
#
# In PowerShell 7:
#   irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/uninstall.ps1 | iex
# Windows PowerShell 5.1 cannot iex a script with a param block - there,
# download it and run it as a file:
#   powershell -c "irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/uninstall.ps1 -OutFile $env:TEMP\maxtokens-uninstall.ps1; powershell -ExecutionPolicy Bypass -File $env:TEMP\maxtokens-uninstall.ps1"
#
#   powershell -ExecutionPolicy Bypass -File tools\uninstall.ps1 -InstallDir D:\Apps\MaxTokens -PurgeData
#
# Only acts on a folder that holds maxtokens.exe: an explicit -InstallDir that
# does not (a checkout, a shared tools folder) is reported and left alone, and
# so is "not installed" in the default folder - installed elsewhere? Pass
# -InstallDir.
#
# Shared custom -InstallDir: only what the installer recorded in
# .maxtokens-install.json (and that nobody has since modified) is removed;
# an unrelated LICENSE/README.md/update.log/staging file, or a PATH entry
# that predates the install, is left alone. Without a receipt (installs from
# before receipts existed) the dedicated default folder keeps the old
# cleanup, while a custom folder loses only maxtokens.exe. Only the target
# folder is touched - e.g. a custom uninstall no longer deletes update.log
# from the default folder.
#
# MaxTokens keeps almost no data (saved keys live in Windows
# Credential Manager; the settings window's position in
# %APPDATA%\com.butageek.maxtokens), so there is little to lose; -PurgeData also
# deletes that folder, and %APPDATA%\maxtokens should a future version ever keep
# data there.
#Requires -Version 5.1
[CmdletBinding()]
param(
    # Where MaxTokens was installed. Default: %LOCALAPPDATA%\MaxTokens
    [string]$InstallDir = '',

    # Also delete the app's data folders under %APPDATA%.
    [switch]$PurgeData,

    # Terminate a running MaxTokens at once instead of asking it to quit first.
    [switch]$Force
)

$ErrorActionPreference = 'Stop'

# Long-form paths: profiles with dots in the name can get an 8.3 short-form
# LOCALAPPDATA, which trips Remove-Item in Windows PowerShell 5.1.
$DefaultInstallDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'MaxTokens'
$InstallDirSupplied = $InstallDir -ne ''
if (-not $InstallDirSupplied) {
    $InstallDir = $DefaultInstallDir
}

function Write-Step([string]$msg) { Write-Host "==> $msg" -ForegroundColor Cyan }
function Write-Note([string]$msg) { Write-Host "    $msg" -ForegroundColor DarkGray }

$ReceiptFileName = '.maxtokens-install.json'

function Get-MaxTokensProcesses {
    try {
        return @(Get-Process -Name 'maxtokens' -ErrorAction SilentlyContinue)
    }
    catch { return @() }
}

# Graceful first (`maxtokens.exe --quit` = the tray's Quit, clean tray-icon
# removal), force after a grace period. Same code as the installer's.
function Stop-MaxTokens {
    param([string]$ExePath)
    $procs = @(Get-MaxTokensProcesses)
    if ($procs.Count -eq 0) { return }

    Write-Note "closing the running MaxTokens ($($procs.Count) process(es))"
    if (-not $Force -and (Test-Path -LiteralPath $ExePath)) {
        try { Start-Process -FilePath $ExePath -ArgumentList '--quit' | Out-Null } catch { }
        $deadline = (Get-Date).AddSeconds(5)
        while ((Get-Date) -lt $deadline -and @(Get-MaxTokensProcesses).Count -gt 0) {
            Start-Sleep -Milliseconds 250
        }
    }
    $left = @(Get-MaxTokensProcesses)
    if ($left.Count -gt 0) {
        Write-Note 'still running: terminating'
        try { $left | Stop-Process -Force -ErrorAction SilentlyContinue } catch { }
    }
    Start-Sleep -Milliseconds 300 # let the OS release the file handle
}

# The user PATH, read raw and written back with its registry kind intact (the
# [Environment]::Get/SetEnvironmentVariable pair would freeze %VAR% entries).
# Follows pound's tools/install.ps1 (MIT, same author).
function Get-UserPath {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment')
    if (-not $key -or $key.GetValueNames() -notcontains 'Path') {
        if ($key) { $key.Close() }
        return [pscustomobject]@{ Value = ''; Kind = 'ExpandString' }
    }
    try {
        $raw = $key.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($raw -is [array]) { $raw = $raw -join ';' } # a REG_MULTI_SZ PATH
        $kind = 'String'
        if ($key.GetValueKind('Path') -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) { $kind = 'ExpandString' }
        return [pscustomobject]@{ Value = [string]$raw; Kind = $kind }
    }
    finally { $key.Close() }
}

function Set-UserPath([string]$value, [string]$kind) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    if (-not $key) { throw 'cannot open HKCU\Environment for writing' }
    try {
        $vk = [Microsoft.Win32.RegistryValueKind]::String
        if ($kind -eq 'ExpandString') { $vk = [Microsoft.Win32.RegistryValueKind]::ExpandString }
        $key.SetValue('Path', $value, $vk)
    }
    finally { $key.Close() }
    # Tell Explorer (and so every new terminal) the environment changed, the
    # way SetEnvironmentVariable would have. Cosmetic on top of the registry
    # write: a failure (Add-Type without a compiler, on Server Core) is a
    # warning, not an abort.
    try {
        if (-not ('MaxTokens.NativeMethods' -as [type])) {
            Add-Type -Namespace MaxTokens -Name NativeMethods -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
        }
        $result = [UIntPtr]::Zero
        [void][MaxTokens.NativeMethods]::SendMessageTimeout([IntPtr]0xFFFF, 0x1A, [UIntPtr]::Zero, 'Environment', 2, 5000, [ref]$result)
    }
    catch {
        Write-Warning "could not broadcast the PATH change; new terminals see it after the next sign-in ($_)."
    }
}

function Remove-StartMenuShortcut {
    Write-Step 'Removing the Start Menu shortcut'
    $shortcutPath = Join-Path ([Environment]::GetFolderPath('Programs')) 'MaxTokens.lnk'
    if (Test-Path -LiteralPath $shortcutPath) {
        try { Remove-Item -LiteralPath $shortcutPath -Force } catch { Write-Warning "could not remove the Start Menu shortcut: $_" }
    }
}

function Test-PathEntryMatches([string]$Entry, [string]$Dir) {
    $seps = [char[]]@('\', '/')
    $normalizedEntry = $Entry.Trim().Trim('"').TrimEnd($seps)
    $normalizedDir = $Dir.Trim().Trim('"').TrimEnd($seps)
    if ([string]::Equals($normalizedEntry, $normalizedDir, [StringComparison]::OrdinalIgnoreCase)) { return $true }
    $expanded = [Environment]::ExpandEnvironmentVariables($normalizedEntry).TrimEnd($seps)
    return [string]::Equals($expanded, $normalizedDir, [StringComparison]::OrdinalIgnoreCase)
}

function Test-UserPathHas([string]$dir) {
    $userPath = Get-UserPath
    foreach ($entry in ($userPath.Value -split ';')) {
        if (Test-PathEntryMatches $entry $dir) { return $true }
    }
    return $false
}

function Remove-PathEntry([string]$dir) {
    $userPath = Get-UserPath
    $entries = @($userPath.Value -split ';')
    $isEntry = { param($e) Test-PathEntryMatches $e $dir }
    if (@($entries | Where-Object { $_ -ne '' -and (& $isEntry $_) }).Count -gt 0) {
        Write-Step 'Removing the PATH entry'
        $kept = @($entries | Where-Object { $_ -ne '' -and -not (& $isEntry $_) })
        Set-UserPath ($kept -join ';') $userPath.Kind
    }
}

# ------------------------------------------------------------ ownership ----
# Same receipt the installer writes (.maxtokens-install.json): a file is
# proven ours when the receipt recorded its SHA-256 and it is still
# byte-identical. Pre-receipt installs have no receipt: in the dedicated
# default folder the old cleanup still applies; in a custom folder only
# maxtokens.exe (the explicit uninstall target) is removed.
function Get-CanonicalDir([string]$Dir) {
    if ($Dir -and (Test-Path -LiteralPath $Dir)) {
        try { return (Resolve-Path -LiteralPath $Dir).Path } catch { }
    }
    return $Dir
}

function Test-SamePath([string]$A, [string]$B) {
    if (-not $A -or -not $B) { return $false }
    $seps = [char[]]@('\', '/')
    return [string]::Equals($A.TrimEnd($seps), $B.TrimEnd($seps), [StringComparison]::OrdinalIgnoreCase)
}

function Get-FileSha256([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    try { return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() } catch { return $null }
}

function Get-ReceiptPath([string]$Dir) { Join-Path $Dir $ReceiptFileName }

# Receipt keys are untrusted input (anyone can write the receipt file):
# only a plain base name may ever be resolved inside the install dir - no
# directory/drive parts, wildcards, trailing dots/spaces or device names.
function Test-PlainFileName([string]$Name) {
    if (-not $Name) { return $false }
    if ($Name -match '[\\/:*?"<>|\x00-\x1f]') { return $false }
    if ($Name.Trim() -ne $Name -or $Name.EndsWith('.')) { return $false }
    if ($Name -in @('.', '..')) { return $false }
    if ([IO.Path]::GetFileName($Name) -cne $Name) { return $false }
    $stem = ($Name -split '\.')[0]
    if ($stem -match '^(?i:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$') { return $false }
    return $true
}

# A receipt that does not fully validate counts as no receipt at all, which
# makes every caller conservative (nothing is deleted on its say-so).
function Read-InstallReceipt([string]$Dir) {
    $path = Get-ReceiptPath $Dir
    if (-not (Test-Path -LiteralPath $path)) { return $null }
    try {
        $receipt = Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
        if ($receipt.format -ne 1) { return $null }
        if ($null -ne $receipt.pathAdded -and $receipt.pathAdded -isnot [bool]) { return $null }
        if ($null -ne $receipt.files) {
            if ($receipt.files -is [string] -or $receipt.files -is [array]) { return $null }
            foreach ($prop in $receipt.files.PSObject.Properties) {
                if (-not (Test-PlainFileName $prop.Name)) { return $null }
                if ($prop.Value -isnot [string] -or $prop.Value -notmatch '^[0-9a-fA-F]{64}$') { return $null }
            }
        }
        return $receipt
    }
    catch { return $null }
}

function Get-ReceiptFileHash($Receipt, [string]$Name) {
    if (-not $Receipt -or -not $Receipt.files) { return $null }
    if (-not (Test-PlainFileName $Name)) { return $null }
    $prop = $Receipt.files.PSObject.Properties[$Name]
    if ($prop) { return [string]$prop.Value }
    return $null
}

function Test-ReceiptOwnsFile($Receipt, [string]$Dir, [string]$Name) {
    if (-not (Test-PlainFileName $Name)) { return $false }
    $recorded = Get-ReceiptFileHash $Receipt $Name
    if (-not $recorded) { return $false }
    $current = Get-FileSha256 (Join-Path $Dir $Name)
    return ($current -and [string]::Equals($current, $recorded, [StringComparison]::OrdinalIgnoreCase))
}

function Remove-AuxFile {
    param([string]$Dir, [string]$Name, $Receipt, [bool]$IsDefaultDir)
    if (-not (Test-PlainFileName $Name)) {
        Write-Note "left receipt entry '$Name' in place (not a plain file name)"
        return
    }
    $path = Join-Path $Dir $Name
    if (-not (Test-Path -LiteralPath $path)) { return }
    $owned = (Test-ReceiptOwnsFile $Receipt $Dir $Name) -or ((-not $Receipt) -and $IsDefaultDir)
    if ($owned) {
        try { Remove-Item -LiteralPath $path -Force } catch { Write-Warning "could not remove ${path}: $_" }
    }
    else {
        Write-Note "left $path in place (not proven to be MaxTokens files - shared folder?)"
    }
}

# The folder itself only once nothing else is in it: a custom -InstallDir may
# be shared, and a non-recursive Remove-Item on a full folder would prompt.
function Remove-IfEmpty([string]$dir) {
    if (-not (Test-Path -LiteralPath $dir)) { return }
    if (@(Get-ChildItem -LiteralPath $dir -Force).Count -eq 0) {
        try { Remove-Item -LiteralPath $dir -Force } catch { Write-Warning "could not remove ${dir}: $_" }
    }
    else {
        Write-Note "left $dir in place (not empty)"
    }
}

# PATH entry: remove only when this install added it (receipt), or for a
# pre-receipt install in the dedicated default folder. A shared folder's
# pre-existing entry belongs to whatever else uses that folder.
function Remove-OwnedPathEntry {
    param([string]$Dir, $Receipt, [bool]$IsDefaultDir)
    if ($Receipt) {
        if ($Receipt.pathAdded) { Remove-PathEntry $Dir }
        elseif (Test-UserPathHas $Dir) { Write-Note 'left the user PATH entry in place (it predates this install)' }
    }
    elseif ($IsDefaultDir) { Remove-PathEntry $Dir }
    elseif (Test-UserPathHas $Dir) { Write-Note 'left the user PATH entry in place (no receipt proves MaxTokens added it)' }
}

function Remove-InstallFiles {
    param([string]$Dir, $Receipt, [bool]$IsDefaultDir)
    Write-Step "Removing $Dir"
    # The exe is the explicit uninstall target: always remove it.
    $exePath = Join-Path $Dir 'maxtokens.exe'
    if (Test-Path -LiteralPath $exePath) {
        try { Remove-Item -LiteralPath $exePath -Force } catch { Write-Warning "could not remove ${exePath}: $_" }
    }
    foreach ($name in @('LICENSE', 'README.md')) {
        Remove-AuxFile -Dir $Dir -Name $name -Receipt $Receipt -IsDefaultDir $IsDefaultDir
    }
    if ($Receipt -and $Receipt.files) {
        foreach ($prop in $Receipt.files.PSObject.Properties) {
            if ($prop.Name -like '*.dll') {
                Remove-AuxFile -Dir $Dir -Name $prop.Name -Receipt $Receipt -IsDefaultDir $IsDefaultDir
            }
        }
    }
    # update.log: the app writes it only in the dedicated default dir
    # (update.rs), so in a custom folder any update.log is not ours - leave
    # it, whenever it appeared. In the default dir it is the app log: remove.
    $logPath = Join-Path $Dir 'update.log'
    if (Test-Path -LiteralPath $logPath) {
        if ($IsDefaultDir) {
            try { Remove-Item -LiteralPath $logPath -Force } catch { Write-Warning "could not remove ${logPath}: $_" }
        }
        else {
            Write-Note "left $logPath in place (the app logs only in the default folder)"
        }
    }
    # Staging leftovers from an interrupted install: remove only in the
    # dedicated default dir. In a shared folder even a GUID-shaped staging
    # name may be another program's file, so it is left (and never claimed).
    $stagingLike = @(Get-ChildItem -LiteralPath $Dir -Filter 'maxtokens.exe.new.*' -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^maxtokens\.exe\.new\.[0-9a-fA-F]{32}$' })
    if ($IsDefaultDir) {
        foreach ($staged in $stagingLike) {
            try { Remove-Item -LiteralPath $staged.FullName -Force } catch { Write-Warning "could not remove $($staged.FullName): $_" }
        }
        if (-not $Receipt) {
            $legacyStaged = Join-Path $Dir 'maxtokens.exe.new'
            if (Test-Path -LiteralPath $legacyStaged) {
                try { Remove-Item -LiteralPath $legacyStaged -Force } catch { Write-Warning "could not remove ${legacyStaged}: $_" }
            }
        }
    }
    elseif ($stagingLike.Count -gt 0) {
        Write-Note "left $($stagingLike.Count) staging file(s) in place (shared folder)"
    }
    if ($Receipt) {
        $receiptPath = Get-ReceiptPath $Dir
        try { Remove-Item -LiteralPath $receiptPath -Force } catch { Write-Warning "could not remove ${receiptPath}: $_" }
    }
    Remove-IfEmpty $Dir
}

# --------------------------------------------------------------- main ------
# Guarded so tools/tests/test_install_scripts.ps1 can dot-source the helpers
# without uninstalling anything; file/iex execution runs as before.
if ($MyInvocation.InvocationName -ne '.') {
$InstallDir = Get-CanonicalDir $InstallDir
$receipt = Read-InstallReceipt $InstallDir
$isDefaultDir = Test-SamePath $InstallDir (Get-CanonicalDir $DefaultInstallDir)
$targetExe = Join-Path $InstallDir 'maxtokens.exe'
if (-not (Test-Path -LiteralPath $targetExe)) {
    $hint = if ($InstallDirSupplied) { ' Pass the folder MaxTokens was installed to.' } else { ' Installed elsewhere? Pass -InstallDir <folder>.' }
    Write-Host "No MaxTokens in $InstallDir - nothing to uninstall.$hint" -ForegroundColor Yellow
}
else {
    Stop-MaxTokens -ExePath $targetExe
    Remove-StartMenuShortcut
    Remove-OwnedPathEntry -Dir $InstallDir -Receipt $receipt -IsDefaultDir $isDefaultDir
    Remove-InstallFiles -Dir $InstallDir -Receipt $receipt -IsDefaultDir $isDefaultDir
    Write-Host 'MaxTokens uninstalled.' -ForegroundColor Green
}

if ($PurgeData) {
    # com.butageek.maxtokens: the app's own folder (the settings window's
    # remembered position since 0.4.0). maxtokens: should a future version ever
    # keep data there.
    foreach ($name in 'com.butageek.maxtokens', 'maxtokens') {
        $dataDir = Join-Path ([Environment]::GetFolderPath('ApplicationData')) $name
        if (Test-Path -LiteralPath $dataDir) {
            Write-Step "Removing $dataDir"
            try { Remove-Item -LiteralPath $dataDir -Recurse -Force } catch { Write-Warning "could not remove ${dataDir}: $_" }
        }
    }
}
}
