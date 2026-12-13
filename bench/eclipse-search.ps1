#requires -Version 7.0
param([Parameter(Mandatory)][string]$Launcher,
      [ValidateSet(0,4096,32768)][int]$NurseryKiB=0,
      [switch]$AllocatorTrial,
      [switch]$RepeatHome,
      [ValidateSet('threshold','slice')][string]$WarmGc,
      [string]$Report="$PSScriptRoot/../reports/local/eclipse-search.json",
      [ValidateSet('google','example','home')][string]$Page='google')
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$exe=Get-Item $Launcher
$engine=(Get-Item (Join-Path $exe.DirectoryName runtime/firefox.exe)).FullName
$xul=Join-Path $exe.DirectoryName runtime/xul.dll
$sha=(Get-FileHash $xul).Hash
$comparison='ECLIPSE before lean.js'
if($RepeatHome){
    if($AllocatorTrial -or $NurseryKiB -or $Page -ne 'home'){throw 'RepeatHome requires home only'}
    $comparison='same-profile-second-start'
}
if(Test-Path Env:MALLOC_OPTIONS){throw 'External allocator configuration would bias comparison'}
if($AllocatorTrial){
    if($NurseryKiB){throw 'Only one experiment per comparison'}
    $comparison='mozjemalloc-f'
}
if($NurseryKiB -or $WarmGc){
    if($WarmGc -and ($NurseryKiB -or $AllocatorTrial -or $RepeatHome)){throw 'Overlapping GC experiments'}
    if($WarmGc){
        $comparison="warm-$WarmGc"
        if($WarmGc -eq 'threshold'){$keyName='gc_allocation_threshold_mb';$value=16}
        else{$keyName='gc_incremental_slice_ms';$value=4}
    }else{
        $comparison="nursery-$NurseryKiB"
        $keyName='nursery.max_kb';$value=$NurseryKiB
    }
    $prefName="javascript.options.mem.$keyName"
    $basePrefs=Get-Content "$PSScriptRoot/../editions/eclipse/theme/user.js" -Raw
    if($basePrefs.Contains($prefName)){throw 'Baseline already overrides tested preference'}
    $limit='user_pref("'+$prefName+'", '+$value+');'
}
function Initialize-EclipseProfile($Info){
    $argsBefore=$Info.Arguments
    $Info.Arguments='--test --home'
    $proc=[Diagnostics.Process]::Start($Info)
    $win=$null
    try{
        for($k=0;$k -lt 50;$k++){
            Start-Sleep -Milliseconds 500
            if($proc.HasExited){throw 'Warmup exited early'}
            $win=Get-Process -Id ([VantaGroup]::Tree($proc.Id)) -ErrorAction SilentlyContinue |
                Where-Object {$_.MainWindowTitle -like '*ECLIPSE*' -and $_.Path -eq $engine} |
                Select-Object -First 1
            if($win){break}
        }
        if(!$win){throw 'No warmup window'}
        Start-Sleep -Seconds 12
    }finally{
        $Info.Arguments=$argsBefore
        if($win -and !$win.HasExited){$null=$win.CloseMainWindow()}
        if(!$proc.WaitForExit(20000) -or $proc.ExitCode -ne 0){throw 'Profile warmup failed'}
        $proc.Dispose()
    }
}
function Add-EclipseRoles($Sample,$RootId,$BrowserId){
    # Inspect only sampled PIDs that still belong to this launcher, after sampling.
    # Unknown or departed processes still count. Never record command lines.
    $live=[VantaGroup]::Tree($RootId)
    foreach($entry in $Sample.lastProcesses){
        $role='unknown'
        if($entry.pid -eq $RootId){$role='launcher'}
        elseif($entry.pid -eq $BrowserId){$role='browser'}
        elseif($entry.pid -in $live){
            $child=Get-CimInstance Win32_Process -Filter "ProcessId=$($entry.pid)" -Property Name,CommandLine -ErrorAction SilentlyContinue
            if($child.Name -eq 'firefox.exe' -and $child.CommandLine -match '\s(content|tab|gpu|socket|rdd|utility|gmplugin|vr|forkserver)\s*$'){
                $role=$Matches[1].ToLowerInvariant()
            }
        }
        $entry|Add-Member -NotePropertyName role -NotePropertyValue $role
    }
}
$base=Join-Path $env:TEMP "VantaCompare-$([guid]::NewGuid())"
$title=switch($Page){google{'*rust programming language*Google*'} example{'*Example Domain*'} home{'*ECLIPSE*'}}
$rows=foreach($round in 1..3){
    $modes=if($round -eq 2){'eco','control'}else{'control','eco'}
    if($RepeatHome){$modes='control','eco'}
    foreach($mode in $modes){
        $profile=Join-Path $base "$mode-$round"
        if($RepeatHome){$profile=Join-Path $base "pair-$round"}
        New-Item -ItemType Directory -Path $profile -Force|Out-Null
        $info=[Diagnostics.ProcessStartInfo]::new($exe.FullName,"--test --$Page")
        $info.UseShellExecute=$false
        $info.Environment['LOCALAPPDATA']=$profile
        $null=$info.Environment.Remove('VANTA_FIREFOX')
        $null=$info.Environment.Remove('VANTA_CONTROL')
        $null=$info.Environment.Remove('VANTA_FEED_TRIAL')
        if($AllocatorTrial){
            # Only the paired child inherits this. The system environment is unchanged.
            if($mode -eq 'eco'){$info.Environment['MALLOC_OPTIONS']='f'}
        }elseif($NurseryKiB -or $WarmGc){
            # Both isolated profiles use the same unmanaged file and managed CSS.
            $dir=Join-Path $profile 'VANTA/EclipseTest/Profile'
            New-Item -ItemType Directory -Path $dir -Force | Out-Null
            $text="// ECLIPSE temporary comparison`n$basePrefs`n"
            if($mode -eq 'eco'){$text+=$limit}
            Set-Content (Join-Path $dir 'user.js') -Value $text -Encoding utf8NoBOM
            if($WarmGc){
                Initialize-EclipseProfile $info
                if(!(Test-Path (Join-Path $dir 'prefs.js'))){throw 'Missing warm profile'}
            }
        }elseif(!$RepeatHome -and $mode -eq 'eco'){$info.Environment['VANTA_FEED_TRIAL']='1'}
        $clock=[Diagnostics.Stopwatch]::StartNew()
        $p=[Diagnostics.Process]::Start($info)
        $browser=$null
        $row=[ordered]@{round=$round;mode=$mode;verified=$false;reason='page not confirmed'}
        try{
            for($i=0;$i -lt 45;$i++){
                Start-Sleep -Milliseconds 500
                if($p.HasExited){throw 'Unexpected exit'}
                $browser=Get-Process -Name firefox -ErrorAction SilentlyContinue |
                    Where-Object {$_.MainWindowHandle -ne [IntPtr]::Zero -and $_.Path -eq $engine} |
                    Select-Object -First 1
                if($browser -and $browser.MainWindowTitle -like $title){break}
            }
            if(!$browser){Write-Host "::error::No packaged window $Page $mode";throw 'No window from packaged Gecko'}
            if($browser.Id -notin [VantaGroup]::Tree($p.Id)){throw 'Unrelated window'}
            if($i -lt 45){
                $row.titleMs=$clock.ElapsedMilliseconds
                Start-Sleep -Seconds 7
                $measurement=Measure-VantaGroup "$Page-$mode" 12 500 -Gecko
                if($Page -eq 'google'){
                    Start-Sleep -Seconds 47
                    $idle=Measure-VantaGroup "$Page-$mode-idle" 12 500 -Gecko
                    if($idle.maxProcesses -lt 3 -or $browser.Id -notin [VantaGroup]::Tree($p.Id)){throw 'Lost browser at idle'}
                    $row.idle=$idle
                }
                $browser.Refresh()
                $row.responding=$browser.Responding
                if($measurement.maxProcesses -lt 3 -or $browser.MainWindowTitle -notlike $title){throw 'Page or tree changed'}
                $valid=$true
                if($Page -eq 'google'){
                    # Accessibility is activated only after sampling.
                    $valid=(powershell.exe -NoProfile -File "$PSScriptRoot/verify-search.ps1" -Handle $browser.MainWindowHandle.ToInt64()) -eq 'verified'
                    $row.reason='no confirmed result link'
                }
                if($valid){
                    Add-EclipseRoles $measurement $p.Id $browser.Id
                    if($Page -eq 'google'){Add-EclipseRoles $idle $p.Id $browser.Id}
                    $row.verified=$true
                    $row.reason='ok'
                    $row.data=$measurement
                }
            }
        }finally{
            if($browser -and !$browser.HasExited){$null=$browser.CloseMainWindow()}
            if(!$p.WaitForExit(20000)){Write-Host "::error::Window did not close $Page $mode";throw 'Window did not close'}
            $p.Dispose()
        }
        if($NurseryKiB -or $WarmGc){
            $prefs=Get-Content -LiteralPath (Join-Path $dir 'prefs.js') -Raw
            if(!$prefs.Contains('user_pref("dom.ipc.processPrelaunch.enabled", false);') -or
               $prefs.Contains($limit) -ne ($mode -eq 'eco') -or
               ($mode -eq 'control' -and $prefs.Contains($prefName))){
                throw "Unexpected Gecko prefs for $mode"
            }
        }elseif($AllocatorTrial -or $RepeatHome){
            $userJs=Join-Path $profile 'VANTA/EclipseTest/Profile/user.js'
            if((Get-Content $userJs -Raw).ReplaceLineEndings() -cne (Get-Content "$PSScriptRoot/../editions/eclipse/theme/user.js" -Raw).ReplaceLineEndings()){
                throw 'Different Gecko preferences during comparison'
            }
            if($RepeatHome -and $mode -eq 'control'){
                if(!(Test-Path (Join-Path $profile 'VANTA/EclipseTest/Profile/prefs.js'))){throw 'No profile to reopen'}
                Start-Sleep -Seconds 3
            }
        }elseif($mode -eq 'eco'){
            $prefs=Get-Content -LiteralPath (Join-Path $profile 'VANTA/EclipseTest/Profile/prefs.js') -Raw
            foreach($line in 'user_pref("browser.newtabpage.activity-stream.feeds.weatherfeed", false);',
                             'user_pref("dom.ipc.keepProcessesAlive.privilegedabout", 0);',
                             'user_pref("browser.smartwindow.autoTabGrouping.preloadModels", false);',
                             'user_pref("dom.ipc.processPrelaunch.enabled", false);'){
                if(!$prefs.Contains($line)){throw "Gecko did not persist $line"}
            }
        }
        [pscustomobject]$row
        if(!$row.verified -and $Page -eq 'google'){break}
    }
    if(!$row.verified -and $Page -eq 'google'){break}
}
$summary=foreach($mode in 'control','eco'){
    $good=@($rows|Where-Object {$_.mode -eq $mode -and $_.verified})
    if($good.Count -eq 3){
        $item=[ordered]@{mode=$mode}
        $item.titleMs=Get-OvermatchMedian $good.titleMs
        $item.unresponsive=@($good|Where-Object {!$_.responding}).Count
        foreach($key in 'privateWS','privateBytes','cpuOneCorePercent','maxProcesses','peakPrivateWS','peakPrivateBytes','pageFaults'){
            $item[$key]=Get-OvermatchMedian $good.data.$key
        }
        if($Page -eq 'google'){
            $item.idlePrivateWS=Get-OvermatchMedian $good.idle.privateWS
            $item.idlePrivateBytes=Get-OvermatchMedian $good.idle.privateBytes
            $item.idleFaultsPerSecond=Get-OvermatchMedian @($good|ForEach-Object {$_.idle.pageFaults*1000/($_.idle.samples[-1].ms-$_.idle.samples[0].ms)})
            $item.changeWS=Get-OvermatchMedian @($good|ForEach-Object {$_.idle.privateWS-$_.data.privateWS})
        }
        [pscustomobject]$item
    }
}
if((Get-FileHash $xul).Hash -ne $sha){throw 'Engine changed'}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
@{page=$Page;control=$comparison;date=[DateTimeOffset]::Now.ToString('o');xul=$sha;launcher=(Get-FileHash $exe.FullName).Hash;summary=@($summary);records=@($rows)}|ConvertTo-Json -Depth 12|Set-Content $Report
if(@($summary).Count -ne 2){Write-Host "::warning::$Page inconclusive ($($row.reason)), no comparison";return}
foreach($m in $summary){Write-Host "::notice::$Page $($m.mode) Private WS $($m.privateWS) bytes, Private Bytes $($m.privateBytes), processes $($m.maxProcesses)"}
foreach($m in $summary){Write-Host "::notice::$Page $($m.mode) title $($m.titleMs) ms, unresponsive $($m.unresponsive), faults $($m.pageFaults), CPU $($m.cpuOneCorePercent), peak private WS $($m.peakPrivateWS), peak commit $($m.peakPrivateBytes)"}
if($Page -eq 'google'){
    foreach($m in $summary){Write-Host "::notice::google $($m.mode) paired WS delta $($m.changeWS) bytes, idle faults/s $($m.idleFaultsPerSecond)"}
    foreach($m in $summary){Write-Host "::notice::google 60s $($m.mode) Private WS $($m.idlePrivateWS) bytes, Private Bytes $($m.idlePrivateBytes)"}
}
