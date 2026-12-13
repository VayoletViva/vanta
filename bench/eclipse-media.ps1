#requires -Version 7.0
# Interactive, isolated, warm-profile comparison. No login data is collected.
param([Parameter(Mandatory)][string]$Launcher,
      [Parameter(Mandatory)][ValidateSet('catalog','playing','pair')][string]$Scenario,
      [string]$Report="$PSScriptRoot/../reports/local/eclipse-media-$Scenario.json")
$ErrorActionPreference='Stop'
if($env:CI){throw 'Requires a person to verify playback'}
. "$PSScriptRoot/group.ps1"
$exe=Get-Item -LiteralPath $Launcher
$runtime=Get-Item -LiteralPath (Join-Path $exe.DirectoryName runtime/firefox.exe)
$xul=Join-Path $runtime.DirectoryName xul.dll
$hash=(Get-FileHash $xul).Hash
$task=switch($Scenario){
    'catalog' {'Spotify catalog loaded, no playback'}
    'playing' {'Spotify playing the same track continuously'}
    'pair' {'Gemini open and responsive in tab 2, Spotify playing continuously in tab 1'}
}
$rows=foreach($round in 0..3){
    $order=if($round%2){'eco','control'}else{'control','eco'}
    foreach($mode in $order){
        $info=[Diagnostics.ProcessStartInfo]::new($exe.FullName,'--test --spotify')
        $info.UseShellExecute=$false
        $null=$info.Environment.Remove('VANTA_FIREFOX')
        $null=$info.Environment.Remove('VANTA_CONTROL')
        if($mode -eq 'control'){$info.Environment['VANTA_CONTROL']='1'}
        $info.Environment['LOCALAPPDATA']=Join-Path $env:LOCALAPPDATA "VantaBench/EclipseMedia/$Scenario/$mode"
        $p=[Diagnostics.Process]::Start($info)
        try{
            Write-Host "Round $round (0 = warmup) / $mode. Keep only the required tabs open. $task."
            if((Read-Host 'Type READY to confirm') -cne 'READY'){throw 'Scenario not confirmed'}
            $windows=@(Get-Process -Id ([VantaGroup]::Tree($p.Id)) -ErrorAction SilentlyContinue |
                Where-Object {$_.MainWindowHandle -and $_.Path -eq $runtime.FullName})
            if($windows.Count -ne 1 -or $p.HasExited){throw 'Expected one packaged Gecko window'}
            if($round){
                Start-Sleep -Seconds 7
                $data=Measure-VantaGroup "$Scenario-$mode" 60 1000
                $windows[0].Refresh()
                if($p.HasExited -or !$windows[0].Responding -or $data.maxProcesses -lt 3){throw 'Window or process tree lost'}
                if((Read-Host "Type VALID only if maintained for the entire minute ($task)") -cne 'VALID'){throw 'Discarded incomplete session'}
                [pscustomobject]@{round=$round;mode=$mode;data=$data}
            }
        }finally{
            if(!$p.HasExited){
                Write-Host 'Close the test window when ready. Keep other browsers open.'
                if(!$p.WaitForExit(120000)){throw 'Test window still running'}
            }
            $p.Dispose()
        }
    }
}
if((Get-FileHash $xul).Hash -ne $hash){throw 'Engine changed'}
$summary=foreach($mode in 'control','eco'){
    $group=@($rows | Where-Object mode -eq $mode)
    if($group.Count -ne 3){throw 'Incomplete series'}
    $item=[ordered]@{mode=$mode}
    foreach($key in 'privateWS','privateBytes','peakPrivateWS','peakPrivateBytes','cpuOneCorePercent','pageFaults','maxProcesses'){
        $item[$key]=Get-OvermatchMedian $group.data.$key
    }
    [pscustomobject]$item
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
@{verification='manual';scenario=$Scenario;xul=$hash;launcher=(Get-FileHash $exe.FullName).Hash;records=$rows;summary=$summary}|ConvertTo-Json -Depth 12|Set-Content -LiteralPath $Report
$summary
