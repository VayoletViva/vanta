# Stage only ANGLE DLLs produced by the pinned mozangle build.
$ErrorActionPreference='Stop'
$target=Join-Path $PSScriptRoot 'target/debug'
$pair=Get-Item "$target/build/mozangle-*/out/libEGL.dll" |
    Where-Object {Test-Path -LiteralPath (Join-Path $_.DirectoryName 'libGLESv2.dll')} |
    Sort-Object LastWriteTimeUtc -Descending | Select-Object -First 1
if(!$pair){throw 'Missing matched libEGL.dll and libGLESv2.dll from mozangle'}
foreach($file in 'libEGL.dll','libGLESv2.dll'){
    Copy-Item -LiteralPath (Join-Path $pair.DirectoryName $file) -Destination $target -Force
    Get-FileHash -LiteralPath (Join-Path $target $file)
}
