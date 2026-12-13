#requires -Version 7.0
param([string]$Report="$PSScriptRoot/../reports/local/ownership.json")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window.ps1"
. "$PSScriptRoot/group.ps1"
function Get-VantaRoots {
    foreach($item in Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'"){
        if(!$item.CommandLine -or $item.CommandLine -match '\s--type='){continue}
        $profile=foreach($name in 'TestProfile','TestPrivate','Profile','Private','ExtensionSmoke'){
            $folder=Join-Path $env:LOCALAPPDATA "VANTA\$name"
            if($item.CommandLine -match ('--user-data-dir="?'+[regex]::Escape($folder)+'(?:\\EBWebView)?\\?"?(?:\s|$)')){$name}
        }
        if($profile){
            [pscustomobject]@{id=$item.ProcessId;parent=$item.ParentProcessId;profile=$profile}
        }
    }
}
$before=@(Get-VantaRoots)
if($before.profile -contains 'TestProfile'){throw 'TestProfile busy'}
$exe=Get-Item "$PSScriptRoot/../dist/VANTA-BLACKOUT.exe"
$p=Start-Process $exe.FullName -ArgumentList '--test-window' -PassThru
try {
    if(!$p.WaitForInputIdle(10000)){throw 'Missing window'}
    $p.Refresh()
    $window=$p.MainWindowHandle
    $edit=[VantaWindowTest]::GetDlgItem($window,1)
    if(!$edit){throw 'Missing address bar'}
    $scale=[VantaWindowTest]::GetDpiForWindow($window)/96
    $width=[int]([VantaWindowTest]::Width($window)/$scale)
    $size=[math]::Min(210,[math]::Floor(($width-152)/2))
    $records=foreach($step in 'cold','first','both','remaining','closed'){
        switch($step){
            first {Open-VantaAddress 'example.com/#first'}
            both {
                Invoke-VantaClick ($width-22) 22
                Wait-VantaAddress ''
                Open-VantaAddress 'example.com/#second'
            }
            remaining {
                Invoke-VantaClick (64+2*$size-14) 22
                Wait-VantaAddress 'https://example.com/#first'
            }
            closed {
                Invoke-VantaClick (64+210-14) 22
                Wait-VantaAddress ''
                for($i=0;$i -lt 150 -and [VantaGroup]::Tree($p.Id).Count -gt 1;$i++){Start-Sleep -Milliseconds 100}
            }
        }
        Start-Sleep -Seconds 1
        $roots=@(Get-VantaRoots | Where-Object profile -eq TestProfile)
        $metrics=Measure-VantaGroup $step
        if($step -in 'cold','closed'){
            if($roots.Count -or $metrics.maxProcesses -ne 1){throw "Engine present at $step"}
        }else{
            if($roots.Count -ne 1 -or $roots[0].parent -ne $p.Id){throw "Expected one TestProfile browser child at $step, found $($roots.Count)"}
            if($step -eq 'first'){$shared=$roots[0].id}
            if($roots[0].id -ne $shared -or ($metrics.samples | Where-Object {$_.pids -notcontains $shared})){throw "Browser changed at $step"}
        }
        [pscustomobject]@{stage=$step;roots=$roots;metrics=$metrics}
    }
}finally{
    if(!$p.HasExited){$null=$p.CloseMainWindow();if(!$p.WaitForExit(10000)){throw 'Close failed'}}
    $p.Dispose()
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
@{date=[DateTimeOffset]::Now.ToString('o');sha256=(Get-FileHash $exe.FullName).Hash;existingVantaRoots=$before;records=$records}|ConvertTo-Json -Depth 10|Set-Content $Report
$records.metrics | Format-Table scenario,privateWS,privateBytes,maxProcesses
