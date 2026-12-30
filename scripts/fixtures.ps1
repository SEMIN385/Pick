$ErrorActionPreference='Stop'
Set-Location "$PSScriptRoot/.."
$d='sandbox/oss-tests/fixtures'
New-Item -Force -ItemType Directory "$d/canvas" | Out-Null
Copy-Item tests/data/* $d -Force
[IO.File]::WriteAllText("$PWD/$d/long.log",('x'*2097153))
[IO.File]::WriteAllText("$PWD/$d/canvas/index.html",'<canvas></canvas>'+(' '*2097153))
Set-Content "$d/canvas/data.json" '{}'
Copy-Item "$d/1.png" "$d/canvas/sprite.png"
Copy-Item "$env:WINDIR/Fonts/arial.ttf" "$d/type.ttf"
Set-Content "$d/private.vectorcraft" 'invalid'
