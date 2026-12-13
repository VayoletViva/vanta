#requires -Version 7.0
param([Parameter(Mandatory)][string]$App,[switch]$Blackout)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window.ps1"
$exe=Get-Item $App
$info=[Diagnostics.ProcessStartInfo]::new($exe.FullName)
$info.UseShellExecute=$false
$info.Environment['LOCALAPPDATA']=Join-Path $env:RUNNER_TEMP "design-$([guid]::NewGuid())"
$p=[Diagnostics.Process]::Start($info)
$browser=$null
try{
    if(!$Blackout){$engine=(Get-Item (Join-Path $exe.DirectoryName 'runtime/firefox.exe')).FullName}
    for($attempt=0;$attempt -lt 80;$attempt++){
        Start-Sleep -Milliseconds 500
        $p.Refresh()
        if($p.HasExited){throw 'Early exit'}
        $browser=if($Blackout){$p}else{
            Get-Process -Name firefox -ErrorAction SilentlyContinue |
                Where-Object {$_.Path -eq $engine -and $_.MainWindowTitle -like '*VANTA ECLIPSE*'} | Select-Object -First 1
        }
        if($browser.MainWindowHandle){break}
    }
    if(!$browser.MainWindowHandle){throw 'No window'}
    Start-Sleep -Seconds 7
    $handle=$browser.MainWindowHandle
    $bmp=[Drawing.Bitmap]::new([VantaWindowTest]::Width($handle),[VantaWindowTest]::Height($handle))
    $g=[Drawing.Graphics]::FromImage($bmp)
    $dc=$g.GetHdc()
    try{$ok=[VantaWindowTest]::PrintWindow($handle,$dc,3)}finally{$g.ReleaseHdc($dc);$g.Dispose()}
    if(!$ok){throw 'PrintWindow failed'}
    $name=if($Blackout){'BLACKOUT'}else{'ECLIPSE'}
    $bmp.Save("$PWD/$name.png",[Drawing.Imaging.ImageFormat]::Png)
    $blue=0;$nav=0;$dark=0;$n=0;$purple=0
    for($y=3;$y -lt $bmp.Height;$y+=5){
        for($x=3;$x -lt $bmp.Width;$x+=5){
            $c=$bmp.GetPixel($x,$y)
            $n++
            if($c.B -gt $c.R+8 -and $c.B -lt 110 -and $c.G -gt $c.R){$blue++}
            if($y -lt 100 -and $c.R -eq 16 -and $c.G -eq 25 -and $c.B -eq 42){$nav++}
            if($c.R -lt 45 -and $c.B -lt 110){$dark++}
            if($c.B -gt 180 -and $c.B -gt $c.G+60 -and $c.R -gt $c.G){$purple++}
        }
    }
    Write-Host "::notice::$name $($bmp.Width)x$($bmp.Height) dark $dark blue $blue nav $nav purple $purple total $n"
    if($dark -lt $n*0.4 -or ($Blackout -and $purple -lt 3) -or (!$Blackout -and $blue -lt $n*0.3)){throw "Unexpected $name colors"}
}finally{
    if($bmp){$bmp.Dispose()}
    if($browser -and !$browser.HasExited){$null=$browser.CloseMainWindow()}
    if(!$p.WaitForExit(20000)){throw 'Application still running'}
    $p.Dispose()
}
