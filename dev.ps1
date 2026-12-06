# Fast dev-mode auto-reloader for ds-tracker-rs (~1-2s rebuilds on any src/*.rs save).
# Usage: .\dev.ps1
$ErrorActionPreference = "Stop"
$projDir = $PSScriptRoot
$srcDir  = Join-Path $projDir "src"
$exePath = Join-Path $projDir "target\debug\ds-tracker-rs.exe"

function Get-SrcStamp {
    (Get-ChildItem -Path $srcDir -Recurse -Filter *.rs |
        Sort-Object LastWriteTimeUtc -Descending |
        Select-Object -First 1).LastWriteTimeUtc.Ticks
}

$script:appProc = $null

function Restart-App {
    if ($script:appProc -and !$script:appProc.HasExited) {
        $script:appProc.CloseMainWindow() | Out-Null
        Start-Sleep -Milliseconds 150
        if (!$script:appProc.HasExited) { $script:appProc.Kill() }
        $script:appProc.WaitForExit(2000) | Out-Null
    }
    # Also close any other running debug instance so the exe isn't locked
    Get-Process -Name "ds-tracker-rs" -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $exePath } |
        Stop-Process -Force -ErrorAction SilentlyContinue

    Write-Host "[dev] Building debug..." -ForegroundColor Cyan
    Push-Location $projDir
    cargo build
    $code = $LASTEXITCODE
    Pop-Location

    if ($code -eq 0) {
        Write-Host "[dev] Launching ds-tracker-rs (debug)..." -ForegroundColor Green
        $script:appProc = Start-Process -FilePath $exePath -WorkingDirectory $projDir -PassThru
    } else {
        Write-Host "[dev] Build failed — waiting for next save..." -ForegroundColor Red
    }
}

Write-Host "[dev] Watching $srcDir for changes (Ctrl+C to stop)..." -ForegroundColor Yellow
$lastStamp = Get-SrcStamp
Restart-App

try {
    while ($true) {
        Start-Sleep -Milliseconds 400
        $stamp = Get-SrcStamp
        if ($stamp -ne $lastStamp) {
            Start-Sleep -Milliseconds 150 # debounce multi-file edits
            $lastStamp = Get-SrcStamp
            Restart-App
        }
    }
} finally {
    if ($script:appProc -and !$script:appProc.HasExited) {
        $script:appProc.CloseMainWindow() | Out-Null
    }
}
