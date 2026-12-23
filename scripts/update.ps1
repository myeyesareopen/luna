# Install only a completed local release. Never terminate unrelated Luna processes.
$ErrorActionPreference = 'Stop'
# npm may inherit a different PowerShell edition's module search path.
Import-Module -Name "$PSHOME\Modules\Microsoft.PowerShell.Utility\Microsoft.PowerShell.Utility.psd1"
$root = (Get-Item -LiteralPath (Join-Path $PSScriptRoot '..')).FullName
$built = Join-Path $root 'src-tauri\target\release\luna.exe'
$target = Join-Path $root 'Luna.exe'
$backup = Join-Path $root 'src-tauri\target\Luna-previous.exe'
$staged = Join-Path $root 'Luna.installing.exe'

function Start-LunaDesktop {
    # This is the interactive tray application. No console is created.
    $app = Start-Process -FilePath $target -WorkingDirectory $root -PassThru
    for ($i = 0; $i -lt 60; $i++) {
        if ($app.WaitForExit(250)) { throw "Luna exited at startup ($($app.ExitCode))." }
        $app.Refresh()
        if ($app.MainWindowHandle -ne [IntPtr]::Zero) {
            Write-Output "Luna started (PID $($app.Id))."
            return
        }
    }
    throw "Luna is running, but its window could not be verified."
}

$guard = [System.Threading.Mutex]::new($false, 'Local\local.luna.desktop.update')
$owned = $false
try {
    try { $owned = $guard.WaitOne(0) }
    catch [System.Threading.AbandonedMutexException] { $owned = $true }
    if (!$owned) { throw 'Another Luna update is in progress.' }
    $expected = (Get-FileHash -LiteralPath $built -Algorithm SHA256).Hash
    $running = @(Get-Process -Name Luna -ErrorAction SilentlyContinue |
        Where-Object { $_.SessionId -eq [System.Diagnostics.Process]::GetCurrentProcess().SessionId })
    if ($running.Count -gt 1 -or ($running.Count -eq 1 -and $running[0].Path -ne $target)) {
        throw 'A different copy of Luna is running. It was left untouched.'
    }
    Copy-Item -LiteralPath $built -Destination $staged -Force
    if ((Get-FileHash -LiteralPath $staged -Algorithm SHA256).Hash -ne $expected) {
        throw 'Staged Luna binary failed verification.'
    }
    $hadPrevious = Test-Path -LiteralPath $target -PathType Leaf
    if ($running.Count -eq 1) {
        $current = $running[0]
        Write-Output "Waiting for Luna (PID $($current.Id)) to save and exit when idle."
        $signal = Start-Process -FilePath $built -ArgumentList "--exit-for-update=$($current.Id)" -WorkingDirectory $root -WindowStyle Hidden -PassThru
        if (!$signal.WaitForExit(15000) -or $signal.ExitCode -ne 0) { throw 'Update signal failed.' }
        $current.WaitForExit()
    }

    $installed = $false
    try {
        for ($attempt = 0; ; $attempt++) {
            try {
                if ($hadPrevious) {
                    [System.IO.File]::Replace($staged, $target, $backup)
                } else {
                    [System.IO.File]::Move($staged, $target)
                }
                $installed = $true
                break
            } catch [System.IO.IOException] {
                if ($attempt -ge 15) { throw }
                Start-Sleep -Milliseconds 250
            }
        }
        if ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -ne $expected) {
            throw 'Installed Luna binary failed verification.'
        }
        Start-LunaDesktop
    } catch {
        $failure = $_
        $stillRunning = Get-Process -Name Luna -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $target }
        if ($hadPrevious -and !$stillRunning) {
            if ($installed) {
                [System.IO.File]::Replace($backup, $target, $staged)
            }
            if ($running.Count -eq 1) { Start-LunaDesktop }
        }
        throw $failure
    }
} finally {
    if ($owned) { $guard.ReleaseMutex() }
    $guard.Dispose()
}
