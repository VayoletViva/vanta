# Build from a checksum-pinned archive in a separate Cargo project.
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
& "$PSScriptRoot/prepare-ipc.ps1"
$cache=if($env:CARGO_HOME){$env:CARGO_HOME}else{"$HOME/.cargo"}
$archive=Get-Item "$cache/registry/cache/index.crates.io-*/servo-script-0.9.0.crate" | Select-Object -First 1
if((Get-FileHash $archive.FullName).Hash -ne '3fc8f877264cb7ff9371003223bbca36fee826d06a0c5937c930af57f3c95208'){throw 'Unexpected servo-script archive'}
$dir="$PSScriptRoot/target/eos"
New-Item -ItemType Directory -Path $dir -Force|Out-Null
tar -xf $archive.FullName -C $dir
$file="$dir/servo-script-0.9.0/dom/html/embedded_content/htmlmediaelement.rs"
$text=[IO.File]::ReadAllText($file)
$anchor='    fn end_of_playback_in_forwards_direction(&self, cx: &mut JSContext) {'
if($text.Split([string[]]@($anchor),[StringSplitOptions]::None).Count -ne 2){throw 'Missing EOS handler'}
$change=@'
        // A formerly unbounded stream reached forward EOS. Use the last reported
        // media position, never wall time or a fixture-specific constant.
        let end = self.current_playback_position.get();
        if self.duration.get() == f64::INFINITY && end > 0.0 {
            if let Ok(duration) = Duration::try_from_secs_f64(end) {
                self.playback_duration_changed(Some(duration));
            }
        }
'@
[IO.File]::WriteAllText($file,$text.Replace($anchor,$anchor+[Environment]::NewLine+$change))
foreach($item in 'src','assets','Cargo.toml','Cargo.lock'){
    if(Test-Path "$PSScriptRoot/$item"){Copy-Item -LiteralPath "$PSScriptRoot/$item" -Destination $dir -Recurse -Force}
}
Copy-Item -LiteralPath "$PSScriptRoot/../../build.rs" -Destination "$dir/build.rs" -Force
Add-Content "$dir/Cargo.toml" @'

[patch.crates-io]
ipc-channel = { path = "../ipc-channel-0.23.2" }
servo-script = { path = "servo-script-0.9.0" }
'@
cargo build --offline --manifest-path "$dir/Cargo.toml" --target-dir "$PSScriptRoot/target" --features media -j 2
