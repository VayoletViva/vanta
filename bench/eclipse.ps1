#requires -Version 7.0
param([ValidateRange(1,15)][int]$Runs=3,[string]$Report="$PSScriptRoot/../reports/local/eclipse.json",
      [ValidateSet('home','example')][string]$Page='home',
      [string]$Engine=$env:VANTA_FIREFOX,
      [string]$TestRoot=$env:LOCALAPPDATA)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$exe=Get-Item "$PSScriptRoot/../dist/VANTA-ECLIPSE.exe"
$title=if($Page -eq 'home'){'*VANTA ECLIPSE*'}else{'*Example Domain*'}
$firefox=if($Engine){(Get-Item -LiteralPath $Engine).FullName}else{'C:\Program Files\Mozilla Firefox\firefox.exe'}
$version=(Get-Item -LiteralPath $firefox).VersionInfo.ProductVersion
$dll=Join-Path (Split-Path $firefox) 'xul.dll'
$hash=(Get-FileHash -LiteralPath $dll).Hash
$records=foreach($run in 1..$Runs){
    $info=[Diagnostics.ProcessStartInfo]::new($exe.FullName,"--test --$Page")
    $info.UseShellExecute=$false
    $info.WindowStyle='Hidden'
    $info.Environment['VANTA_FIREFOX']=$firefox
    $info.Environment['LOCALAPPDATA']=[IO.Path]::GetFullPath($TestRoot)
    $p=[Diagnostics.Process]::Start($info)
    $browser=$null
    try {
        for($i=0;$i -lt 60;$i++){
            Start-Sleep -Milliseconds 500
            if($p.HasExited){throw 'Launcher exited early'}
            $windows=@(Get-Process -Id ([VantaGroup]::Tree($p.Id)) -ErrorAction SilentlyContinue |
                Where-Object {$_.ProcessName -eq 'firefox' -and $_.MainWindowHandle -ne [IntPtr]::Zero})
            if($windows.Count -eq 1){
                $browser=$windows[0]
                if($browser.MainWindowTitle -like $title){break}
            }
        }
        if($i -eq 60){throw 'Dedicated Firefox home not confirmed'}
        if($browser.Path -ne $firefox){throw 'Unexpected browser executable'}
        Start-Sleep -Seconds 5
        $result=Measure-VantaGroup "firefox-$Page"
        $browser.Refresh()
        if($browser.MainWindowTitle -notlike $title -or $result.maxProcesses -lt 3){throw 'Lost page or incomplete tree'}
        $result
    }finally{
        if($browser -and !$browser.HasExited){$null=$browser.CloseMainWindow()}
        if(!$p.WaitForExit(15000)){throw 'Dedicated Firefox still running'}
        $p.Dispose()
    }
}
if((Get-FileHash -LiteralPath $dll).Hash -ne $hash){throw 'Gecko changed during benchmark'}
$summary=[ordered]@{runs=$Runs;page=$Page;firefox=$version;xulSHA256=$hash;launcherSHA256=(Get-FileHash $exe.FullName).Hash}
foreach($key in 'privateWS','privateBytes','sumWS','peakPrivateWS','cpuOneCorePercent','maxProcesses'){
    $summary[$key]=Get-OvermatchMedian $records.$key
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
@{date=[DateTimeOffset]::Now.ToString('o');summary=$summary;records=@($records)} | ConvertTo-Json -Depth 10 | Set-Content $Report
$summary
