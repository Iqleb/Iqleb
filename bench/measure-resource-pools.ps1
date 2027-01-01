param(
    [Parameter(Mandatory = $true)][string]$Executable,
    [Parameter(Mandatory = $true)][string]$OutputDirectory,
    [Parameter(Mandatory = $true)][string]$ScratchDirectory,
    [string]$Baseline = 'resource-pools'
)

$ErrorActionPreference = 'Stop'
$Executable = (Resolve-Path -LiteralPath $Executable).Path
$OutputDirectory = [IO.Path]::GetFullPath($OutputDirectory)
$ScratchDirectory = [IO.Path]::GetFullPath($ScratchDirectory)
New-Item -ItemType Directory -Force -Path $OutputDirectory | Out-Null
$oldScenario = $env:IQLEB_BENCH_SCENARIO
try {
    foreach ($scenario in @('one-large', 'many-small', 'multi-large')) {
        $env:IQLEB_BENCH_SCENARIO = $scenario
        $process = Start-Process -FilePath $Executable -ArgumentList @('--bench', '--save-baseline', $Baseline) -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $OutputDirectory "$scenario.stdout.log") -RedirectStandardError (Join-Path $OutputDirectory "$scenario.stderr.log")
        $null = $process.Handle
        $peakMemory = 0L
        $peakThreads = 0
        $peakTemporary = 0L
        $deadline = [DateTime]::UtcNow.AddMinutes(20)
        while (-not $process.HasExited) {
            if ([DateTime]::UtcNow -gt $deadline) {
                $process.Kill()
                throw "Benchmark timed out: $scenario"
            }
            $process.Refresh()
            if (-not $process.HasExited) {
                $peakMemory = [Math]::Max($peakMemory, $process.PeakWorkingSet64)
                $peakThreads = [Math]::Max($peakThreads, $process.Threads.Count)
            }
            $temporary = (Get-ChildItem -LiteralPath $ScratchDirectory -Filter '*.iqleb-tmp' -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
            $peakTemporary = [Math]::Max($peakTemporary, [long]$temporary)
            Start-Sleep -Milliseconds 20
        }
        $process.WaitForExit()
        $metrics = [ordered]@{
            scenario = $scenario
            exit_code = $process.ExitCode
            peak_working_set_bytes = $peakMemory
            peak_os_threads = $peakThreads
            sampled_peak_output_staging_bytes = $peakTemporary
            sample_interval_ms = 20
        }
        $metrics | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $OutputDirectory "$scenario.metrics.json")
        $metrics | ConvertTo-Json -Compress
        if ($process.ExitCode -ne 0) {
            throw "Benchmark failed: $scenario"
        }
    }
} finally {
    $env:IQLEB_BENCH_SCENARIO = $oldScenario
}
