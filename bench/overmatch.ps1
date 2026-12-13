#requires -Version 7.0
param(
    [string]$Binary="$PSScriptRoot/../dist/VANTA.exe",
    [ValidateRange(1,15)][int]$Runs=3,
    [ValidateSet('Home','Ready','Scale','Pair','Hour','Spotify','YouTube')][string]$Suite='Home',
    [string]$Report="$PSScriptRoot/../reports/local/overmatch.json"
)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window.ps1"
. "$PSScriptRoot/group.ps1"
function Start-VantaDraft {
    Invoke-VantaClick ($width-22) 22
    Wait-VantaAddress ''
}
function Wait-VantaExit {
    for($i=0;$i -lt 150;$i++){
        Start-Sleep -Milliseconds 100
        if([VantaGroup]::Tree($p.Id).Count -eq 1){return}
    }
    throw 'Engine processes remained after closing tabs'
}
$exe=Get-Item -LiteralPath $Binary
$records=foreach($run in 1..$Runs){
    $argument=if($Suite -eq 'Ready'){'--test-ready'}else{'--test-window'}
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $p=Start-Process -FilePath $exe.FullName -ArgumentList $argument -PassThru
    try{
        if(!$p.WaitForInputIdle(10000)){throw 'Missing window'}
        $p.Refresh()
        $window=$p.MainWindowHandle
        $edit=[VantaWindowTest]::GetDlgItem($window,1)
        if(!$edit){throw 'Missing address bar'}
        $scale=[VantaWindowTest]::GetDpiForWindow($window)/96
        $width=[int]([VantaWindowTest]::Width($window)/$scale)
        if($Suite -eq 'Ready'){
            while($p.MainWindowTitle -ne 'VANTA Environment Ready'){
                if($p.HasExited -or $timer.ElapsedMilliseconds -gt 15000){throw 'Environment unavailable'}
                Start-Sleep -Milliseconds 10
                $p.Refresh()
            }
            $readyMs=$timer.ElapsedMilliseconds
            Start-Sleep -Milliseconds 700
            $row=Measure-VantaGroup 'environment-no-controller'
            $p.Refresh()
            if($p.MainWindowTitle -ne 'VANTA Environment Ready'){throw 'Window changed'}
            $row|Add-Member -NotePropertyName readyMs -NotePropertyValue $readyMs
            $row
            continue
        }
        Start-Sleep -Milliseconds 700
        if($Suite -eq 'Home'){
            Measure-VantaGroup 'home'
            Start-VantaDraft
            Start-Sleep -Milliseconds 1700
            Measure-VantaGroup 'plus'
            foreach($cycle in 1..3){
                Open-VantaAddress "example.com/#cycle$cycle"
                if([VantaGroup]::Tree($p.Id).Count -lt 3){throw 'No web processes'}
                Invoke-VantaClick (64+210-14) 22
                Wait-VantaAddress ''
                Wait-VantaExit
                Measure-VantaGroup "return$cycle"
            }
        }elseif($Suite -eq 'Scale'){
            foreach($i in 1..21){
                if($i -gt 1){Start-VantaDraft}
                Open-VantaAddress "example.com/#tab$i"
                if($i -in 5,10,21){
                    Start-Sleep -Seconds 2
                    Measure-VantaGroup "tabs$i"
                    # Verify every live address after sampling, ending on the original active tab.
                    foreach($index in 1..$i){
                        Invoke-VantaClick ($width-66) 22
                        Wait-VantaAddress "https://example.com/#tab$index"
                    }
                }
            }
        }else{
            $url=switch($Suite){'Pair'{'gemini.google.com/'} 'YouTube'{'www.youtube.com/'} 'Spotify'{'open.spotify.com/'} 'Hour'{'example.com/'}}
            $null=[VantaWindowTest]::SendMessage($edit,12,0,"https://$url")
            $null=[VantaWindowTest]::PostMessage($edit,256,13,0)
            if($Suite -eq 'Hour'){
                Start-Sleep -Seconds 5
                Wait-VantaAddress 'https://example.com/'
                Measure-VantaGroup 'hour' 360 10000
            }else{
                if($Suite -eq 'Pair'){
                    Start-Sleep -Seconds 7
                    Start-VantaDraft
                    $null=[VantaWindowTest]::SendMessage($edit,12,0,'https://open.spotify.com/')
                    $null=[VantaWindowTest]::PostMessage($edit,256,13,0)
                }
                $answer=Read-Host "Prepare $Suite in this test profile. For Pair keep Gemini open and Spotify playing. For YouTube select 1080p. Enter READY to confirm"
                if($answer -cne 'READY'){throw 'Workload not confirmed'}
                Measure-VantaGroup "$Suite-user-confirmed" 60 1000
            }
        }
    }finally{
        if(!$p.HasExited){$null=$p.CloseMainWindow();if(!$p.WaitForExit(10000)){throw 'Close failed'}}
        $p.Dispose()
    }
}
$summary=foreach($group in ($records|Group-Object scenario)){
    $row=[ordered]@{scenario=$group.Name;runs=$group.Count}
    if($Suite -eq 'Ready'){$row.readyMs=Get-OvermatchMedian $group.Group.readyMs}
    foreach($key in 'privateWS','privateBytes','sumWS','peakPrivateWS','cpuOneCorePercent','maxProcesses'){
        $row[$key]=Get-OvermatchMedian $group.Group.$key
    }
    [pscustomobject]$row
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
[ordered]@{date=[DateTimeOffset]::Now.ToString('o');suite=$Suite;sha256=(Get-FileHash $exe.FullName).Hash;summary=@($summary);records=@($records)}|ConvertTo-Json -Depth 10|Set-Content -LiteralPath $Report -Encoding utf8
$summary|Format-Table -AutoSize
