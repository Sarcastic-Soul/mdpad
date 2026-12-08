# Trip planner

A short plan for the **weekend hike**, written in *markdown* and shown live.

## Checklist

- [x] Book the cabin
- [x] Check the weather
- [ ] Pack snacks and water
- [ ] Charge the headlamp

## Route

| Day | Trail        | Distance | Climb  |
|-----|--------------|---------:|-------:|
| Sat | Ridge Loop   |   12 km  |  640 m |
| Sun | Lake Path    |    8 km  |  210 m |

```mermaid
flowchart LR
    Car[Parking] --> Ridge[Ridge Loop] --> Cabin[Cabin]
```

## Packing script

```python
items = ["water", "snacks", "map", "headlamp"]
for item in items:
    print(f"[ ] {item}")
```

> Leave the trail better than you found it.
