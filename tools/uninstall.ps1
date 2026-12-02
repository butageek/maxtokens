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
# MaxTokens keeps no data files (keys come from the environment variables), so
# there is nothing to lose; -PurgeData also deletes %APPDATA%\maxtokens should
# a future version ever keep data there.
#Requires -Version 5.1
[CmdletBinding()]
param(
    # Where MaxTokens was installed. Default: %LOCALAPPDATA%\MaxTokens
    [string]$InstallDir = '',

    # Also delete %APPDATA%\maxtokens.
    [switch]$PurgeData,

    # Terminate a running MaxTokens at once instead of asking it to quit first.
    [switch]$Force
)

$ErrorActionPreference = 'Stop'

# Long-form paths: profiles with dots in the name can get an 8.3 short-form
# LOCALAPPDATA, which trips Remove-Item in Windows PowerShell 5.1.
$DefaultInstallDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'MaxTokens'
if ($InstallDir -eq '') {
    $InstallDir = $DefaultInstallDir
}
elseif (-not (Test-Path -LiteralPath $InstallDir) -and (Test-Path -LiteralPath $DefaultInstallDir)) {
    # The default may have been given in short form.
    $InstallDir = $DefaultInstallDir
}

function Write-Step([string]$msg) { Write-Host "==> $msg" -ForegroundColor Cyan }
function Write-Note([string]$msg) { Write-Host "    $msg" -ForegroundColor DarkGray }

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
    if (-not ('MaxTokens.NativeMethods' -as [type])) {
        Add-Type -Namespace MaxTokens -Name NativeMethods -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, string lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
    }
    $result = [UIntPtr]::Zero
    [void][MaxTokens.NativeMethods]::SendMessageTimeout([IntPtr]0xFFFF, 0x1A, [UIntPtr]::Zero, 'Environment', 2, 5000, [ref]$result)
}

$targetExe = Join-Path $InstallDir 'maxtokens.exe'
Stop-MaxTokens -ExePath $targetExe

# ------------------------------------------------------------ shortcut ----
Write-Step 'Removing the Start Menu shortcut'
$shortcutPath = Join-Path ([Environment]::GetFolderPath('Programs')) 'MaxTokens.lnk'
if (Test-Path -LiteralPath $shortcutPath) {
    try { Remove-Item -LiteralPath $shortcutPath -Force } catch { Write-Warning "could not remove the Start Menu shortcut: $_" }
}

# ------------------------------------------------------------ PATH entry ---
$trimmedDir = $InstallDir.TrimEnd('\')
$userPath = Get-UserPath
$entries = @($userPath.Value -split ';')
$isEntry = { param($e) [string]::Equals($e.TrimEnd('\'), $trimmedDir, [StringComparison]::OrdinalIgnoreCase) }
if (@($entries | Where-Object { $_ -ne '' -and (& $isEntry $_) }).Count -gt 0) {
    Write-Step 'Removing the PATH entry'
    $kept = @($entries | Where-Object { $_ -ne '' -and -not (& $isEntry $_) })
    Set-UserPath ($kept -join ';') $userPath.Kind
}

# ----------------------------------------------------------- install dir ---
Write-Step "Removing $InstallDir"
foreach ($name in @('maxtokens.exe', 'LICENSE', 'README.md', 'update.log')) {
    $path = Join-Path $InstallDir $name
    if (Test-Path -LiteralPath $path) {
        try { Remove-Item -LiteralPath $path -Force } catch { Write-Warning "could not remove ${path}: $_" }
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
Remove-IfEmpty $InstallDir

# A custom -InstallDir still leaves update.log in the default folder.
if ($DefaultInstallDir -ne $InstallDir) {
    $log = Join-Path $DefaultInstallDir 'update.log'
    if (Test-Path -LiteralPath $log) {
        Write-Step "Removing $log"
        try { Remove-Item -LiteralPath $log -Force } catch { }
    }
    Remove-IfEmpty $DefaultInstallDir
}

# ---------------------------------------------------------------- data ----
if ($PurgeData) {
    $dataDir = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'maxtokens'
    if (Test-Path -LiteralPath $dataDir) {
        Write-Step "Removing $dataDir"
        try { Remove-Item -LiteralPath $dataDir -Recurse -Force } catch { Write-Warning "could not remove ${dataDir}: $_" }
    }
}

Write-Host 'MaxTokens uninstalled.' -ForegroundColor Green
