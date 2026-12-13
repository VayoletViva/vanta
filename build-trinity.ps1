#requires -Version 7.0
param([ValidateSet('all','blackout','eclipse','singularity')][string]$Edition='all',
      [string]$Destination="$PSScriptRoot/dist")
$ErrorActionPreference='Stop'
if([System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne 'X64' -or !$IsWindows){
    throw 'Requires Windows x64'
}
Push-Location $PSScriptRoot
try{
    $hostLine=rustc -vV | Where-Object {$_ -like 'host:*'}
    if($hostLine -ne 'host: x86_64-pc-windows-msvc'){throw 'Use the x86_64-pc-windows-msvc toolchain'}
    New-Item -ItemType Directory -Force $Destination|Out-Null
    foreach($name in 'blackout','eclipse','singularity'){
        if($Edition -notin 'all',$name){continue}
        $manifest=if($name -eq 'blackout'){'Cargo.toml'}else{"editions/$name/Cargo.toml"}
        [string[]]$options=if($name -eq 'singularity'){'-j','3'}else{'--release'}
        $log=cargo build --locked --manifest-path $manifest --message-format=json-render-diagnostics @options
        if($LASTEXITCODE){throw "Build failed for $name"}
        $files=@($log|ForEach-Object {$_|ConvertFrom-Json} | Where-Object {
            $_.reason -eq 'compiler-artifact' -and $_.executable -and $_.target.kind -contains 'bin'
        })
        if($files.Count -ne 1){throw "Expected one binary for $name"}
        $out=Join-Path $Destination "VANTA-$($name.ToUpperInvariant()).exe"
        Copy-Item -LiteralPath $files[0].executable -Destination $out
        if($name -eq 'blackout'){Copy-Item -LiteralPath $out -Destination (Join-Path $Destination 'VANTA.exe')}
        Get-FileHash -LiteralPath $out
    }
}finally{Pop-Location}
