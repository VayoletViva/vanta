#requires -Version 7.0
param([string]$Binary="$PSScriptRoot/target/release/vanta.exe",
      [string]$Destination="$PSScriptRoot/dist/preview")
$ErrorActionPreference='Stop'
$exe=Get-Item -LiteralPath $Binary
if($exe.Length -ge 5000000 -or $exe.VersionInfo.ProductName -ne 'VANTA'){throw 'Invalid BLACKOUT build'}
$sha=(Get-FileHash $exe.FullName).Hash
$base="VANTA-BLACKOUT-$($exe.VersionInfo.ProductVersion)-preview-x64-$($sha.Substring(0,8))"
$folder=Join-Path $Destination $base
New-Item -ItemType Directory -Force -Path $folder|Out-Null
$file=Join-Path $folder 'VANTA.exe'
$note=Join-Path $folder 'README.txt'
Copy-Item -LiteralPath $exe.FullName -Destination $file
Copy-Item -LiteralPath "$PSScriptRoot/PREVIEW.txt" -Destination $note
if((Get-FileHash $file).Hash -ne $sha){throw 'EXE mismatch'}
$zip="$folder.zip"
Compress-Archive -LiteralPath $file,$note -DestinationPath $zip -Force
$archive=[IO.Compression.ZipFile]::OpenRead((Get-Item $zip).FullName)
try {
    $stream=$archive.GetEntry('VANTA.exe').Open()
    try {
        if((Get-FileHash -InputStream $stream).Hash -ne $sha){throw 'Archive mismatch'}
    }finally{$stream.Dispose()}
}finally{$archive.Dispose()}
"$((Get-FileHash $zip).Hash)  $base.zip","$sha  $base/VANTA.exe"|Set-Content "$folder.sha256" -Encoding ascii
Get-Item $zip,"$folder.sha256"|Select-Object FullName,Length
