#requires -Version 7.0
param(
    [string]$Baseline="$PSScriptRoot/../reports/spectre-home.json",
    [string]$Current="$PSScriptRoot/../reports/overmatch-home.json",
    [string]$Binary="$PSScriptRoot/../dist/VANTA.exe",
    [string]$Output="$PSScriptRoot/../reports/local/gate.json",
    [ValidateRange(0,100)][double]$TolerancePercent=5,
    [string]$Justification=''
)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$old=Get-Content -LiteralPath $Baseline -Raw|ConvertFrom-Json
$new=Get-Content -LiteralPath $Current -Raw|ConvertFrom-Json
if($new.sha256 -ne (Get-FileHash $Binary).Hash -or $old.suite -ne $new.suite){throw 'Incompatible input'}
$cases=switch($new.suite){
    'Home' {'home','plus','return1','return2','return3'}
    'Scale' {'tabs5','tabs10','tabs21'}
    default {throw 'Unsupported suite'}
}
$rows=foreach($scenario in $cases){
    $a=@($old.records|Where-Object scenario -eq $scenario)
    $b=@($new.records|Where-Object scenario -eq $scenario)
    if($a.Count -lt 3 -or $b.Count -lt 3){throw "Missing runs for $scenario"}
    foreach($run in ($a+$b)){
        if($run.samples.Count -lt 6){throw "Incomplete samples for $scenario"}
        foreach($sample in $run.samples){
            if($new.suite -eq 'Home' -and $sample.pids.Count -ne 1){throw "Zero Engine failed for $scenario"}
            if($new.suite -eq 'Scale' -and $sample.pids.Count -lt 3){throw "Missing engine for $scenario"}
        }
    }
    foreach($key in 'privateWS','privateBytes','sumWS','peakPrivateWS'){
        $before=Get-OvermatchMedian $a.$key
        $after=Get-OvermatchMedian $b.$key
        if($before -le 0 -or $after -le 0){throw "Missing $key"}
        [pscustomobject]@{scenario=$scenario;metric=$key;before=$before;after=$after;regression=$after -gt $before*(1+$TolerancePercent/100)}
    }
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Output)))|Out-Null
@{old=$old.sha256;current=$new.sha256;rows=$rows;tolerancePercent=$TolerancePercent;justification=$Justification}|ConvertTo-Json -Depth 5|Set-Content -LiteralPath $Output
$issues=@($rows|Where-Object regression)
if($issues.Count){
    $issues|Format-Table
    if([string]::IsNullOrWhiteSpace($Justification)){throw 'Memory regression needs review'}
}
Write-Output "Inspected $($rows.Count) metrics, $($issues.Count) above tolerance"
