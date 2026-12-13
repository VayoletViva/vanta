#requires -Version 7.0
param(
    [string]$Reports="$PSScriptRoot/../reports",
    [string]$Binary="$PSScriptRoot/../dist/VANTA.exe",
    [switch]$Core,
    [switch]$Blackout, [switch]$Spectre
)
$ErrorActionPreference='Stop'
$sha=(Get-FileHash -LiteralPath $Binary).Hash
$previous=if($Core){'zero-msvc.json'}elseif($Blackout){'core-zero.json'}elseif($Spectre){'blackout-zero.json'}else{'spectre-zero.json'}
$inputs=if($Core){'core-zero.json','core-blank.json','core-sites.json'}elseif($Blackout){'blackout-zero.json','blackout-pages.json','blackout-modes.json','blackout-sites.json'}elseif($Spectre){'spectre-zero.json','spectre-pages.json'}else{'overmatch-zero.json','overmatch-pages.json','overmatch-plugin.json'}
$baseline=Get-Content (Join-Path $Reports $previous) -Raw | ConvertFrom-Json
$all=foreach($file in $inputs){
    $result=Get-Content -LiteralPath (Join-Path $Reports $file) -Raw | ConvertFrom-Json
    if($result.sha256 -ne $sha){throw "Different build in $file"}
    $result
}
$zero=$all[0]
if($zero.scenario -ne $baseline.scenario){throw 'Incompatible zero scenarios'}
$comparison=foreach($metric in 'privateWSBytes','privateBytes','workingSetBytes','startupMs','cpuOneCorePercent','exeBytes'){
    $before=if($metric -eq 'exeBytes'){$baseline.exeBytes}else{$baseline.median.$metric}
    $after=if($metric -eq 'exeBytes'){$zero.exeBytes}else{$zero.median.$metric}
    [pscustomobject]@{metric=$metric;previous=$before;current=$after;change=$after-$before}
}
$comparison | Format-Table -AutoSize
$scenarios=$all[1..($all.Count-1)].scenarios
$measurements=foreach($s in $scenarios){
    if(!$s.median -or $s.valid -ne $s.runs.Count -or $s.valid -lt 3){throw "Incomplete scenario $($s.name)"}
    foreach($run in $s.runs){
        if($run.samples.Count -ne 5 -or $run.browserExitMs -lt $run.samples[-1].ms){throw 'Invalid lifetime'}
        foreach($sample in $run.samples){
            if($sample.pids -notcontains $run.browserPid -or $sample.privateWS -gt $sample.sumWS){throw 'Invalid process accounting'}
        }
    }
    [pscustomobject]@{
        scenario=$s.name
        runs=$s.valid
        controllerMs=$s.median.controllerMs
        navigationMs=$s.median.navigationMs
        privateWS_MB=[math]::Round($s.median.privateWS/1000000,2)
        privateBytes_MB=[math]::Round($s.median.privateBytes/1000000,2)
        sumWS_MB=[math]::Round($s.median.sumWS/1000000,2)
    }
}
$measurements | Format-Table -AutoSize
if(!$Core){
    $old=@{}
    $sources=if($Blackout){'core-blank.json','core-sites.json'}elseif($Spectre){'blackout-pages.json'}else{'spectre-pages.json'}
    foreach($source in $sources){
        $historical=Get-Content (Join-Path $Reports $source) -Raw | ConvertFrom-Json
        foreach($s in $historical.scenarios){$old[$s.name]=$s.median}
    }
    $delta=foreach($s in $scenarios){
        if(!$old.ContainsKey($s.name)){continue}
        $before=$old[$s.name]
        [pscustomobject]@{
            scenario=$s.name
            privateWS_delta_MB=[math]::Round(($s.median.privateWS-$before.privateWS)/1000000,2)
            privateBytes_delta_MB=[math]::Round(($s.median.privateBytes-$before.privateBytes)/1000000,2)
            navigation_delta_ms=$s.median.navigationMs-$before.navigationMs
        }
    }
    $delta | Format-Table -AutoSize
}
Write-Output "SHA256 $sha"
