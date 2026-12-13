#requires -Version 7.0
param([switch]$Private,[switch]$Preview)
# Exercise only the test window created below. Never send global keyboard input.
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window.ps1"
$testArg=if($Private){'--test-private'}else{'--test-window'}
$data=Join-Path $env:LOCALAPPDATA 'VANTA/TestShell'
function Get-VantaTestState {
    if(Test-Path $data){Get-ChildItem -LiteralPath $data -File | Get-FileHash | Select-Object -ExpandProperty Hash}
}
$before=(Get-VantaTestState) -join ','
$p=Start-Process -FilePath "$PSScriptRoot/../target/release/vanta.exe" -ArgumentList $testArg -PassThru
try{
    if(!$p.WaitForInputIdle(10000)){throw 'No window'}
    $p.Refresh()
    $window=$p.MainWindowHandle
    $edit=[VantaWindowTest]::GetDlgItem($window,1)
    if(!$edit){throw 'No address bar'}
    $scale=[VantaWindowTest]::GetDpiForWindow($window)/96
    $width=[int]([VantaWindowTest]::Width($window)/$scale)
    $size=[math]::Min(210,[math]::Floor(($width-152)/2))
    if($Preview){
        Start-Sleep -Milliseconds 500
        $bmp=[Drawing.Bitmap]::new([VantaWindowTest]::Width($window),[VantaWindowTest]::Height($window))
        $g=[Drawing.Graphics]::FromImage($bmp)
        $dc=$g.GetHdc()
        $ok=[VantaWindowTest]::PrintWindow($window,$dc,3)
        $g.ReleaseHdc($dc)
        $g.Dispose()
        if(!$ok){throw 'Failed to render window'}
        $bmp.Save("$PSScriptRoot/../reports/spectre.png",[Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
    }
    Open-VantaAddress 'example.com/#first'
    if(!$Private){
        $bookmarks=Join-Path $data 'bookmarks.tsv'
        $had=(Test-Path $bookmarks) -and (Select-String -LiteralPath $bookmarks -SimpleMatch -Quiet 'https://example.com/#first')
        Invoke-VantaClick ($width-180) 65
        Start-Sleep -Milliseconds 350
        if(!(Test-Path $bookmarks) -or (Select-String -LiteralPath $bookmarks -SimpleMatch -Quiet 'https://example.com/#first') -eq $had){throw 'Bookmark toggle failed'}
        Invoke-VantaClick ($width-180) 65
        Start-Sleep -Milliseconds 250
        Write-Output 'PASS bookmark toggle'
    }
    Invoke-VantaClick ($width-22) 22
    Wait-VantaAddress ''
    Open-VantaAddress 'example.com/#second'
    Invoke-VantaClick 100 22
    Wait-VantaAddress 'https://example.com/#first'
    Invoke-VantaClick (100+$size) 22
    Wait-VantaAddress 'https://example.com/#second'
    Invoke-VantaClick (64+2*$size-14) 22
    Wait-VantaAddress 'https://example.com/#first'
    Invoke-VantaClick (64+210-14) 22
    Wait-VantaAddress ''
    Open-VantaAddress 'example.com/#reopened'
    $null=[VantaWindowTest]::SendMessage($edit,12,0,'rust programming language')
    $null=[VantaWindowTest]::PostMessage($edit,256,13,0)
    Wait-VantaAddress 'https://duckduckgo.com/?q=rust%20programming%20language'
    Write-Output 'PASS DuckDuckGo address bar search'
    Write-Output 'PASS address entry, two tabs, switching, close last, reopen'
} finally {
    if(!$p.HasExited){$null=$p.CloseMainWindow();if(!$p.WaitForExit(5000)){throw 'Failed to close'}}
    $p.Dispose()
}
if($Private){
    if(((Get-VantaTestState) -join ',') -ne $before){throw 'InPrivate changed shell files'}
    Write-Output 'PASS InPrivate shell storage isolation'
}else{
    if(!(Select-String -LiteralPath "$data/history.tsv" -SimpleMatch -Quiet 'https://example.com/')){throw 'History missing'}
    if(!(Select-String -LiteralPath "$data/session.tsv" -SimpleMatch -Quiet 'https://duckduckgo.com/')){throw 'Session missing'}
    Write-Output 'PASS history and session'
}

