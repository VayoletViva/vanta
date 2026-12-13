#requires -Version 7.0
# Run after tabs.ps1, using only the session it generated.
$ErrorActionPreference='Stop'
$lines=@(Get-Content -LiteralPath "$env:LOCALAPPDATA/VANTA/TestShell/session.tsv")
if($lines.Count -ne 1 -or $lines[0] -notmatch '^https://duckduckgo\.com/\?q=rust%20programming%20language\t'){
    throw 'Expected the single test query saved by bench/tabs.ps1'
}
. "$PSScriptRoot/session-window.ps1"
$p=Start-Process -FilePath "$PSScriptRoot/../dist/VANTA.exe" -ArgumentList '--test-window' -PassThru
try{
    if(!$p.WaitForInputIdle(10000)){throw 'No shell'}
    $p.Refresh()
    $h=$p.MainWindowHandle
    if(!$h){throw 'No window'}
    [SpectreTest]::ClickRestore($h)
    for($i=0;$i -lt 50;$i++){
        Start-Sleep -Milliseconds 100
        $dialog=[SpectreTest]::GetLastActivePopup($h)
        if($dialog -and $dialog -ne $h){break}
    }
    [uint32]$ownerId=0
    $null=[SpectreTest]::GetWindowThreadProcessId($dialog,[ref]$ownerId)
    $yes=[SpectreTest]::GetDlgItem($dialog,6)
    if($ownerId -ne $p.Id -or $dialog -eq $h -or !$yes){throw 'No test session confirmation'}
    $null=[SpectreTest]::PostMessage($yes,245,0,0)
    for($i=0;$i -lt 100;$i++){
        Start-Sleep -Milliseconds 100
        if([SpectreTest]::Address($h) -eq ($lines[0] -split "\t")[0]){
            Write-Output 'PASS restore last test session'
            return
        }
    }
    throw 'Session did not restore'
}finally{
    if(!$p.HasExited){$null=$p.CloseMainWindow();$null=$p.WaitForExit(5000)}
    $p.Dispose()
}
