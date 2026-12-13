#requires -Version 7.0
# Run an entire isolated browser session with the experimental V8 size policy.
param([string]$Binary="$PSScriptRoot/../target/release/vanta.exe")
$ErrorActionPreference='Stop'
$exe=Get-Item -LiteralPath $Binary
$config=[Diagnostics.ProcessStartInfo]::new($exe.FullName,'--test-window')
$config.UseShellExecute=$false
if($config.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']){throw 'Other WebView2 arguments already present'}
$profile=Join-Path $env:LOCALAPPDATA 'VANTA\TestProfile'
$busy=Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
    Where-Object {$_.CommandLine -and $_.CommandLine.Contains($profile,[StringComparison]::OrdinalIgnoreCase)}
if($busy){throw 'Close the other VANTA test window first.'}
$config.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']='--js-flags=--optimize-for-size'
$p=[Diagnostics.Process]::Start($config)
try{
    if(!$p.WaitForInputIdle(15000)){throw 'Missing test shell'}
    Write-Output "VANTA Compact experiment, PID $($p.Id), separate TestProfile. Open sites in this window."
}finally{$p.Dispose()}
