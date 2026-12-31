# Pick 3.1.0 · Headless benchmark

Run from a source checkout on Windows with Node 24. The argument is the extracted portable directory. This command replaces the CSV in the working tree. Use a disposable checkout for comparison.

~~~powershell
node scripts/benchmark.mjs dist/Pick
~~~

The measured local build used Windows 11 Pro and Intel Core i9-13900KF. The separately built GitHub binary may differ.

| Binary | SHA-256 |
|---|---|
| peek-daemon.exe | 527df88d9b2aa4e6ccb5b8edd3e69ed313928d1ec532bd0d531f9bfab83ba718 |
| peek-viewer.exe | f6ec7392d5d00d66ecfb11528b3a05567d5d86eee6a7d24eec4b5c234e1a87b9 |

Each run uses --sandbox-pipe and --headless. The clock starts immediately before Switch on a connected pipe and stops at the filesystem notification for the matching Presented log record. This includes file access, payload generation, SHA-256, IPC and log notification overhead. No desktop windows are shown. The OS file cache is not flushed. The benchmark does not measure fresh system startup or visible latency.

First requests use 20 separate instances. The warm run uses a 21st instance, eight unreported warm-ups and 30 cycles in CSV order. P95 uses nearest rank. All trials are retained. Each fixture returned a consistent payload digest, which does not establish visual correctness.

## Resource sampling

On the same machine, run the following from PowerShell 7 after setting $trayPid to the PID of the running Pick tray daemon with no preview open. The first command only reads process counters. The second launches a separate headless pair with a unique sandbox pipe.

~~~powershell
./scripts/sample-usage.ps1 -Ids $trayPid -Phase idle -Seconds 30
node scripts/benchmark.mjs dist/Pick --usage
~~~

Each sample reads Windows process counters, then sleeps for 100 ms. The CSV records actual elapsed milliseconds. Mean CPU is the change in summed process CPU seconds divided by elapsed seconds and logical processor count, expressed as a percentage. The active sampler starts after one warm-up cycle. Sampling excludes the Node driver and PowerShell sampler. Short spikes between samples may be missed. This test does not include visible windows, WebView2, Fast2D or GPU memory.
