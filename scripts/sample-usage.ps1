param([int[]]$Ids,[string]$Phase,[int]$Seconds)
$ErrorActionPreference='Stop'
$pset=Get-Process -Id $Ids
if($pset.Count -ne $Ids.Count -or ($pset | Where-Object {$_.Name -notin 'peek-daemon','peek-viewer'})){throw 'Unexpected process'}
$clock=[Diagnostics.Stopwatch]::StartNew()
$rows=do{
 $ws=$private=$cpu=0L
 foreach($p in $pset){
  $p.Refresh()
  $ws+=$p.WorkingSet64
  $private+=$p.PrivateMemorySize64
  $cpu+=$p.TotalProcessorTime.Ticks
 }
 $t=$clock.ElapsedMilliseconds
 "$Phase,$t,$ws,$private,$cpu,$([Environment]::ProcessorCount)"
 Start-Sleep -Milliseconds 100
}while($t -lt $Seconds*1000)
@('phase,elapsed_ms,working_set_bytes,private_bytes,cpu_ticks_100ns,logical_processors')+$rows | Set-Content -Encoding ascii "docs/usage-$Phase.csv"
