#requires -Version 7.0
param([string]$Before="$PSScriptRoot/../dist/VANTA.exe",
      [string]$After="$PSScriptRoot/../target/release/vanta.exe",
      [string]$Report="$PSScriptRoot/../reports/local/restore.json")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
. "$PSScriptRoot/window.ps1"
. "$PSScriptRoot/session-window.ps1"
$dir=Join-Path $env:LOCALAPPDATA VANTA/TestShell
New-Item -ItemType Directory -Force $dir|Out-Null
$file=Join-Path $dir 'session.tsv'
$history=Join-Path $dir 'history.tsv'
$backup=@{}
foreach($path in $file,$history){
    if(Test-Path -LiteralPath $path){$backup[$path]=[IO.File]::ReadAllBytes($path)}
}
$urls=1..10|ForEach-Object {"https://example.com/#session$_"}
try{
    $records=foreach($mode in 'before','after','after','before','before','after'){
        $binary=if($mode -eq 'before'){$Before}else{$After}
        $urls|ForEach-Object {"$_`tTest"}|Set-Content -LiteralPath $file -Encoding utf8
        $p=Start-Process $binary -ArgumentList '--test-window' -PassThru
        try{
            if(!$p.WaitForInputIdle(10000)){throw 'No shell'}
            $p.Refresh()
            $window=$p.MainWindowHandle
            $edit=[VantaWindowTest]::GetDlgItem($window,1)
            $scale=[VantaWindowTest]::GetDpiForWindow($window)/96
            $width=[int]([VantaWindowTest]::Width($window)/$scale)
            [SpectreTest]::ClickRestore($window)
            for($k=0;$k -lt 60;$k++){
                Start-Sleep -Milliseconds 100
                $dialog=[SpectreTest]::GetLastActivePopup($window)
                if($dialog -and $dialog -ne $window){break}
            }
            [uint32]$owner=0
            $null=[SpectreTest]::GetWindowThreadProcessId($dialog,[ref]$owner)
            $yes=[SpectreTest]::GetDlgItem($dialog,6)
            if($owner -ne $p.Id -or !$yes -or $window -eq $dialog){throw 'Missing confirmation'}
            $null=[SpectreTest]::PostMessage($yes,245,0,0)
            if($mode -eq 'after'){Wait-VantaAddress $urls[0]}else{Wait-VantaAddress $urls[-1]}
            Start-Sleep -Seconds 5
            $row=Measure-VantaGroup $mode
            if($row.maxProcesses -lt 3){throw 'Missing web processes'}
            if($mode -eq 'after'){
                Invoke-VantaClick ($width-66) 22
                Wait-VantaAddress $urls[1]
                Start-Sleep -Seconds 2
                $second=Measure-VantaGroup 'second'
                if($second.maxProcesses -le $row.maxProcesses){throw 'Second page not created'}
                $row|Add-Member -NotePropertyName second -NotePropertyValue $second
            }
            $row
        }finally{
            if(!$p.HasExited){$null=$p.CloseMainWindow();if(!$p.WaitForExit(15000)){throw 'Close failed'}}
            $p.Dispose()
        }
        $saved=@(Get-Content $file|ForEach-Object {($_ -split "`t")[0]})
        if($saved.Count -ne 10 -or (Compare-Object $urls $saved)){throw 'Session lost addresses'}
        Start-Sleep -Seconds 2
    }
}finally{
    foreach($path in $backup.Keys){[IO.File]::WriteAllBytes($path,$backup[$path])}
}
$summary=foreach($set in $records|Group-Object scenario){
    $line=[ordered]@{mode=$set.Name}
    foreach($key in 'privateWS','privateBytes','sumWS','maxProcesses','cpuOneCorePercent'){
        $line[$key]=Get-OvermatchMedian $set.Group.$key
    }
    [pscustomobject]$line
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
@{before=(Get-FileHash $Before).Hash;after=(Get-FileHash $After).Hash;records=$records;summary=$summary;date=[DateTimeOffset]::Now.ToString('o')}|ConvertTo-Json -Depth 10|Set-Content $Report
$summary|Format-Table
