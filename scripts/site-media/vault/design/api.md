# Forecast API

## Stations

`GET /stations` lists every station with its last reading.

## Forecast

`GET /stations/:id/forecast` returns 72 hours of water levels.

## Limits

Sixty requests a minute for each key. A gateway retry does not count.
