# Ingest pipeline

A reading arrives, is checked against its neighbours, and only then reaches the forecast.

```mermaid
flowchart LR
  B[Buoy] --> G[Gateway]
  G --> C{In range?}
  C -->|yes| S[(Readings)]
  C -->|no| Q[Quarantine]
  S --> M[Tide model]
  M --> F[Forecast]
  Q --> R[Operator review]
```

## Retry policy

Gateways retry with exponential backoff and jitter. After $n$ attempts, the expected wait is

$$
E[T_n] = \sum_{k=0}^{n-1} \frac{b \cdot 2^k}{2} = \frac{b\,(2^n - 1)}{2}
$$

With a base of 200 ms, six attempts take about 6.3 seconds.

## Range check

```rust
/// A reading is plausible when it stays close to its neighbours.
fn in_range(reading: &Reading, neighbours: &[Reading]) -> bool {
    let mean = neighbours.iter().map(|r| r.level).sum::<f64>()
        / neighbours.len() as f64;
    (reading.level - mean).abs() < MAX_DRIFT
}
```

## Failure modes

- **Duplicate reading.** Writes are keyed by station and time, so a repeat changes nothing.
- **Clock drift.** The gateway stamps the arrival time next to the buoy time.
- **Lost gateway.** Buoys keep 72 hours of readings and send them when it returns.
