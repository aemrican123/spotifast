# Keeps a personal Spotifast fork current with upstream, then rebuilds and
# reinstalls it. Run by hand or by the scheduled task that install-task.ps1
# registers.
#
#   1. Fetch upstream (crmne/spotifast) and merge its main into the fork's
#      branch. A merge, never a rebase: the branch's history stays as it was
#      and no force-push is ever needed.
#   2. If the merge conflicts, abort it, leave everything as it was, and say
#      so in the log and a notification. Resolve it by hand.
#   3. Build the release executable (with MilkDrop, through vcpkg's GLEW).
#      If the build fails, undo the merge just made, so the branch stays at
#      the last version that built.
#   4. Copy the executable into the install folder. A running Spotifast is
#      left running: its executable is renamed aside and the new one takes
#      effect at the next start, as the official updater does.
#
# Nothing is pushed anywhere. A dirty working tree is never touched.
#
# The install folder deliberately has no spotifast-installer.txt marker:
# without it Spotifast's own updater never replaces this copy with an
# official release (fastframe-update refuses Windows copies without one).

param(
    [string]$Repo = "C:\coding\spotifast",
    [string]$Branch = "feat/native-transparency",
    [string]$Upstream = "upstream",
    [string]$UpstreamBranch = "main",
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\Spotifast"),
    [string]$Vcpkg = "C:\vcpkg",
    # Rebuild and reinstall even when upstream has nothing new.
    [switch]$Force
)

# Native tools (git, cargo) write progress to stderr; Windows PowerShell 5
# would turn that into errors under "Stop". Exit codes are checked instead.
$ErrorActionPreference = "Continue"
$LogDir = Join-Path $env:LOCALAPPDATA "spotifast-fork-update"
New-Item -ItemType Directory -Force -Path $LogDir | Out-Null
$Log = Join-Path $LogDir "update.log"

function Write-Log([string]$Message) {
    $line = "{0}  {1}" -f (Get-Date -Format "yyyy-MM-dd HH:mm:ss"), $Message
    Add-Content -Path $Log -Value $line
    Write-Host $line
}

function Show-Notice([string]$Title, [string]$Text) {
    # A balloon from the notification area; quiet if no desktop is there.
    try {
        Add-Type -AssemblyName System.Windows.Forms
        $icon = New-Object System.Windows.Forms.NotifyIcon
        $icon.Icon = [System.Drawing.SystemIcons]::Information
        $icon.Visible = $true
        $icon.ShowBalloonTip(10000, $Title, $Text, "Info")
        Start-Sleep -Seconds 8
        $icon.Dispose()
    } catch {}
}

function Invoke-Git {
    $output = & git -C $Repo @args 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { throw "git $($args -join ' ') failed: $output" }
    $output
}

# Keep the log from growing without end.
if ((Test-Path $Log) -and (Get-Item $Log).Length -gt 1MB) {
    Move-Item -Force $Log "$Log.old"
}

$merged = $false
$before = $null
$installedNew = $false
$mutex = New-Object System.Threading.Mutex($false, "Local\spotifast-fork-update")
if (-not $mutex.WaitOne(0)) { Write-Log "Another update is running."; exit 0 }

