# Reproduce the Windows receiver-set shutdown fix in an isolated directory.
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$cache=if($env:CARGO_HOME){$env:CARGO_HOME}else{"$HOME/.cargo"}
$archive=Get-Item "$cache/registry/cache/index.crates.io-*/ipc-channel-0.23.2.crate" | Select-Object -First 1
if((Get-FileHash $archive.FullName).Hash -ne '65bc10d8e621bb8225c07c04b8e650c4a1b35fff5de8f5ede8facc6c795e5fcc'){throw 'Unexpected IPC crate'}
$dir="$PSScriptRoot/target"
New-Item -ItemType Directory -Path $dir -Force|Out-Null
tar -xf $archive.FullName -C $dir
$file="$dir/ipc-channel-0.23.2/src/platform/windows/mod.rs"
$text=[IO.File]::ReadAllText($file)
$anchor='                assert!(error.code() == ERROR_NOT_FOUND.to_hresult());'
if($text.Split([string[]]@($anchor),[StringSplitOptions]::None).Count -ne 2){throw 'Unexpected IPC cancellation path'}
$change=@'
                // An IOCP completion can be queued after the read has finished.
                // Keep both the reader and OVERLAPPED alive until the receiver
                // set drains that packet. Standalone reads have no IOCP packet.
                if self.entry_id.is_some() {
                    return;
                }
'@
[IO.File]::WriteAllText($file,$text.Replace($anchor,$anchor+[Environment]::NewLine+$change))
Add-Content "$dir/ipc-channel-0.23.2/src/platform/test.rs" @'

#[cfg(windows)]
#[test]
fn receiver_set_drop_mixed_completions() {
    for _ in 0..100 {
        let mut set = OsIpcReceiverSet::new().unwrap();
        let (open, a) = platform::channel().unwrap();
        let (closing, b) = platform::channel().unwrap();
        let (sending, c) = platform::channel().unwrap();
        set.add(a).unwrap();
        set.add(b).unwrap();
        set.add(c).unwrap();
        sending.send(b"ready", vec![], vec![]).unwrap();
        drop(closing);
        drop(set);
        drop((open, sending));
    }
}
'@
