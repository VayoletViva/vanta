#requires -Version 7.0
param(
    [ValidateRange(3,101)][int]$Runs = 7,
    [ValidateRange(2,3600)][int]$Seconds = 10,
    [string]$Exe = "$PSScriptRoot/../target/release/vanta.exe",
    [string]$Report = "$PSScriptRoot/../reports/local/zero.json"
)
$ErrorActionPreference = 'Stop'
if (![Environment]::Is64BitProcess -or !$IsWindows) { throw 'Requires Windows x64 PowerShell' }
$file = Get-Item -LiteralPath $Exe
if (!('ZeroCounters' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
[StructLayout(LayoutKind.Sequential)]
public struct ZeroCounters {
    public uint cb, faults;
    public ulong peakWS, ws, peakPaged, paged, peakNonPaged, nonPaged,
        pagefile, peakPagefile, privateBytes, privateWS, sharedCommit;
    [DllImport("kernel32.dll",SetLastError=true)]
    static extern bool K32GetProcessMemoryInfo(IntPtr h, ref ZeroCounters info, uint size);
    public static ZeroCounters Read(IntPtr process) {
        var info = new ZeroCounters();
        info.cb = (uint)Marshal.SizeOf(info);
        if (!K32GetProcessMemoryInfo(process,ref info,info.cb) || info.privateWS == 0 || info.privateWS > info.ws)
            throw new InvalidOperationException("PROCESS_MEMORY_COUNTERS_EX2 unavailable or invalid");
        return info;
    }
}
'@
}
function Get-ZeroMedian([double[]]$Values) {
    [array]::Sort($Values)
    $n = $Values.Count
    ($Values[($n-1) -shr 1] + $Values[$n -shr 1]) / 2
}
$rows = foreach ($i in 1..$Runs) {
    $name = 'Local\VantaReady-' + [guid]::NewGuid().ToString('N')
    $ready = [Threading.EventWaitHandle]::new($false,'ManualReset',$name)
    $p = [Diagnostics.Process]::new()
    $p.StartInfo.FileName = $file.FullName
    $p.StartInfo.UseShellExecute = $false
    $p.StartInfo.Arguments = $name
    $started = $false
    try {
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $started = $p.Start()
        if (!$started -or !$ready.WaitOne(10000)) { throw "No first paint signal, run $i" }
        $startup = $watch.Elapsed.TotalMilliseconds
        Start-Sleep -Milliseconds 1000
        $p.Refresh()
        if (!$p.MainWindowHandle) { throw 'No visible shell window' }
        $cpu = $p.TotalProcessorTime
        $watch.Restart()
        $samples = foreach ($j in 1..($Seconds * 4)) {
            Start-Sleep -Milliseconds 250
            [ZeroCounters]::Read($p.Handle)
        }
        $p.Refresh()
        $cpuDelta = ($p.TotalProcessorTime - $cpu).TotalMilliseconds
        $elapsed = $watch.Elapsed.TotalMilliseconds
        [pscustomobject]@{
            run = $i
            startupMs = $startup
            privateWSBytes = Get-ZeroMedian $samples.privateWS
            privateBytes = Get-ZeroMedian $samples.privateBytes
            workingSetBytes = Get-ZeroMedian $samples.ws
            sampledPeakPrivateWSBytes = ($samples.privateWS | Measure-Object -Maximum).Maximum
            peakWorkingSetBytes = $samples[-1].peakWS
            idleMs = $elapsed
            cpuMs = $cpuDelta
            cpuOneCorePercent = 100 * $cpuDelta / $elapsed
        }
    } finally {
        $ready.Dispose()
        if ($started -and !$p.HasExited) {
            if (!$p.CloseMainWindow() -or !$p.WaitForExit(5000)) { throw 'Shell failed to close' }
        }
        if ($started -and $p.ExitCode -ne 0) { throw "Exit code $($p.ExitCode)" }
        $p.Dispose()
    }
}
$median = [ordered]@{}
foreach ($key in $rows[0].PSObject.Properties.Name) {
    if ($key -ne 'run') { $median[$key] = Get-ZeroMedian $rows.$key }
}
$result = [ordered]@{
    scenario = 'zero-tabs-engine-off-shell-only'
    date = [DateTimeOffset]::Now.ToString('o')
    os = [Environment]::OSVersion.VersionString
    logicalProcessors = [Environment]::ProcessorCount
    exeBytes = $file.Length
    sha256 = (Get-FileHash -LiteralPath $file.FullName).Hash
    median = $median
    runs = $rows
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report))) | Out-Null
$result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $Report -Encoding utf8
$result | ConvertTo-Json -Depth 5
