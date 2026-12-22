# Storage layout

Readings are append-only. Forecasts can always be rebuilt from them.

```dot
digraph G {
  rankdir=LR;
  station -> reading;
  reading -> daily_summary;
  reading -> forecast;
  station -> forecast;
}
```

## Retention

Raw readings are kept for two years. Daily summaries are kept forever.

## Backups

One snapshot every night, copied to a second machine. A restore is tested every month.
