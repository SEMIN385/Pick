#requires -Version 7.4
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$prior=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location "$PSScriptRoot/.."
try{
 $flags=@()
 if($prior){$flags+=$prior}
 $flags+="--remap-path-prefix=$PWD=/pick"
 if($env:CARGO_HOME){$flags+="--remap-path-prefix=$env:CARGO_HOME=/cargo"}
 $flags+="--remap-path-prefix=$env:USERPROFILE=/builder"
 $env:CARGO_ENCODED_RUSTFLAGS=$flags -join [char]31
 cargo build --locked --release --workspace
}finally{
 $env:CARGO_ENCODED_RUSTFLAGS=$prior
 Pop-Location
}
