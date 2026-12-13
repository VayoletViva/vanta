#requires -Version 7.0
param([Parameter(Mandatory)][string]$Archive)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
if($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted'){throw 'GitHub hosted runners only'}
$root=Join-Path $env:RUNNER_TEMP 'VANTA-ECLIPSE'
New-Item -ItemType Directory -Path $root | Out-Null
[IO.Compression.ZipFile]::ExtractToDirectory($Archive,$root)
Rename-Item -LiteralPath "$root/firefox" -NewName runtime
$runtime=Join-Path $root 'runtime'
foreach($file in 'firefox.exe','xul.dll','omni.ja','application.ini'){
    if(!(Test-Path -LiteralPath "$runtime/$file" -PathType Leaf)){throw "Missing $file"}
}
cargo build --locked --release --manifest-path editions/eclipse/Cargo.toml
$launcher=Join-Path $root 'VANTA-ECLIPSE.exe'
Copy-Item editions/eclipse/target/release/vanta-eclipse.exe $launcher
$info=[Diagnostics.ProcessStartInfo]::new($launcher)
$info.UseShellExecute=$false
$info.Environment['LOCALAPPDATA']=Join-Path $env:RUNNER_TEMP 'EclipseSmoke'
$info.Environment['VANTA_FIREFOX']='C:\missing\firefox.exe'
$p=[Diagnostics.Process]::Start($info)
try{
    $deadline=[datetime]::UtcNow.AddSeconds(100)
    do{
        if($p.HasExited){throw 'Launcher exited before first window'}
        Start-Sleep -Milliseconds 500
        $window=Get-Process -Name firefox -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -eq "$runtime\firefox.exe" -and $_.MainWindowTitle -like '*VANTA ECLIPSE*' } |
            Select-Object -First 1
    }until($window -or [datetime]::UtcNow -gt $deadline)
    if(!$window){throw 'No ECLIPSE window from bundled runtime'}
    if(!$window.CloseMainWindow() -or !$p.WaitForExit(30000) -or $p.ExitCode -ne 0){throw 'ECLIPSE shutdown failed'}
}finally{
    $p.Dispose()
}
# Package pristine files only, excluding any runtime-generated caches.
$out=Join-Path $PWD 'output/VANTA-ECLIPSE-win64.zip'
$clean=Join-Path $env:RUNNER_TEMP 'EclipsePackage'
[IO.Compression.ZipFile]::ExtractToDirectory($Archive,$clean)
Rename-Item -LiteralPath "$clean/firefox" -NewName runtime
Copy-Item -LiteralPath $launcher -Destination $clean
New-Item -ItemType Directory -Path "$clean/runtime/distribution" -Force | Out-Null
Copy-Item -LiteralPath "$PSScriptRoot/../theme/policies.json" -Destination "$clean/runtime/distribution/"
[IO.Compression.ZipFile]::CreateFromDirectory($clean,$out)
