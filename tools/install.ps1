# MaxTokens installer - per-user, no admin. The SAME script is the in-place
# upgrade: run it again over an existing install.
#
# Easiest install or upgrade, in PowerShell 7 (downloads the latest release
# from GitHub and starts MaxTokens):
#   irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 | iex
# Windows PowerShell 5.1 cannot iex a script with a param block - there,
# download it and run it as a file:
#   powershell -c "irm https://raw.githubusercontent.com/butageek/maxtokens/main/tools/install.ps1 -OutFile $env:TEMP\maxtokens-install.ps1; powershell -ExecutionPolicy Bypass -File $env:TEMP\maxtokens-install.ps1"
#
# More control:
#   powershell -ExecutionPolicy Bypass -File tools\install.ps1 -Version 0.1.0
#   powershell -ExecutionPolicy Bypass -File tools\install.ps1 -DownloadUrl https://github.com/butageek/maxtokens/releases/download/v0.1.0/maxtokens-0.1.0-win64.zip
#   powershell -ExecutionPolicy Bypass -File tools\install.ps1 -InstallDir D:\Apps\MaxTokens -AddToPath
#
# Where the build comes from, in order:
#   1. -DownloadUrl          a maxtokens-<version>-win64.zip release asset
#                            (https only; GITHUB_TOKEN goes to GitHub hosts only)
#   2. -Version              that release's zip (no API call)
#   3. the latest release of -Repo: its maxtokens-*-win64.zip asset
# The zip's SHA-256 is verified against the release's SHA256SUMS.txt
# (-SkipChecksum installs unverified).
#
# What it does:
#   1. Asks a running MaxTokens to quit (`maxtokens.exe --quit`: the running
#      instance removes its tray icon and exits), terminates it after a grace
#      period if it is still there (-Force skips the wait), and replaces
#      maxtokens.exe in %LOCALAPPDATA%\MaxTokens (copied beside it, then
#      renamed over it - never a half-written exe)
#   2. Creates the Start Menu shortcut; -AddToPath also adds the install dir
#      to the user PATH
#   3. Starts MaxTokens (-NoLaunch to skip)
#
# MaxTokens keeps no data files (keys come from the environment); the install
# dir only ever holds maxtokens.exe and update.log, the transcript of an
# in-app update. Uninstall: tools/uninstall.ps1.
#Requires -Version 5.1
[CmdletBinding()]
param(
    # Release version to install (vX.Y.Z or X.Y.Z) instead of the latest.
    [string]$Version = '',

    # Direct URL to a maxtokens-<version>-win64.zip release asset.
    [string]$DownloadUrl = '',

    # Where to install. Default: %LOCALAPPDATA%\MaxTokens
    [string]$InstallDir = '',

    # GitHub repo (owner/name) to fetch releases from.
    [string]$Repo = 'butageek/maxtokens',

    # Terminate a running MaxTokens at once instead of asking it to quit first.
    [switch]$Force,

    # Also add the install dir to the user PATH (lets you type `maxtokens`).
    [switch]$AddToPath,

    # Do not start MaxTokens afterwards.
    [switch]$NoLaunch,

    # Install without verifying SHA256SUMS.txt.
    [switch]$SkipChecksum
)

$ErrorActionPreference = 'Stop'
# The progress bar makes Invoke-WebRequest crawl on Windows PowerShell 5.1.
$ProgressPreference = 'SilentlyContinue'

