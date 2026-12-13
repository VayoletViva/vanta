#requires -Version 7.0
param([ValidateRange(1,15)][int]$Runs=3,
      [string]$Binary="$PSScriptRoot/../editions/singularity/target/debug/vanta-singularity.exe",
      [string]$Report="$PSScriptRoot/../reports/local/singularity.json")
$ErrorActionPreference='Stop'
. "$PSScriptRoot/group.ps1"
$exe=Get-Item -LiteralPath $Binary
$records=foreach($run in 1..$Runs){
    $config=[Diagnostics.ProcessStartInfo]::new($exe.FullName,'--local-probe')
    $config.UseShellExecute=$false
    $config.RedirectStandardOutput=$true
    $config.CreateNoWindow=$true
    $p=[Diagnostics.Process]::Start($config)
    try {
        $timer=[Diagnostics.Stopwatch]::StartNew()
        do {
            $next=$p.StandardOutput.ReadLineAsync()
            if(!$next.Wait([Math]::Max(1,95000-[int]$timer.ElapsedMilliseconds))){throw 'Frame timeout'}
            $line=$next.Result
            if($null -eq $line){throw 'Servo exited without a confirmed frame'}
        }until($line -match '^Local frame ready after (\d+) ms, PID (\d+)$')
        if([int]$Matches[2] -ne $p.Id){throw 'Unexpected probe PID'}
        $ready=[int]$Matches[1]
        $row=Measure-VantaGroup 'servo-local-software' 10 400
        if(!$p.WaitForExit(20000) -or $p.ExitCode -ne 0){throw 'Probe shutdown failed'}
        $row|Add-Member -NotePropertyName frameMs -NotePropertyValue $ready
        $row
    }finally{$p.Dispose()}
}
$summary=[ordered]@{runs=$Runs;sha256=(Get-FileHash $exe.FullName).Hash;exeBytes=$exe.Length}
foreach($key in 'frameMs','privateWS','privateBytes','sumWS','peakPrivateWS','cpuOneCorePercent','maxProcesses'){
    $summary[$key]=Get-OvermatchMedian $records.$key
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report)))|Out-Null
@{date=[DateTimeOffset]::Now.ToString('o');summary=$summary;records=@($records)} | ConvertTo-Json -Depth 10 | Set-Content $Report
$summary
