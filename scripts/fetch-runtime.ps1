#requires -Version 7.0
param([switch]$CleanFetch)
$ErrorActionPreference='Stop'
$root=(Resolve-Path "$PSScriptRoot/..").Path
$dest="$root/resources/runtime"
$work=New-Item -ItemType Directory -Path "$root/sandbox/runtime-$([guid]::NewGuid())"
$old=$env:PICK_RUNTIME
Push-Location "$root/apps/peek-viewer"
try{
 $pins=@{}
 foreach($line in (Get-Content "$dest/SHA256SUMS.txt")){
  if($line -notmatch '^([a-f0-9]{64})  ([a-z0-9.-]+)$'){throw 'Invalid manifest'}
  $pins[$Matches[2]]=$Matches[1]
 }
 function Assert-PickHash($dir,$file){
  if((Get-FileHash -LiteralPath "$dir/$file").Hash -ne $pins[$file]){throw "SHA256 mismatch: $file"}
 }
 foreach($name in 'pdfium.dll','occt-import-js.js','occt-import-js.wasm','scene.js','cad-worker.js'){
  if(!$pins.ContainsKey($name)){throw "Missing pin: $name"}
 }
 if(!$CleanFetch -and (Test-Path "$dest/pdfium.dll")){
  Assert-PickHash $dest pdfium.dll
  Copy-Item "$dest/pdfium.dll" $work
 }else{
  & "$dest/Get-Pdfium.ps1" -Prebuilt -Destination "$work/pdf"
  Copy-Item "$work/pdf/pdfium.dll" $work
 }
 Assert-PickHash $work pdfium.dll
 pnpm install --frozen-lockfile --ignore-scripts
 if($LASTEXITCODE){throw 'Frozen install failed'}
 $env:PICK_RUNTIME=$work.FullName
 node runtime.mjs
 if($LASTEXITCODE){throw 'Runtime build failed'}
 foreach($name in $pins.Keys){Assert-PickHash $work $name}
 foreach($name in $pins.Keys){Copy-Item "$work/$name" $dest -Force; Assert-PickHash $dest $name}
 Write-Host "Verified $($pins.Count) runtime files"
}finally{
 Pop-Location
 $env:PICK_RUNTIME=$old
}
