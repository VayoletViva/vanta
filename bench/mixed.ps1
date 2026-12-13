#requires -Version 7.0
param([string]$Binary="$PSScriptRoot/../target/release/vanta.exe",
      [string]$Report="$PSScriptRoot/../reports/local/mixed.json",
      [ValidateRange(1,10)][int]$Runs=3)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window.ps1"
. "$PSScriptRoot/group.ps1"
$exe=Get-Item -LiteralPath $Binary
$hash=(Get-FileHash $exe.FullName).Hash
$root=Join-Path $env:LOCALAPPDATA 'VantaBench/Mixed'
$shell=Join-Path $root 'VANTA/TestShell'
New-Item -ItemType Directory -Force -Path $shell | Out-Null
$sites='example.com/','en.wikipedia.org/wiki/Main_Page','duckduckgo.com/','example.org/','example.com/#active'
$modes='BLACKOUT','ECO','BALANCED','OVERDRIVE'
$records=foreach($round in 1..$Runs){
    foreach($step in 0..3){
        $id=($step+$round-1)%4
        [IO.File]::WriteAllBytes("$shell/appearance",[byte[]]@(0,$id))
        $info=[Diagnostics.ProcessStartInfo]::new($exe.FullName,'--test-window')
        $info.UseShellExecute=$false
        $info.Environment['LOCALAPPDATA']=$root
        $p=[Diagnostics.Process]::Start($info)
        try{
            if(!$p.WaitForInputIdle(15000)){throw 'No window'}
            $p.Refresh()
            $window=$p.MainWindowHandle
            $edit=[VantaWindowTest]::GetDlgItem($window,1)
            if(!$edit){throw 'No address field'}
            $scale=[VantaWindowTest]::GetDpiForWindow($window)/96
            $width=[int]([VantaWindowTest]::Width($window)/$scale)
            foreach($site in $sites){
                if($site -ne $sites[0]){
                    Invoke-VantaClick ($width-22) 22
                    Wait-VantaAddress ''
                }
                Open-VantaAddress $site
            }
            Start-Sleep -Seconds 18
            $row=Measure-VantaGroup $modes[$id] 10 500
            $switch=foreach($site in $sites){
                $clock=[Diagnostics.Stopwatch]::StartNew()
                Invoke-VantaClick ($width-66) 22
                Wait-VantaAddress "https://$site"
                $clock.ElapsedMilliseconds
            }
            $row|Add-Member -NotePropertyMembers @{round=$round;addressSwitchMs=$switch}
            $row
            Write-Host $round $modes[$id] ($row.privateWS/1e6)
        }finally{
            if(!$p.HasExited){$null=$p.CloseMainWindow();if(!$p.WaitForExit(15000)){throw 'Close failed'}}
            $p.Dispose()
        }
        if((Get-FileHash $exe.FullName).Hash -ne $hash){throw 'Binary changed'}
    }
}
$summary=foreach($g in ($records|Group-Object scenario)){
    $r=[ordered]@{mode=$g.Name;runs=$g.Count}
    foreach($key in 'privateWS','privateBytes','cpuOneCorePercent','maxProcesses','addressSwitchMs'){
        $r[$key]=Get-OvermatchMedian @($g.Group|ForEach-Object { $_.$key })
    }
    [pscustomobject]$r
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
[ordered]@{date=[DateTimeOffset]::Now.ToString('o');sha256=$hash;sites=$sites;summary=@($summary);records=@($records)}|ConvertTo-Json -Depth 10|Set-Content -LiteralPath $Report -Encoding utf8
$summary|Format-Table -AutoSize
