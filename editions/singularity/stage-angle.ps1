# Inspect compiled outputs only. Both DLLs must come from the same build directory.
$ErrorActionPreference='Stop'
$target=(Resolve-Path "$PSScriptRoot/target/debug").Path
$root=(Resolve-Path "$PSScriptRoot/target").Path
$files=@(Get-ChildItem -LiteralPath $root -File -Recurse -Filter 'lib*' |
    Where-Object { $_.Name -match '^lib(EGL|GLESv2)(\..*)?$' })
$files | ForEach-Object {Write-Host "::notice::ANGLE output $($_.FullName) $($_.Length)"}
function Test-AngleDll([IO.FileInfo]$file){
    if(!$file -or $file.Length -lt 256){return $false}
    $reader=[IO.BinaryReader]::new($file.OpenRead())
    try{
        if($reader.ReadUInt16() -ne 0x5A4D){return $false}
        $reader.BaseStream.Position=60
        $offset=$reader.ReadUInt32()
        if($offset+24 -gt $file.Length){return $false}
        $reader.BaseStream.Position=$offset
        if($reader.ReadUInt32() -ne 0x4550 -or $reader.ReadUInt16() -ne 0x8664){return $false}
        $reader.BaseStream.Position=$offset+22
        return ($reader.ReadUInt16() -band 0x2000) -ne 0
    }finally{$reader.Dispose()}
}
$pair=$files | Where-Object { Test-AngleDll $_ } | Group-Object DirectoryName |
    Where-Object { $_.Count -eq 2 -and ($_.Group.Name -match '^libEGL\b') -and ($_.Group.Name -match '^libGLESv2\b') } |
    Sort-Object { $_.Group[0].LastWriteTimeUtc } -Descending | Select-Object -First 1
if(!$pair){throw 'Missing matched ANGLE x64 DLLs in Cargo outputs'}
foreach($file in $pair.Group){
    $dest=Join-Path $target (($file.Name -split '\.')[0]+'.dll')
    if($file.FullName -ne $dest){Copy-Item -LiteralPath $file.FullName -Destination $dest -Force}
    Get-FileHash -LiteralPath $dest
}