# Windows PowerShell 5.1 defaults may not include TLS 1.2 (GitHub requires it).
[Net.ServicePointManager]::SecurityProtocol = `
    [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

# Long-form paths: profiles with dots in the name can get an 8.3 short-form
# TEMP/LOCALAPPDATA, which trips Remove-Item in Windows PowerShell 5.1 - and
# we do not want a short path baked into the shortcut either.
$TempRoot = (Resolve-Path -LiteralPath $env:TEMP).Path
if ($InstallDir -eq '') {
    $InstallDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'MaxTokens'
}

function Write-Step([string]$msg) { Write-Host "==> $msg" -ForegroundColor Cyan }
function Write-Note([string]$msg) { Write-Host "    $msg" -ForegroundColor DarkGray }

# ------------------------------------------------------------ github -------
# GitHub wants a User-Agent on API calls. GITHUB_TOKEN (never logged) only
# lifts the anonymous rate limit, e.g. in CI — and is only ever sent to
# GitHub: a -DownloadUrl on another host must not see it.
function Test-GithubHost([string]$Url) {
    $hostname = ''
    try { $hostname = ([Uri]$Url).Host } catch { return $false }
    return ($hostname -eq 'github.com' -or $hostname -eq 'api.github.com' -or $hostname.EndsWith('.github.com'))
}

function Get-GithubHeaders([string]$Url) {
    $headers = @{ 'User-Agent' = 'maxtokens-installer' }
    if ($env:GITHUB_TOKEN -and (Test-GithubHost $Url)) {
        $headers['Authorization'] = "token $env:GITHUB_TOKEN"
    }
    return $headers
}

# The release to install: the zip's URL, its file name, the URL of its
# SHA256SUMS.txt and the version it spells (empty for -DownloadUrl).
function Resolve-Release {
    if ($DownloadUrl -ne '') {
        if ($DownloadUrl -notmatch '^https://') {
            throw "-DownloadUrl must be an https:// URL (got '$DownloadUrl')."
        }
        $name = (($DownloadUrl -split '\?')[0].TrimEnd('/') -split '/')[-1]
        if ($name -notmatch '^maxtokens-[\w.\-]+-win64\.zip$') {
            throw "-DownloadUrl must point at a maxtokens-<version>-win64.zip asset (got '$DownloadUrl')."
        }
        $sums = $DownloadUrl.Substring(0, $DownloadUrl.LastIndexOf('/') + 1) + 'SHA256SUMS.txt'
        return [pscustomobject]@{ ZipUrl = $DownloadUrl; Name = $name; SumsUrl = $sums; Version = '' }
    }
    if ($Version -ne '') {
        $v = $Version.Trim() -replace '^[vV]', ''
        if ($v -notmatch '^\d+\.\d+\.\d+$') {
            throw "-Version must be vX.Y.Z or X.Y.Z (got '$Version')."
        }
        $base = "https://github.com/$Repo/releases/download/v$v"
        return [pscustomobject]@{
            ZipUrl = "$base/maxtokens-$v-win64.zip"; Name = "maxtokens-$v-win64.zip"
            SumsUrl = "$base/SHA256SUMS.txt"; Version = $v
        }
    }
    Write-Step "Looking up the latest release of $Repo"
    $api = "https://api.github.com/repos/$Repo/releases/latest"
    $release = Invoke-RestMethod -Uri $api -Headers (Get-GithubHeaders $api)
    $asset = $release.assets |
        Where-Object { $_.name -match '^maxtokens-[\w.\-]+-win64\.zip$' } |
        Select-Object -First 1
    if (-not $asset) {
        throw "No maxtokens-*-win64.zip asset on the latest release of $Repo ($($release.tag_name))."
    }
    $sums = $release.assets |
        Where-Object { $_.name -eq 'SHA256SUMS.txt' } |
        Select-Object -First 1
    return [pscustomobject]@{
        ZipUrl   = $asset.browser_download_url
        Name     = $asset.name
        SumsUrl  = $(if ($sums) { $sums.browser_download_url } else { '' })
        Version  = ($release.tag_name -replace '^[vV]', '')
    }
}

function Assert-Checksum {
    param([string]$ZipPath, [string]$AssetName, [string]$SumsUrl)
    if ($SkipChecksum) {
        Write-Note 'SHA-256 verification skipped (-SkipChecksum)'
        return
    }
    if ($SumsUrl -eq '') {
        throw "The release has no SHA256SUMS.txt to verify $AssetName against - pass -SkipChecksum to install it unverified."
    }
    Write-Note "verifying the SHA-256 of $AssetName"
    $content = (Invoke-WebRequest -Uri $SumsUrl -Headers (Get-GithubHeaders $SumsUrl) -UseBasicParsing).Content
    if ($content -is [byte[]]) { $content = [System.Text.Encoding]::UTF8.GetString($content) }
    # sha256sum format: `<hex>  <name>` (a `*` before the name in binary mode).
    $expected = ''
    foreach ($line in ($content -split "`r?`n")) {
        if ($line -match '^\s*([0-9a-fA-F]{64})\s+\*?(.+?)\s*$' -and $Matches[2] -eq $AssetName) {
            $expected = $Matches[1].ToLowerInvariant()
            break
        }
    }
    if ($expected -eq '') {
        throw "No entry for '$AssetName' in SHA256SUMS.txt."
    }
    $actual = (Get-FileHash -LiteralPath $ZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actual -ne $expected) {
        throw "SHA-256 mismatch for '$AssetName': expected $expected, got $actual."
    }
}

function Save-Zip {
    param([string]$Url)
    Write-Step "Downloading $Url"
    $path = Join-Path $TempRoot ('maxtokens-download-' + [guid]::NewGuid().ToString('N') + '.zip')
    Invoke-WebRequest -Uri $Url -OutFile $path -Headers (Get-GithubHeaders $Url) -UseBasicParsing
    return $path
}

# Extracts the zip into $Destination and returns the exe inside it (the zip
# is flat today, but a top-level folder would work too). The caller names and
# registers the folder for cleanup BEFORE calling, so a failure in here — the
# archive is not a zip, the exe is missing — never leaks it.
function Expand-Zip {
    param([string]$ZipPath, [string]$Destination)
    try {
        Expand-Archive -LiteralPath $ZipPath -DestinationPath $Destination -Force
    }
    catch {
        # Expand-Archive can fail with an empty message (a FileFormatException on
        # a file that is not a zip): say what was being extracted and why it failed.
        $kind = $_.Exception.GetType().Name
        throw "cannot extract the downloaded archive ($kind): $ZipPath is not a valid zip - $_"
    }
    $exe = Get-ChildItem -LiteralPath $Destination -Recurse -Filter 'maxtokens.exe' | Select-Object -First 1
    if (-not $exe) {
        throw 'maxtokens.exe not found inside the downloaded archive.'
    }
    return $exe.FullName
}

# ------------------------------------------------------------ process ------
function Get-MaxTokensProcesses {
    try {
        return @(Get-Process -Name 'maxtokens' -ErrorAction SilentlyContinue)
    }
    catch { return @() }
}

# Graceful first: `maxtokens.exe --quit` is handed to the running instance
# (single-instance plugin), which removes its tray icon and exits - the tray's
# own Quit. A force-killed tray app leaves a ghost icon until the mouse
# touches it, so the graceful path is the one that matters; force after a
# grace period covers an instance that ignores the request.
function Stop-MaxTokens {
    param([string]$ExePath)
    $procs = @(Get-MaxTokensProcesses)
    if ($procs.Count -eq 0) { return }

    Write-Note "closing the running MaxTokens ($($procs.Count) process(es))"
    if (-not $Force -and (Test-Path -LiteralPath $ExePath)) {
        # GUI-subsystem exe: Start-Process returns at once, and the second
        # instance exits by itself after handing over `--quit`.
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

# --------------------------------------------------------------- PATH ------
# The user PATH, read raw and written back with its registry kind intact.
# [Environment]::GetEnvironmentVariable('Path','User') hands back the EXPANDED
# value and SetEnvironmentVariable writes REG_SZ: that pair silently downgrades
# a REG_EXPAND_SZ PATH and freezes every %VAR% entry in it (the setx pitfall).
# Follows pound's tools/install.ps1 (MIT, same author).
function Get-UserPath {
    # Always answers: a missing PATH comes back empty + ExpandString (how
    # Windows creates a new one), so callers need no $null handling.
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
    # way SetEnvironmentVariable would have: HWND_BROADCAST, WM_SETTINGCHANGE,
    # SMTO_ABORTIFHUNG. Cosmetic on top of the registry write: a failure
    # (Add-Type without a compiler, on Server Core) is a warning, not an abort.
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

function Test-UserPathHas([string]$dir) {
    $userPath = Get-UserPath
    foreach ($entry in ($userPath.Value -split ';')) {
        if ([string]::Equals($entry.TrimEnd('\'), $dir.TrimEnd('\'), [StringComparison]::OrdinalIgnoreCase)) {
            return $true
        }
    }
    return $false
}

function Add-InstallDirToUserPath([string]$dir) {
    $userPath = Get-UserPath
    if (Test-UserPathHas $dir) { return }
    Write-Step "Adding $dir to the user PATH"
    $trimmed = $userPath.Value.TrimEnd(';')
    $newPath = if ($trimmed) { "$trimmed;$dir" } else { $dir }
    Set-UserPath $newPath $userPath.Kind
}

# ------------------------------------------------------------ install ------
$tempDirs = @()
try {
    $release = Resolve-Release
    $zip = Save-Zip -Url $release.ZipUrl
    $tempDirs += $zip
    Assert-Checksum -ZipPath $zip -AssetName $release.Name -SumsUrl $release.SumsUrl
    $extractDir = Join-Path $TempRoot ('maxtokens-install-' + [guid]::NewGuid().ToString('N'))
    $tempDirs += $extractDir
    $exe = Expand-Zip -ZipPath $zip -Destination $extractDir
    $binDir = Split-Path -Parent $exe

    $isUpgrade = Test-Path -LiteralPath (Join-Path $InstallDir 'maxtokens.exe')
    if ($isUpgrade) { Write-Step "Upgrading $InstallDir" }
    else { Write-Step "Installing to $InstallDir" }
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
    $InstallDir = (Resolve-Path -LiteralPath $InstallDir).Path
    $targetExe = Join-Path $InstallDir 'maxtokens.exe'

    Stop-MaxTokens -ExePath $targetExe

    # Copy beside the target, then rename over it: a half-written exe never
    # sits at maxtokens.exe, whatever happens during the copy. Same folder, so
    # the move is a rename; -Force overwrites the old file (PS 5.1 and 7).
    $staged = "$targetExe.new"
    try {
        Copy-Item -LiteralPath $exe -Destination $staged -Force
        Move-Item -LiteralPath $staged -Destination $targetExe -Force
    }
    catch {
        try { Remove-Item -LiteralPath $staged -Force -ErrorAction SilentlyContinue } catch { }
        throw
    }
    # Future-proofing: if a release ever ships helper DLLs next to the exe,
    # bring them along (MSVC builds link everything statically today).
    Get-ChildItem -LiteralPath $binDir -Filter '*.dll' -ErrorAction SilentlyContinue | ForEach-Object {
        Copy-Item -LiteralPath $_.FullName -Destination $InstallDir -Force
    }
    foreach ($doc in @('LICENSE', 'README.md')) {
        $src = Join-Path $binDir $doc
        if (Test-Path -LiteralPath $src) {
            Copy-Item -LiteralPath $src -Destination (Join-Path $InstallDir $doc) -Force
        }
    }

    # Start Menu shortcut: puts MaxTokens in the system app list, and the
    # in-app update's "Releases page" / README point people at Start > MaxTokens.
    Write-Step 'Creating the Start Menu shortcut'
    $shortcutPath = Join-Path ([Environment]::GetFolderPath('Programs')) 'MaxTokens.lnk'
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $targetExe
    $shortcut.WorkingDirectory = $InstallDir
    $shortcut.IconLocation = "$targetExe,0"
    $shortcut.Description = 'MaxTokens - AI coding-plan quotas in the tray'
    $shortcut.Save()

    if ($AddToPath) { Add-InstallDirToUserPath $InstallDir }
}
finally {
    # Cleanup is cosmetic: -ErrorAction alone cannot suppress terminating
    # PSArgumentExceptions in PS 5.1, so guard with try/catch too.
    foreach ($dir in $tempDirs) {
        if ($dir -and (Test-Path -LiteralPath $dir)) {
            try { Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue } catch { }
        }
    }
}

# ------------------------------------------------------------ launch -------
if (-not $NoLaunch) {
    Write-Step 'Starting MaxTokens'
    Start-Sleep -Milliseconds 300 # let the old instance's tray icon go
    Start-Process -FilePath $targetExe | Out-Null
}

Write-Host ''
$versionText = $release.Version
if (-not $versionText) { $versionText = $release.Name -replace '^maxtokens-(.+)-win64\.zip$', '$1' }
if ($isUpgrade) { Write-Host "MaxTokens upgraded to $versionText." -ForegroundColor Green }
else { Write-Host "MaxTokens $versionText installed." -ForegroundColor Green }
Write-Host 'Look for the tray icon. Keys come from the environment: OPENCODE_GO_API_KEY, ZAI_API_KEY'
Write-Host '(Windows: setx ZAI_API_KEY <key>, then a new terminal).'
if ($NoLaunch) { Write-Host "Start it from the Start menu or: `"$targetExe`"" }
