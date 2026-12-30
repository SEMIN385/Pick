$ErrorActionPreference='Stop'
Push-Location "$PSScriptRoot/.."
try{
 node scripts/audit.mjs
 if($LASTEXITCODE){throw 'Source audit failed'}
}finally{Pop-Location}
