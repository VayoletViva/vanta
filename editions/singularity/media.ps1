#requires -Version 7.0
param([string]$Sdk="$env:LOCALAPPDATA\VantaTools\gst",
      [switch]$CheckOnly,
      [switch]$Eos,
      [switch]$UsePackaged)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$bin=Join-Path $Sdk 'bin'
$pc=Join-Path $Sdk 'lib/pkgconfig'
if(!(Test-Path "$bin/pkg-config.exe") -or !(Test-Path "$pc/gstreamer-1.0.pc")){throw 'GStreamer MSVC x64 development SDK missing'}
$oldPath=$env:PATH
$oldPc=$env:PKG_CONFIG_PATH
$oldPkg=$env:PKG_CONFIG
Push-Location $PSScriptRoot
try{
    $env:PATH="$bin;$oldPath"
    $env:PKG_CONFIG_PATH=$pc
    $env:PKG_CONFIG="$bin/pkg-config.exe"
    & $env:PKG_CONFIG --modversion glib-2.0 gstreamer-1.0 gstreamer-play-1.0 gstreamer-webrtc-1.0
    foreach($plugin in 'opusdec','oggdemux','wavparse','audioconvert','playbin3','decodebin3','audioresample'){
        & "$bin/gst-inspect-1.0.exe" $plugin | Out-Null
    }
    if($CheckOnly){return}
    if($UsePackaged){
        $exe=if($Eos){Get-Item ../../dist/VANTA-SINGULARITY-EOS.exe}else{Get-Item ../../dist/VANTA-SINGULARITY-MEDIA.exe}
    }else{
        if($Eos){& "$PSScriptRoot/eos.ps1"}else{cargo build --locked --features media -j 3}
        $exe=Get-Item ./target/debug/vanta-singularity.exe
        & "$PSScriptRoot/stage-angle.ps1"
    }
    & $exe.FullName --codec-probe
    & $exe.FullName --decode-probe
    & $exe.FullName --opus-probe
    Get-FileHash $exe.FullName
}finally{
    $env:PATH=$oldPath
    $env:PKG_CONFIG_PATH=$oldPc
    $env:PKG_CONFIG=$oldPkg
    Pop-Location
}
