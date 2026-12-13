#requires -Version 7.0
param([string]$Reports="$PSScriptRoot/../reports",[string]$Dist="$PSScriptRoot/../dist")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
function Read-TrinityResult([string]$File){
    Get-Content -LiteralPath (Join-Path $Reports "$File.json") -Raw|ConvertFrom-Json
}
function Confirm-TrinityHash([string]$Edition,[string]$Sha){
    $binary=Join-Path $Dist "VANTA-$Edition.exe"
    if((Get-FileHash -LiteralPath $binary).Hash -ne $Sha){throw "Mismatched $Edition executable"}
}
function Format-TrinityMeasurement($Edition,$Workload,$Data,$Median){
    if($Data.Count -lt 3){throw "Too few samples for $Workload"}
    foreach($metric in 'privateWS','privateBytes','sumWS'){
        if(!$Median.$metric -or (Get-OvermatchMedian $Data.$metric) -ne $Median.$metric){throw "Invalid $metric in $Workload"}
    }
    [pscustomobject]@{
        edition=$Edition
        workload=$Workload
        runs=$Data.Count
        privateWS_MB=[Math]::Round($Median.privateWS / 1e6,2)
        privateBytes_MB=[Math]::Round($Median.privateBytes / 1e6,2)
        sumWS_MB=[Math]::Round($Median.sumWS / 1e6,2)
    }
}
$homeRun=Read-TrinityResult 'overmatch-home'
Confirm-TrinityHash BLACKOUT $homeRun.sha256
foreach($row in $homeRun.summary){
    $data=@($homeRun.records|Where-Object scenario -eq $row.scenario)
    Format-TrinityMeasurement BLACKOUT $row.scenario $data $row
}
foreach($file in 'overmatch-pages','overmatch-public'){
    $pages=Read-TrinityResult $file
    Confirm-TrinityHash BLACKOUT $pages.sha256
    foreach($page in $pages.scenarios){
        if($page.valid -ne $page.runs.Count){throw 'Invalid navigation'}
        Format-TrinityMeasurement BLACKOUT $page.name $page.runs $page.median
    }
}
foreach($file in 'eclipse-home','eclipse-example'){
    $gecko=Read-TrinityResult $file
    Confirm-TrinityHash ECLIPSE $gecko.summary.launcherSHA256
    Format-TrinityMeasurement ECLIPSE $gecko.records[0].scenario $gecko.records $gecko.summary
}
$servo=Read-TrinityResult 'singularity-local'
Confirm-TrinityHash SINGULARITY $servo.summary.sha256
Format-TrinityMeasurement SINGULARITY 'dev-local-only' $servo.records $servo.summary
