#requires -Version 7.0
# Build upstream cefsimple from a trusted, unpacked Windows x64 Standard distribution.
param([Parameter(Mandatory)][string]$CefRoot)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $CefRoot).Path
$build = Join-Path $root 'build-vanta'
if (!(Test-Path "$root/tests/cefsimple/CMakeLists.txt")) { throw 'CEF Standard distribution required' }
cmake -S $root -B $build -A x64 -DUSE_SANDBOX=ON
if ($LASTEXITCODE) { throw 'CEF configuration failed' }
if (!(Select-String -LiteralPath "$build/CMakeCache.txt" -Pattern '^USE_SANDBOX:BOOL=ON$' -Quiet)) {
    throw 'Sandbox option not confirmed'
}
cmake --build $build --config Release --target cefsimple
if ($LASTEXITCODE) { throw 'CEF build failed' }
$matchesFound = @(Get-ChildItem -LiteralPath $build -Recurse -Filter cefsimple.exe -File |
    Where-Object { $_.Directory.Name -eq 'Release' })
if ($matchesFound.Count -ne 1) { throw 'Expected one Release build of cefsimple.exe' }
$exe = $matchesFound[0]
$profile = Join-Path $build ('profile-' + [guid]::NewGuid().ToString('N'))
$process = Start-Process -FilePath $exe.FullName -WorkingDirectory $exe.DirectoryName -ArgumentList @(
    '--url=about:blank', ('--user-data-dir="' + $profile + '"')
) -PassThru
$process.WaitForExit()
if ($process.ExitCode) { throw "CEF exit code $($process.ExitCode)" }
