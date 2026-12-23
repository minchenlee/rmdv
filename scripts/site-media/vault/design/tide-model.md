# Tide model

The water level is a sum of cosines, one for each pull of the moon and the sun.

$$
h(t) = Z_0 + \sum_{i=1}^{N} A_i \cos\left(\omega_i t + \varphi_i\right)
$$

Fitting is a least-squares problem over a year of readings:

$$
\hat{\beta} = \left(X^\top X\right)^{-1} X^\top y
$$

## Constituents

| Name | Period (h) | Cause |
| --- | --- | --- |
| M2 | 12.42 | Moon, twice a day |
| S2 | 12.00 | Sun, twice a day |
| N2 | 12.66 | The moon's elliptical orbit |
| K1 | 23.93 | Moon and sun, once a day |

## Error budget

The forecast stays within 8 cm at 95% of stations. Storm surge is not part of this model.

## Fitting

```python
def fit(times, levels, omegas):
    """Least-squares fit of amplitude and phase."""
    cols = [np.ones_like(times)]
    for w in omegas:
        cols += [np.cos(w * times), np.sin(w * times)]
    X = np.stack(cols, axis=1)
    return np.linalg.lstsq(X, levels, rcond=None)[0]
```

## Open questions

- Do shallow harbours need the M4 overtide?
- How often should a station be fitted again?
