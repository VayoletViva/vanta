#requires -Version 7.0
param([string]$Binary="$PSScriptRoot/../target/release/vanta.exe",
      [string]$Report="$PSScriptRoot/../reports/local/browser-wide.json")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$directory=Split-Path -Parent ([IO.Path]::GetFullPath($Report))
New-Item -ItemType Directory -Force -Path $directory|Out-Null
$sha=(Get-FileHash $Binary).Hash
$raw=Join-Path $directory "browser-runs-$([guid]::NewGuid().ToString('N'))"
$records=foreach($round in 1..3){
    $modes=if($round -eq 2){'compact','default'}else{'default','compact'}
    foreach($mode in $modes){
        $path=Join-Path $raw "$mode-$round.json"
        & "$PSScriptRoot/core.ps1" -Cases blank,example,wiki,duck,gemini -Runs 1 -Compact:($mode -eq 'compact') -Binary $Binary -Report $path
        $part=Get-Content $path -Raw|ConvertFrom-Json
        if($part.sha256 -ne $sha -or $part.scenarios.Count -ne 5){throw 'Invalid measurement'}
        foreach($case in $part.scenarios){
            if($case.valid -ne 1){throw 'Navigation failed'}
            [pscustomobject]@{mode=$mode;round=$round;page=$case.name;run=$case.runs[0]}
        }
    }
}
$summary=foreach($set in $records|Group-Object page,mode){
    $rows=$set.Group.run
    if($rows.Count -ne 3){throw 'Incomplete series'}
    $item=[ordered]@{page=$set.Group[0].page;mode=$set.Group[0].mode}
    foreach($key in 'privateWS','privateBytes','sumWS','navigationMs','controllerMs'){
        $item[$key]=Get-OvermatchMedian $rows.$key
    }
    [pscustomobject]$item
}
@{date=[DateTimeOffset]::Now.ToString('o');sha256=$sha;summary=$summary;records=$records}|ConvertTo-Json -Depth 10|Set-Content $Report
$summary|Format-Table
