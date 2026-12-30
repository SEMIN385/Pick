#requires -Version 7.4
param([Parameter(Mandatory)][ValidatePattern('^v\d+\.\d+\.\d+$')][string]$Tag)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
Set-Location "$PSScriptRoot/.."
$version=(Get-Content apps/peek-viewer/src-tauri/tauri.conf.json -Raw|ConvertFrom-Json).version
if($Tag -cne "v$version"){throw 'Release tag and product version differ'}
./scripts/audit-oss.ps1
$stage=(New-Item -ItemType Directory -Path "sandbox/portable-$([guid]::NewGuid())").FullName
$runtime="$stage/resources/runtime"
New-Item -ItemType Directory "$stage/resources/shell",$runtime,"$stage/docs/media" | Out-Null
foreach($file in 'Pick.exe','peek-daemon.exe','peek-fast2d.exe','peek-viewer.exe','peek_pixels.dll'){
 Copy-Item "target/release/$file" $stage
}
Copy-Item target/release/Pick.exe "$stage/QuickLook.exe"
Copy-Item target/release/peek_thumb.dll "$stage/resources/shell/peek-thumb.dll"
node scripts/verify-icons.mjs $stage
foreach($file in (Get-ChildItem $stage -File -Recurse)){
 $bytes=[IO.File]::ReadAllBytes($file.FullName)
 foreach($enc in [Text.Encoding]::UTF8,[Text.Encoding]::Unicode){
  $s=$enc.GetString($bytes)
  if($s.Contains("$env:USERPROFILE",[StringComparison]::OrdinalIgnoreCase) -or $s.Contains("$PWD") -or $s -match '(?i)[A-Z]:[\\/]Users[\\/]'){throw "Build path in $file"}
 }
}
foreach($line in Get-Content resources/runtime/SHA256SUMS.txt){
 $hash,$file=$line -split '  '
 if($file -notmatch '^[a-zA-Z0-9.-]+$'){throw 'Invalid runtime entry'}
 Copy-Item "resources/runtime/$file" $runtime
 if((Get-FileHash "$runtime/$file").Hash -ne $hash){throw "Runtime mismatch $file"}
}
Copy-Item apps/peek-viewer/runtime.mjs "$runtime/occt-modification.txt"
Copy-Item resources/runtime/licenses $runtime -Recurse
Copy-Item resources/runtime/NOTICE.txt,resources/runtime/LICENSE,resources/runtime/license.*.txt,resources/runtime/SHA256SUMS.txt,resources/runtime/VERSION $runtime
./scripts/smoke.ps1 -Portable $stage
Copy-Item README.md,README_CN.md,LICENSE,THIRD_PARTY_LICENSES.md,CONTRIBUTING.md,SECURITY.md,send_to.example.json $stage
Copy-Item docs/media/*.png,docs/media/*.gif "$stage/docs/media"
$manifest=foreach($f in (Get-ChildItem $stage -File -Recurse|Sort-Object FullName)){
 $name=[IO.Path]::GetRelativePath($stage,$f.FullName).Replace('\','/')
 "$((Get-FileHash $f.FullName).Hash.ToLowerInvariant())  $name"
}
$manifest|Set-Content "$stage/SHA256SUMS.txt" -Encoding ascii
New-Item -Force -ItemType Directory dist | Out-Null
$zip="Pick-$Tag-windows-x64.zip"
$temp="$stage.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$temp)
$reader=[IO.Compression.ZipFile]::OpenRead($temp)
try{
 if($reader.Entries.Count -ne ($manifest.Count+1)){throw 'Wrong entry count'}
 foreach($entry in $reader.Entries){
  if($entry.FullName -match '(^|/)(send_to\.json|language\.json|cache/|sandbox/)'){throw 'Private archive data'}
  $stream=$entry.Open()
  try{
   if((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash "$stage/$($entry.FullName)").Hash){throw "ZIP mismatch $entry"}
  }finally{$stream.Dispose()}
 }
}finally{$reader.Dispose()}
Copy-Item $temp "dist/$zip" -Force
"$((Get-FileHash "dist/$zip").Hash.ToLowerInvariant())  $zip" | Set-Content dist/SHA256SUMS.txt -Encoding ascii
Get-Content dist/SHA256SUMS.txt
