#requires -Version 7.0
param(
    [ValidateSet('blank','example','wiki','gemini','spotify','spotifylow','spotifybare','spotifyboth','catalog','lite','youtube','duck','fast','low','plugin')]
    [string[]]$Cases = @('blank'),
    [ValidateRange(1,25)][int]$Runs=3,
    [switch]$Compact,
    [string]$Binary="$PSScriptRoot/../target/release/vanta.exe",
    [string]$Report="$PSScriptRoot/../reports/local/core.json"
)
$ErrorActionPreference='Stop'
$exe=Get-Item -LiteralPath $Binary
function Get-CoreMedian([double[]]$Numbers) {
    [array]::Sort($Numbers)
    $n=$Numbers.Count
    ($Numbers[($n-1) -shr 1]+$Numbers[$n -shr 1])/2
}
$results=foreach($case in $Cases){
    $case=$case.ToLowerInvariant()
    $series=foreach($i in 1..$Runs){
        $invalid=@()
        do {
        $name=$case+'-'+[guid]::NewGuid().ToString('N')
        $log=Join-Path $env:LOCALAPPDATA "VANTA/Checks/$name.tsv"
        $config=[Diagnostics.ProcessStartInfo]::new($exe.FullName,"--verify=$name")
        $config.UseShellExecute=$false
        if($config.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']){throw 'External browser flags in benchmark'}
        if($Compact){$config.Environment['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS']='--js-flags=--optimize-for-size'}
        $p=[Diagnostics.Process]::Start($config)
        if(!$p.WaitForExit(60000)){
            $null=$p.CloseMainWindow()
            if(!$p.WaitForExit(5000)){throw "Window did not close for $name"}
            throw "Timeout for $name. Log $log"
        }
        if($p.ExitCode -ne 0){throw "Exit $($p.ExitCode) in $name"}
        $lines=@(Get-Content -LiteralPath $log)
        $p.Dispose()
        $lostProcess=($lines -match '^error.*(os error (5|87)\)|No private WS)')
        if($lostProcess){
            $invalid+=@{id=$name;reason=$lostProcess}
            Write-Warning "Invalid process snapshot $name $lostProcess"
            if($invalid.Count -ge 3){throw "No complete process snapshot for $case"}
            Start-Sleep -Seconds 2
        }
        } while($lostProcess)
        $controller=($lines | Where-Object {$_ -match '^controller'} | Select-Object -First 1) -split "\t"
        $navigation=($lines | Where-Object {$_ -match '^navigation'} | Select-Object -Last 1) -split "\t"
        $exitEvent=($lines | Where-Object {$_ -match '^exit'} | Select-Object -Last 1) -split "\t"
        $samples=@($lines | Where-Object {$_ -match '^sample'} | ForEach-Object {
            $f=$_ -split "\t"
            [pscustomobject]@{ms=[int]$f[1];privateWS=[long]$f[2];privateBytes=[long]$f[3];sumWS=[long]$f[4];pids=($f[5] | ConvertFrom-Json)}
        })
        $expected=if($case -in 'catalog','lite'){15}else{5}
        if($samples.Count -ne $expected -or !$exitEvent[2] -or $exitEvent[2] -ne $controller[2] -or ($lines -match '^error')){
            throw "Incomplete $name $lines"
        }
        [pscustomobject]@{
            run=$i
            invalidAttempts=$invalid
            controllerMs=[int]$controller[1]
            navigationMs=[int]$navigation[1]
            success=($navigation[2] -eq 'true')
            http=[int]$navigation[3]
            webError=[int]$navigation[4]
            privateWS=Get-CoreMedian $samples.privateWS
            privateBytes=Get-CoreMedian $samples.privateBytes
            sumWS=Get-CoreMedian $samples.sumWS
            browserPid=[int]$controller[2]
            browserExitMs=[int]$exitEvent[1]
            samples=$samples
        }
    }
    $valid=@($series | Where-Object {$_.success -and ($case -eq 'blank' -or ($_.http -ge 200 -and $_.http -lt 400))})
    $median=$null
    if($valid.Count -eq $Runs -and $Runs -ge 3){
        $median=[ordered]@{}
        foreach($key in 'controllerMs','navigationMs','privateWS','privateBytes','sumWS'){
            $median[$key]=Get-CoreMedian $valid.$key
        }
    }
    $summary=if($median){ConvertTo-Json $median -Compress}else{'No aggregate'}
    Write-Host "$case $($valid.Count)/$Runs $summary"
    [pscustomobject]@{name=$case;valid=$valid.Count;median=$median;runs=@($series)}
}
New-Item -ItemType Directory -Force -Path (Split-Path -Parent ([IO.Path]::GetFullPath($Report))) | Out-Null
[ordered]@{
    date=[DateTimeOffset]::Now.ToString('o')
    os=[Environment]::OSVersion.VersionString
    exeBytes=$exe.Length
    compactRequested=[bool]$Compact
    sha256=(Get-FileHash $exe.FullName).Hash
    scenarios=@($results)
} | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $Report -Encoding utf8
if(@($results | Where-Object {$_.valid -ne $Runs}).Count){throw "Navigation failed. See $Report"}
