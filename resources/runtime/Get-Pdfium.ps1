# Official source instructions https://pdfium.googlesource.com/pdfium/+/main/README.md
# Prebuilt archive https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium/8244
param([string]$BuiltDll,[switch]$Source,[switch]$Prebuilt,[string]$Destination=$PSScriptRoot)
$ErrorActionPreference='Stop'
$dir=(New-Item -ItemType Directory -Force -Path $Destination).FullName
if ($Source) {
  git clone --depth 1 --branch chromium/8244 https://pdfium.googlesource.com/pdfium.git "$dir\pdfium-source"
  if ($LASTEXITCODE) {throw "Source checkout failed"}
  return
}
if ((Test-Path "$dir\pdfium.dll") -or (Test-Path "$dir\SHA256SUMS.txt")) {throw 'Choose an empty destination'}
if ($Prebuilt) {
  $archive=Join-Path $dir 'pdfium-win-x64.tgz'
  Invoke-WebRequest 'https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/8244/pdfium-win-x64.tgz' -OutFile $archive
  if ((Get-FileHash $archive).Hash -ne '10b05c6add7e0cdc5d675321b794215356c3ec48bff410c673d62a83538b798b'){throw 'Archive hash mismatch'}
  $unpack=(New-Item -ItemType Directory "$dir\chromium-8244").FullName
  tar -xzf $archive -C $unpack
  if ($LASTEXITCODE) {throw 'Extraction failed'}
  $BuiltDll="$unpack\bin\pdfium.dll"
}
if (!$BuiltDll) {throw 'Use -Source to fetch official sources, -BuiltDll PATH for your own reviewed build or -Prebuilt for the pinned third-party x64 binary'}
Copy-Item -LiteralPath $BuiltDll -Destination "$dir\pdfium.dll"
$hash=(Get-FileHash "$dir\pdfium.dll" -Algorithm SHA256).Hash.ToLowerInvariant()
Set-Content "$dir\SHA256SUMS.txt" "$hash  pdfium.dll" -Encoding ascii
Write-Output $hash
