param([Parameter(Mandatory)][string]$Png,
      [ValidateSet('blackout','eclipse','singularity')][string]$Edition='blackout')
$ErrorActionPreference='Stop'
$source=[Drawing.Bitmap]::new((Resolve-Path -LiteralPath $Png).Path)
if($source.Width -ne $source.Height){throw 'Expected square artwork'}
$sizes=16,20,24,32,40,48,64,96,128,256
$stream=[IO.MemoryStream]::new()
$writer=[IO.BinaryWriter]::new($stream)
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$sizes.Count)
$offset=6+16*$sizes.Count
$frames=[Collections.Generic.List[byte[]]]::new()
foreach($size in $sizes){
    $bitmap=[Drawing.Bitmap]::new($size,$size)
    $g=[Drawing.Graphics]::FromImage($bitmap)
    $g.InterpolationMode='HighQualityBicubic'
    $g.PixelOffsetMode='HighQuality'
    $g.DrawImage($source,0,0,$size,$size)
    $g.Dispose()
    $frame=[IO.MemoryStream]::new()
    if($size -eq 256){
        $bitmap.Save($frame,[Drawing.Imaging.ImageFormat]::Png)
    }else{
        # 32-bit BGRA DIB, bottom-up, followed by a DWORD-aligned AND mask.
        $dib=[IO.BinaryWriter]::new($frame)
        $dib.Write([int]40)
        $dib.Write([int]$size)
        $dib.Write([int]($size*2))
        $dib.Write([uint16]1)
        $dib.Write([uint16]32)
        $dib.Write([byte[]]::new(24))
        for($y=$size-1;$y -ge 0;$y--){
            for($x=0;$x -lt $size;$x++){
                $dib.Write([int]$bitmap.GetPixel($x,$y).ToArgb())
            }
        }
        $dib.Write([byte[]]::new([int]([math]::Ceiling($size/32)*4*$size)))
        $dib.Flush()
    }
    $bitmap.Dispose()
    $frames.Add($frame.ToArray())
    $writer.Write([byte]($size%256))
    $writer.Write([byte]($size%256))
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]$frame.Length)
    $writer.Write([uint32]$offset)
    $offset+=$frame.Length
    $frame.Dispose()
}
foreach($bytes in $frames){$writer.Write($bytes)}
$dir=$PSScriptRoot
if($Edition -ne 'blackout'){
    $dir=Join-Path $PSScriptRoot "../editions/$Edition/assets"
    [IO.Directory]::CreateDirectory($dir)|Out-Null
    $image='data:image/png;base64,'+[Convert]::ToBase64String($frames[-1])
    [IO.File]::WriteAllText("$dir/logo.uri",$image)
    $name=$Edition.ToUpperInvariant()
    $rc=(Get-Content "$PSScriptRoot/vanta.rc" -Raw).Replace('VANTA Browser',"VANTA $name Probe").Replace('VANTA.exe',"VANTA-$name.exe")
    [IO.File]::WriteAllText("$dir/vanta.rc",$rc)
}
[IO.File]::WriteAllBytes("$dir/vanta.ico",$stream.ToArray())
$source.Dispose()
$writer.Dispose()
