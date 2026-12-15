# Registers a per-user scheduled task that runs update-fork.ps1 every day
# and a few minutes after you sign in. No administrator rights needed.
#
#   powershell -ExecutionPolicy Bypass -File contrib\fork-update\install-task.ps1
#   powershell -ExecutionPolicy Bypass -File contrib\fork-update\install-task.ps1 -Remove

param([switch]$Remove, [string]$At = "03:00")

$name = "Spotifast fork update"
if ($Remove) {
    Unregister-ScheduledTask -TaskName $name -Confirm:$false -ErrorAction SilentlyContinue
    Write-Host "Removed '$name'."
    exit 0
}

$script = Join-Path $PSScriptRoot "update-fork.ps1"
$action = New-ScheduledTaskAction -Execute "powershell.exe" `
    -Argument "-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$script`""
$daily = New-ScheduledTaskTrigger -Daily -At $At
$logon = New-ScheduledTaskTrigger -AtLogOn -User "$env:USERDOMAIN\$env:USERNAME"
$logon.Delay = "PT10M"
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -RunOnlyIfNetworkAvailable `
    -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
    -ExecutionTimeLimit (New-TimeSpan -Hours 2) -MultipleInstances IgnoreNew -Priority 7
$principal = New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -LogonType Interactive -RunLevel Limited

Register-ScheduledTask -TaskName $name -Action $action -Trigger $daily, $logon `
    -Settings $settings -Principal $principal -Force `
    -Description "Merges upstream Spotifast into your fork, rebuilds it and installs it." | Out-Null
Write-Host "Registered '$name': daily at $At and 10 minutes after sign-in."
