#requires -Version 7.0
param([string]$Source="$HOME\vanta-ff162",
      [string]$MozillaBuild='C:\mozilla-build',
      [ValidateSet('bootstrap','build','both','configure','package')][string]$Step='both',
      [ValidateRange(1,16)][int]$Jobs=4)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted'){throw 'Run the ECLIPSE Firefox workflow on GitHub Actions'}
$PSNativeCommandUseErrorActionPreference=$true
$src=(Resolve-Path $Source).Path
if((git -C $src rev-parse HEAD) -ne '9ba5dcf09b66afa7b56cf787ff38427295ec7105'){throw 'Wrong revision'}
if(!(Test-Path "$src\mozconfig")){throw 'Wait for checkout and profile patch to finish'}
$bash=Join-Path $MozillaBuild 'msys2\usr\bin\bash.exe'
$env:MOZILLABUILD=$MozillaBuild.TrimEnd('\')+'\'
$env:MSYSTEM='MSYS'
$env:MSYS2_PATH_TYPE='inherit'
$env:EXTERNAL_TO_MOZILLABUILD_SSH_DIR="$env:WINDIR\System32\OpenSSH"
$env:MOZBUILD_STATE_PATH="$HOME\.mozbuild-vanta"
$env:VANTA_SRC=$src
$env:MACH_TELEMETRY_NO='1'
$log=Join-Path $src 'artifacts'
New-Item -ItemType Directory -Force -Path $log | Out-Null
function Invoke-VantaMach([string]$Task,[string]$Arguments){
    $command='cd "$(cygpath -u "$VANTA_SRC")" && ./mach --no-interactive '+$Arguments
    & $bash --login -c $command *> "$log\$Task.log"
    if($LASTEXITCODE){throw "See $log\$Task.log"}
}
if($Step -in 'bootstrap','both'){
    Invoke-VantaMach 'bootstrap' 'bootstrap --application-choice browser --no-system-changes --no-agentic-tools'
}
if($Step -eq 'configure'){Invoke-VantaMach 'configure' 'configure'}
if($Step -eq 'package'){Invoke-VantaMach 'package' 'package'}
if($Step -in 'build','both'){
    Invoke-VantaMach 'build' "build -j$Jobs"
    Get-FileHash "$src\obj-vanta\dist\bin\firefox.exe"
}
