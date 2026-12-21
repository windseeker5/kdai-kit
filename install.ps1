# KDAI kit installer for Windows (PowerShell):
#   irm https://raw.githubusercontent.com/windseeker5/kdai-kit/main/install.ps1 | iex
# It checks git, installs Bun (runs the kit), clones the kit to ~\.kdai-kit,
# then runs `kit setup`, which installs the tools. Safe to run again: it updates the kit instead.
# Optional env vars: KDAI_REPO (git address), KDAI_DIR (where to clone), KDAI_SETUP_ARGS (e.g. "--yes").
# Keep this file ASCII-only: Windows PowerShell 5.1 misreads UTF-8 without a BOM.

$ErrorActionPreference = 'Stop'
$Repo = if ($env:KDAI_REPO) { $env:KDAI_REPO } else { 'https://github.com/windseeker5/kdai-kit.git' }
$Dir = if ($env:KDAI_DIR) { $env:KDAI_DIR } else { Join-Path $env:USERPROFILE '.kdai-kit' }

function Step($text) { Write-Host "`n==> $text" -ForegroundColor Cyan }
function Ok($text) { Write-Host "    OK  $text" -ForegroundColor Green }
function Has($cmd) { [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }
function Die($text) { Write-Host $text -ForegroundColor Red; throw $text }
function Refresh-Path {
    $env:Path = [Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' + [Environment]::GetEnvironmentVariable('Path', 'User')
}

Step 'Git'
if (-not (Has 'git') -and (Has 'winget')) {
    winget install --id Git.Git -e --source winget --accept-package-agreements --accept-source-agreements
    Refresh-Path
}
if (-not (Has 'git')) { Die 'Git is missing. Install it from https://git-scm.com/download/win, then run this installer again.' }
Ok (git --version)

Step 'Bun'
$bunBin = Join-Path $env:USERPROFILE '.bun\bin'
if (-not (Has 'bun') -and (Test-Path (Join-Path $bunBin 'bun.exe'))) { $env:Path = "$bunBin;$env:Path" }
if (-not (Has 'bun')) {
    powershell -NoProfile -ExecutionPolicy Bypass -Command 'irm https://bun.sh/install.ps1 | iex'
    $env:Path = "$bunBin;$env:Path"
}
if (-not (Has 'bun')) { Die 'Bun could not be installed. Check your internet connection and run this installer again.' }
Ok "bun $(bun --version)"

Step 'The kit'
if (Test-Path (Join-Path $Dir '.git')) {
    git -C $Dir pull --ff-only
    if ($LASTEXITCODE -ne 0) { Die "Could not update $Dir. If you edited files in it, undo those edits and run this again." }
} else {
    git clone $Repo $Dir
    if ($LASTEXITCODE -ne 0) { Die "Could not download the kit from $Repo." }
}
Push-Location $Dir
try {
    bun install
    if ($LASTEXITCODE -ne 0) { Die 'bun install failed. Check your internet connection.' }
} finally {
    Pop-Location
}
Ok $Dir

Step 'Setup'
$setupArgs = if ($env:KDAI_SETUP_ARGS) { $env:KDAI_SETUP_ARGS -split ' ' } else { @() }
bun (Join-Path $Dir 'src\cli.ts') setup @setupArgs
