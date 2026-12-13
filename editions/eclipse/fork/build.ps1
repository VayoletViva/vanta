#requires -Version 7.0
param([Parameter(Mandatory)][string]$Source,
      [ValidateSet('control','eclipse')][string]$Edition='eclipse',
      [switch]$PrepareOnly)
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted'){throw 'Run the ECLIPSE Firefox workflow on GitHub Actions'}
$PSNativeCommandUseErrorActionPreference=$true
$revision='9ba5dcf09b66afa7b56cf787ff38427295ec7105'
if($Source -notmatch '^[a-zA-Z]:\\[a-zA-Z0-9_\\-]+$'){throw 'Use a short absolute ASCII path without spaces'}
if(Test-Path -LiteralPath $Source){throw 'Use a new empty path for each fresh checkout'}
git init -b "vanta/$Edition" $Source
git -C $Source config core.longpaths true
git -C $Source config core.autocrlf false
git -C $Source remote add origin https://github.com/mozilla-firefox/firefox.git
git -C $Source fetch --depth=1 origin $revision
git -C $Source checkout -B "vanta/$Edition" FETCH_HEAD
if((git -C $Source rev-parse HEAD) -ne $revision){throw 'Source mismatch'}
if($Edition -eq 'eclipse'){
    git -C $Source apply --check "$PSScriptRoot/eclipse.patch"
    git -C $Source apply "$PSScriptRoot/eclipse.patch"
    $brand=Join-Path $Source 'browser/branding/unofficial'
    foreach($file in 'configure.sh','locales/en-US/brand.ftl','locales/en-US/brand.properties'){
        $path=Join-Path $brand $file
        $original=[IO.File]::ReadAllText($path)
        $updated=if($file -eq 'configure.sh'){
            $original.Replace('MOZ_APP_DISPLAYNAME=Nightly','MOZ_APP_DISPLAYNAME="VANTA ECLIPSE"')
        }else{
            ($original -replace '(?m)(=\s*)Nightly$', '${1}VANTA ECLIPSE').Replace('-brand-product-name = Firefox','-brand-product-name = VANTA ECLIPSE')
        }
        if($updated -eq $original){throw "Unexpected branding in $file"}
        [IO.File]::WriteAllText($path,$updated)
    }
    Copy-Item -LiteralPath "$PSScriptRoot/../assets/vanta.ico" -Destination "$brand/firefox.ico" -Force
}
Copy-Item "$PSScriptRoot/mozconfig" "$Source/mozconfig"
if($PrepareOnly){return}
& "$PSScriptRoot/compile.ps1" -Source $Source -Step both
