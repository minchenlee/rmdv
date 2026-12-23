# Tidepool

Tidepool collects water-level readings from small coastal sensors and turns them into tide forecasts that anyone can read.

> [!note]
> This folder is plain Markdown. There is no import step and no database.

## Where to start

| Page | What it covers | Status |
| --- | --- | --- |
| [Ingest pipeline](design/ingest.md) | How a reading becomes a forecast | Reviewed |
| [Tide model](design/tide-model.md) | The harmonic model and its error | Draft |
| [Storage layout](design/storage.md) | Tables, retention, backups | Reviewed |
| [Release plan](notes/release-plan.md) | What ships, and when | In progress |

## Principles

- **Late data is normal.** A buoy can be offline for a day and still count.
- **Every number has a source.** Forecasts link to the readings behind them.
- **Small enough to run at a harbour office.** One binary, one disk.

## This week

- [x] Retry readings that arrive out of order
- [x] Publish the error budget for each station
- [ ] Compare the model with the 2025 storm season
- [ ] Write the operator guide
