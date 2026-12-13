#requires -Version 7.0
# Local experiment. Use an isolated TestProfile and never persist browser flags.
param([ValidateSet('default','compact')][string]$Mode='compact',
      [string]$Binary="$PSScriptRoot/../target/release/vanta.exe",
      [switch]$MeasureIdle,
      [string]$Report="$PSScriptRoot/../reports/local/spotify-idle.json")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window.ps1"
. "$PSScriptRoot/group.ps1"
$exe=Get-Item -LiteralPath $Binary
$settings=[Diagnostics.ProcessStartInfo]::new($exe.FullName,'--test-window')
$settings.UseShellExecute=$false
if($settings.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']){throw 'Other WebView2 settings already active'}
if($Mode -eq 'compact'){
    $settings.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']='--js-flags=--optimize-for-size'
}
$p=[Diagnostics.Process]::Start($settings)
try{
    if(!$p.WaitForInputIdle(15000)){throw 'VANTA window not ready'}
    $p.Refresh()
    $edit=[VantaWindowTest]::GetDlgItem($p.MainWindowHandle,1)
    if(!$edit){throw 'No address field'}
    $null=[VantaWindowTest]::SendMessage($edit,12,0,'https://open.spotify.com/')
    if(![VantaWindowTest]::PostMessage($edit,256,13,0)){throw 'Cannot navigate'}
    if(!$MeasureIdle){
        Write-Output "VANTA $Mode, TestProfile, PID $($p.Id)"
        return
    }
    Start-Sleep -Seconds 15
    Wait-VantaAddress 'https://open.spotify.com/'
    $ids=[VantaGroup]::Tree($p.Id)
    $renderers=Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
        Where-Object {$_.ProcessId -in $ids -and $_.CommandLine -match '--type=renderer'}
    if(!$renderers){throw 'Missing renderer'}
    if($Mode -eq 'compact' -and ($renderers|Where-Object {$_.CommandLine -notmatch '--optimize-for-size'})){throw 'Missing compact flag'}
    $row=Measure-VantaGroup "spotify-idle-$Mode" 60 1000
    Wait-VantaAddress 'https://open.spotify.com/'
    $p.Refresh()
    if($p.HasExited -or ($row.samples|Where-Object {$_.pids.Count -lt 3})){throw 'Lost Spotify'}
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
    @{sha256=(Get-FileHash $exe.FullName).Hash;date=[DateTimeOffset]::Now.ToString('o');record=$row}|ConvertTo-Json -Depth 9|Set-Content $Report
    $row|Select-Object scenario,privateWS,privateBytes,peakPrivateWS,cpuOneCorePercent
}finally{
    if($MeasureIdle -and !$p.HasExited){$null=$p.CloseMainWindow();if(!$p.WaitForExit(10000)){throw 'Failed to close test instance'}}
    $p.Dispose()
}