try {
    Write-Log "Checking for upstream changes."
    $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
    $env:VCPKG_INSTALLATION_ROOT = $Vcpkg
    # bindgen (for MilkDrop's projectm-sys) needs libclang.dll.
    if (-not $env:LIBCLANG_PATH) {
        $env:LIBCLANG_PATH = [Environment]::GetEnvironmentVariable("LIBCLANG_PATH", "User")
    }

    $current = (Invoke-Git rev-parse --abbrev-ref HEAD).Trim()
    if ($current -ne $Branch) {
        Write-Log "Skipped: the checkout is on '$current', not '$Branch'."
        Show-Notice "Spotifast fork" "Update skipped: the repository is on another branch."
        exit 1
    }
    if (Invoke-Git status --porcelain --untracked-files=no) {
        Write-Log "Skipped: the working tree has uncommitted changes."
        Show-Notice "Spotifast fork" "Update skipped: uncommitted changes in the repository."
        exit 1
    }

    Invoke-Git fetch --quiet $Upstream | Out-Null
    $before = (Invoke-Git rev-parse HEAD).Trim()
    $behind = [int](Invoke-Git rev-list --count "HEAD..$Upstream/$UpstreamBranch").Trim()
    $stamp = Join-Path $InstallDir "fork-build.txt"
    $installed = if (Test-Path $stamp) { (Get-Content $stamp -TotalCount 1).Trim() } else { "" }

    if ($behind -eq 0 -and $installed -eq $before -and -not $Force) {
        Write-Log "Up to date ($($before.Substring(0, 7)))."
        exit 0
    }

    if ($behind -gt 0) {
        Write-Log "Merging $behind upstream commit(s)."
        & git -C $Repo merge --no-edit "$Upstream/$UpstreamBranch" 2>&1 | ForEach-Object { Write-Log "  $_" }
        if ($LASTEXITCODE -ne 0) {
            & git -C $Repo merge --abort 2>&1 | Out-Null
            Write-Log "Merge conflict: nothing changed. Merge $Upstream/$UpstreamBranch by hand."
            Show-Notice "Spotifast fork" "Upstream changes conflict with your edits. Merge them by hand; your install is unchanged."
            exit 1
        }
        $merged = $true
    }

    Write-Log "Building the release executable."
    Push-Location $Repo
    try {
        & cargo build --release --locked 2>&1 | ForEach-Object { "$_" } |
            Select-String -Pattern "^(error|warning: unused)|Finished" |
            ForEach-Object { Write-Log "  $_" }
        $built = $LASTEXITCODE -eq 0
    } finally { Pop-Location }

    if (-not $built) {
        if ($merged) {
            # Only the merge made above is undone; the tree was clean before it.
            Invoke-Git reset --hard $before | Out-Null
            Write-Log "Build failed after the merge; the branch is back at $($before.Substring(0, 7))."
        } else {
            Write-Log "Build failed."
        }
        Show-Notice "Spotifast fork" "The update failed to build. Your install is unchanged; see $Log."
        exit 1
    }

    $exe = Join-Path $Repo "target\release\spotifast.exe"
    $dest = Join-Path $InstallDir "spotifast.exe"
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Get-ChildItem $InstallDir -Filter "spotifast.exe.old*" -ErrorAction SilentlyContinue |
        ForEach-Object { try { Remove-Item -Force $_.FullName } catch {} }
    if (Test-Path $dest) {
        # Windows lets a running executable be renamed, not overwritten.
        Move-Item -ErrorAction Stop -Force $dest ("$dest.old-" + (Get-Date -Format "yyyyMMddHHmmss"))
    }
    Copy-Item -ErrorAction Stop -Force $exe $dest
    # Never leave the marker that would let the official updater replace it.
    Remove-Item -Force (Join-Path $InstallDir "spotifast-installer.txt") -ErrorAction SilentlyContinue
    $head = (Invoke-Git rev-parse HEAD).Trim()
    Set-Content -Path $stamp -Value $head
    $installedNew = $true

    $running = Get-Process spotifast -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($InstallDir, [StringComparison]::OrdinalIgnoreCase) }
    $note = if ($running) { "It takes effect the next time you start Spotifast." } else { "Installed." }
    Write-Log "Installed $($head.Substring(0, 7)). $note"
    if ($merged) {
        Show-Notice "Spotifast fork" "Updated with $behind upstream change(s). $note"
    }
} catch {
    Write-Log "Failed: $_"
    if ($merged -and -not $installedNew -and $before) {
        & git -C $Repo reset --hard $before 2>&1 | Out-Null
        Write-Log "Undid the merge; the branch is back at $($before.Substring(0, 7))."
    }
    Show-Notice "Spotifast fork" "The update failed; see $Log."
    exit 1
} finally {
    $mutex.ReleaseMutex()
}
