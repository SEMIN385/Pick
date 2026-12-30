$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/.."
Add-Type -AssemblyName PresentationCore
$source=[IO.File]::ReadAllBytes("$PWD/docs/media/Pick.png")
$sizes=16,20,24,28,32,36,40,48,60,64,72,80,96,128,256
$ico=[IO.MemoryStream]::new()
$writer=[IO.BinaryWriter]::new($ico)
$writer.Write([byte[]](0,0,1,0,$sizes.Count,0))
$offset=6+16*$sizes.Count
$images=foreach($n in $sizes){
 $decoder=[Windows.Media.Imaging.BitmapImage]::new()
 $decoder.BeginInit()
 $decoder.StreamSource=[IO.MemoryStream]::new($source)
 $decoder.DecodePixelWidth=$n
 $decoder.CacheOption='OnLoad'
 $decoder.EndInit()
 $encoder=[Windows.Media.Imaging.PngBitmapEncoder]::new()
 $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($decoder))
 $buf=[IO.MemoryStream]::new()
 $encoder.Save($buf)
 $writer.Write([byte[]](($n%256),($n%256),0,0,1,0,32,0))
 $writer.Write([int]$buf.Length)
 $writer.Write([int]$offset)
 $offset+=$buf.Length
 if($n -eq 64){[IO.File]::WriteAllBytes("$PWD/apps/peek-viewer/public/favicon.png",$buf.ToArray())}
 ,$buf.ToArray()
}
foreach($bytes in $images){$writer.Write([byte[]]$bytes)}
[IO.File]::WriteAllBytes("$PWD/apps/peek-viewer/src-tauri/icons/icon.ico",$ico.ToArray())
$writer.Dispose()
