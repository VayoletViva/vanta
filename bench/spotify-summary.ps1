#requires -Version 7.0
param([string]$Reports="$PSScriptRoot/../reports",[string]$Binary="$PSScriptRoot/../target/release/vanta.exe")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$hash=(Get-FileHash -LiteralPath $Binary).Hash
$paired=Get-Content -LiteralPath "$Reports/spotify-paired.json" -Raw|ConvertFrom-Json
if($paired.sha256 -ne $hash -or $paired.records.Count -ne 6){throw 'Wrong paired measurement'}
$result=foreach($mode in 'default','compact'){
    $records=@($paired.records|Where-Object mode -eq $mode)
    if($records.Count -ne 3){throw 'Missing catalog runs'}
    $idle=foreach($i in 1..3){
        $file=Get-Content -LiteralPath "$Reports/spotify-idle-$mode-$i.json" -Raw|ConvertFrom-Json
        $r=$file.record
        if($file.sha256 -ne $hash -or $r.scenario -ne "spotify-idle-$mode" -or
           $r.samples.Count -ne 61 -or $r.samples[-1].ms -lt 60000){throw "Incomplete $mode run $i"}
        if($r.privateWS -ne (Get-OvermatchMedian $r.samples.privateWS) -or
           $r.privateBytes -ne (Get-OvermatchMedian $r.samples.privateBytes)){throw 'Median mismatch'}
        $r
    }
    [pscustomobject]@{
        mode=$mode
        catalogPrivateWS=Get-OvermatchMedian $records.privateWS
        catalogPrivateBytes=Get-OvermatchMedian $records.privateBytes
        navigationMs=Get-OvermatchMedian $records.navigationMs
        idlePrivateWS=Get-OvermatchMedian $idle.privateWS
        idlePrivateBytes=Get-OvermatchMedian $idle.privateBytes
        idleSumWS=Get-OvermatchMedian $idle.sumWS
        idlePeakPrivateWS=Get-OvermatchMedian $idle.peakPrivateWS
        idleCPU=Get-OvermatchMedian $idle.cpuOneCorePercent
    }
}
@{sha256=$hash;summary=$result}|ConvertTo-Json -Depth 4|Set-Content "$Reports/spotify-summary.json"
$result|Format-List
