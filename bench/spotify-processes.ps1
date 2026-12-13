#requires -Version 7.0
param([string]$Binary="$PSScriptRoot/../target/release/vanta.exe",
      [string]$Report="$PSScriptRoot/../reports/local/spotify-processes.json",
      [ValidateSet('default','compact','interpreter','paired')][string]$Experiment='default')
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$exe=Get-Item -LiteralPath $Binary
$sequence=if($Experiment -eq 'paired'){'compact','default','default','compact','compact','default'}else{@($Experiment)*3}
$run=0
$records=foreach($mode in $sequence){
    $run++
    $name='catalog-'+[guid]::NewGuid().ToString('N')
    $log=Join-Path $env:LOCALAPPDATA "VANTA/Checks/$name.tsv"
    $config=[Diagnostics.ProcessStartInfo]::new($exe.FullName,"--verify=$name")
    $config.UseShellExecute=$false
    if($config.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']){throw 'External browser arguments present'}
    # Only in this local test process, never the user profile or release build.
    if($mode -ne 'default'){
        $js=if($mode -eq 'compact'){'--optimize-for-size'}else{'--jitless'}
        $config.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']="--js-flags=$js"
    }
    $p=[Diagnostics.Process]::Start($config)
    try{
        $wait=[Diagnostics.Stopwatch]::StartNew()
        do{
            if($p.HasExited -or $wait.Elapsed.TotalSeconds -gt 55){throw 'Missing catalog samples'}
            Start-Sleep -Milliseconds 250
            $lines=@(Get-Content $log -ErrorAction SilentlyContinue | Where-Object {$_ -match '^sample'})
        }until($lines.Count -ge 8)
        $attempt=0
        do {
        $attempt++
        $lines=@(Get-Content $log|Where-Object {$_ -match '^sample'})
        $ids=($lines[-1] -split "\t")[5]|ConvertFrom-Json
        if($ids -notcontains $p.Id){throw 'Wrong shell'}
        $tree=[VantaGroup]::Tree($p.Id)
        $infos=Get-CimInstance Win32_Process -Filter (($ids|ForEach-Object {"ProcessId=$_"}) -join ' OR ')
        $unstable=$false
        $data=foreach($id in $ids){
            $info=$infos | Where-Object ProcessId -eq $id
            if(!$info){$unstable=$true;break}
            if($tree -notcontains $id){throw 'External profile in use'}
            $role=if($id -eq $p.Id){'shell'}
            elseif($info.CommandLine -match '--type=([\w-]+)'){$Matches[1]}
            elseif($info.CommandLine -match '--embedded-browser-webview=1'){'browser'}
            else{'unknown'}
            if($role -eq 'utility' -and $info.CommandLine -match '--utility-sub-type=([A-Za-z0-9._-]+)'){$role=$Matches[1]}
            if($role -eq 'renderer' -and $mode -ne 'default' -and !$info.CommandLine.Contains($js)){throw 'Test option did not reach renderer'}
            try{$m=[VantaGroup]::Read($id)}catch{
                if(Get-Process -Id $id -ErrorAction Ignore){throw}
                $unstable=$true;break
            }
            [pscustomobject]@{id=$id;role=$role;privateWS=$m[0];privateBytes=$m[1];sumWS=$m[2]}
        }
        if($unstable){
            if($attempt -ge 4 -or $p.HasExited){throw 'No complete snapshot after renderer changes'}
            Start-Sleep -Milliseconds 1050
        }
        }while($unstable)
        if(@($data).Count -ne $ids.Count -or !($data|Where-Object role -eq renderer)){throw 'Incomplete process data'}
        if(!$p.WaitForExit(30000) -or $p.ExitCode){throw 'Catalog test did not finish'}
        $final=Get-Content $log
        if(@($final -match '^sample').Count -ne 15 -or !($final -match '^navigation\s+\d+\s+true\s+200\s+') -or !($final -match '^exit')){throw 'Incomplete run'}
        $samples=@($final -match '^sample'|ForEach-Object {[long](($_ -split "	")[2])})
        $commit=@($final -match '^sample'|ForEach-Object {[long](($_ -split "	")[3])})
        [pscustomobject]@{run=$run;mode=$mode;processes=$data;privateWS=Get-OvermatchMedian $samples;privateBytes=Get-OvermatchMedian $commit;peak=($samples|Measure-Object -Maximum).Maximum;navigationMs=[int](($final -match '^navigation')[-1] -split "	")[1]}
    }finally{
        if(!$p.HasExited){$null=$p.CloseMainWindow()}
        $p.Dispose()
    }
}
if($Experiment -eq 'paired'){
    $summary=foreach($set in $records|Group-Object mode){
        [pscustomobject]@{mode=$set.Name;privateWS=Get-OvermatchMedian $set.Group.privateWS;privateBytes=Get-OvermatchMedian $set.Group.privateBytes;navigationMs=Get-OvermatchMedian $set.Group.navigationMs}
    }
    New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
    @{experiment=$Experiment;sha256=(Get-FileHash $exe.FullName).Hash;date=[DateTimeOffset]::Now.ToString('o');records=$records;summary=$summary}|ConvertTo-Json -Depth 8|Set-Content $Report
    $summary|Format-Table
    return
}
$summary=foreach($role in ($records.processes.role|Sort-Object -Unique)){
    $values=foreach($record in $records){
        ($record.processes|Where-Object role -eq $role|Measure-Object privateWS -Sum).Sum
    }
    [pscustomobject]@{role=$role;privateWS=Get-OvermatchMedian $values}
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
@{experiment=$Experiment;privateWS=Get-OvermatchMedian $records.privateWS;navigationMs=Get-OvermatchMedian $records.navigationMs;sha256=(Get-FileHash $exe.FullName).Hash;date=[DateTimeOffset]::Now.ToString('o');records=$records;summary=$summary}|ConvertTo-Json -Depth 8|Set-Content $Report
$summary|Sort-Object privateWS -Descending|Format-Table
