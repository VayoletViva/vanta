#requires -Version 7.0
param([string]$Fork="$HOME\vanta-ff162\obj-vanta\dist\bin\firefox.exe",
      [string]$Control="C:\Program Files\Mozilla Firefox\firefox.exe",
      [string]$Output="$PSScriptRoot/../reports/local/eclipse-pair")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$engines=@{stock=$Control;fork=$Fork}
$hashes=@{}
foreach($key in $engines.Keys){
    $exe=Get-Item -LiteralPath $engines[$key]
    $hashes[$key]=(Get-FileHash -LiteralPath (Join-Path $exe.DirectoryName 'xul.dll')).Hash
}
if($hashes.stock -eq $hashes.fork){throw 'Same Gecko runtime on both sides'}
$base=Join-Path $env:LOCALAPPDATA "VantaBench/Gecko-$([guid]::NewGuid().ToString('N'))"
$results=foreach($round in 1..3){
    $order=if($round -eq 2){'fork','stock'}else{'stock','fork'}
    foreach($page in 'home','example'){
        foreach($key in $order){
            $profile=Join-Path $base $key
            New-Item -ItemType Directory -Force -Path $profile|Out-Null
            $file=Join-Path $Output "$key-$page-$round.json"
            $null=& "$PSScriptRoot/eclipse.ps1" -Runs 1 -Engine $engines[$key] -TestRoot $profile -Report $file -Page $page
            $summary=(Get-Content -LiteralPath $file -Raw|ConvertFrom-Json).summary
            if($summary.xulSHA256 -ne $hashes[$key]){throw 'Runtime changed'}
            [pscustomobject]@{case="$key-$page";row=$summary}
        }
    }
}
$rows=foreach($group in ($results|Group-Object case)){
    $record=[ordered]@{case=$group.Name;runs=$group.Count;version=$group.Group[0].row.firefox;xulSHA256=$group.Group[0].row.xulSHA256}
    foreach($metric in 'privateWS','privateBytes','peakPrivateWS','cpuOneCorePercent','maxProcesses'){
        $record[$metric]=Get-OvermatchMedian $group.Group.row.$metric
    }
    [pscustomobject]$record
}
$rows|ConvertTo-Json|Set-Content -LiteralPath (Join-Path $Output 'summary.json')
$rows
