param(
    [Parameter(Mandatory = $true)][string[]]$LogPath,
    [int[]]$ProcessId = @()
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
# Counts software window-ready markers, not human-observed interactive frames.
# The result contains route/timing/count only, not paths or log lines.
$rx = [regex]'\[pid=(?<pid>\d+)\].*?snip SessionId\((?<id>\d+)\) overlay_ready route=(?<route>native|gpui)(?: init_ms=\d+)? request_ms=(?<ms>\d+)'
$seen = @{}
$rows = foreach ($file in $LogPath) {
    foreach ($line in Get-Content -LiteralPath $file) {
        $m = $rx.Match($line)
        if (-not $m.Success) { continue }
        $process = [int]$m.Groups['pid'].Value
        if ($ProcessId.Count -and ($process -notin $ProcessId)) { continue }
        $route = $m.Groups['route'].Value
        $key = "$($m.Groups['pid'].Value):$($m.Groups['id'].Value):$route"
        if ($seen.ContainsKey($key)) { continue }
        $seen[$key] = $true
        [pscustomobject]@{ Route = $route; Ms = [long]$m.Groups['ms'].Value }
    }
}
function Get-Rank([long[]]$Values, [double]$Fraction) {
    if (-not $Values.Count) { return $null }
    $Values[[int][Math]::Ceiling($Values.Count * $Fraction) - 1]
}
$routes = @('native', 'gpui')
foreach ($route in $routes) {
    [long[]]$times = @($rows | Where-Object Route -eq $route | Select-Object -ExpandProperty Ms | Sort-Object)
    [pscustomobject]@{
        Route = $route
        Metric = 'request_to_window_ready_ms'
        Samples = $times.Count
        P50 = (Get-Rank $times 0.50)
        P95 = (Get-Rank $times 0.95)
    }
}
