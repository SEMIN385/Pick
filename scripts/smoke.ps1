#requires -Version 7.4
param([Parameter(Mandatory)][string]$Portable)
$ErrorActionPreference='Stop'
$dir=(Resolve-Path $Portable).Path
$tag='pick'+[guid]::NewGuid().ToString('N')
$work=(New-Item -ItemType Directory "$PSScriptRoot/../sandbox/$tag").FullName
$sid=[Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$pipe="QuickLook.App.Pipe.$sid.$tag"
function Send-PickMessage([string]$line){
 $client=[IO.Pipes.NamedPipeClientStream]::new('.',$pipe,[IO.Pipes.PipeDirection]::Out)
 try{
  $client.Connect(8000)
  $bytes=[Text.Encoding]::UTF8.GetBytes($line+[Environment]::NewLine)
  $client.Write($bytes,0,$bytes.Length)
  $client.Flush()
 }finally{$client.Dispose()}
}
$sample=(Resolve-Path "$PSScriptRoot/../tests/data/vector.pdf").Path
$log="$work/events-$tag.ndjson"
$proc=Start-Process -FilePath "$dir/peek-daemon.exe" -WorkingDirectory $work -ArgumentList '--sandbox-pipe',$tag,'--headless' -Environment @{PEEK_SANDBOX=$work} -WindowStyle Hidden -PassThru
try{
 Send-PickMessage "QuickLook.App.PipeMessages.Switch|$sample"
 $watch=[IO.FileSystemWatcher]::new($work,"events-$tag.ndjson")
 try{
  $clock=[Diagnostics.Stopwatch]::StartNew()
  do{
   if((Test-Path $log) -and (Select-String -Path $log -Pattern '"Presented"' -Quiet)){break}
   if($clock.Elapsed.TotalSeconds -gt 15){throw 'Missing PDF presentation'}
   $null=$watch.WaitForChanged([IO.WatcherChangeTypes]::Changed,1000)
  }while($true)
 }finally{$watch.Dispose()}
}finally{
 if(!$proc.HasExited){Send-PickMessage '#exit'}
 if(!$proc.WaitForExit(12000)){throw 'Isolated instance did not exit'}
 if($proc.ExitCode){throw 'Sandbox failed'}
}
if((Get-Content $log -Raw) -notmatch 'vector\.pdf\|[a-f0-9]{64}'){throw 'Missing presentation digest'}
'Isolated PDF presentation and shutdown verified'
