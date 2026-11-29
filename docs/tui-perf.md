# TUI Render Performance

## Method

`fenrir-tui/examples/render_bench.rs` renders into a `TestBackend` of 120 by 40 cells. It runs 20 warm up frames, then measures 200 frames and reports the mean, p50, and p95 frame time. A counting allocator records allocations and bytes per frame. The measurement covers `Tui::draw`, not terminal escape output.

Run it with:

```bash
cargo run --release -p fenrir-tui --example render_bench
```

## Scenarios

- `empty`: no messages.
- `conversation-50`: 50 user and assistant pairs, each with a 200-line tool preview and a 100-line tool result.
- `session-200`: the same conversation with 200 pairs.
- `streaming`: appends 32 bytes to one assistant message before each frame.
- `resize`: alternates the terminal width between 120 and 100 columns.

## Results

| scenario        | mean us before | mean us after | allocations/frame before | allocations/frame after |
| --------------- | -------------: | ------------: | -----------------------: | ----------------------: |
| empty           |           56.9 |          55.2 |                       65 |                      65 |
| conversation-50 |          325.3 |         162.2 |                     5077 |                     196 |
| session-200     |          816.8 |         177.5 |                    19822 |                     192 |
| streaming       |          380.7 |         301.8 |                     5832 |                    4293 |
| resize          |          344.4 |         174.2 |                     5077 |                     196 |

The p95 stays within 10 percent of the mean except for `streaming`, where the message keeps growing during the run.

## Memory

The bench also tracks live heap bytes with a counting allocator. `retained` is the TUI state after setup and before the first draw. `steady` is measured after 20 warm up frames, so it includes the wrapped-line caches. `peak` is the high-water mark during the measured frames. The numbers include the 120 by 40 `TestBackend`, which takes about 0.7 MiB on its own.

| scenario        | retained KiB | steady KiB | peak KiB |
| --------------- | -----------: | ---------: | -------: |
| empty           |          0.0 |      696.3 |    696.3 |
| conversation-50 |        540.2 |     1625.5 |   1625.5 |
| session-200     |       2160.9 |     4472.9 |   4472.9 |
| streaming       |          1.1 |      692.1 |    792.8 |
| resize          |        540.2 |     1625.3 |   1625.3 |

Subtracting the empty baseline leaves about 0.9 MiB of TUI state for 50 pairs and 3.8 MiB for 200 pairs. That is about 19 KiB per pair, mostly the 100-line tool result and its wrapped lines. The whole bench process peaks at 7.9 MiB of resident memory for all scenarios.

## Remaining Cost

`streaming` is the slowest scenario because the last Markdown block is parsed again on every frame. The parser builds a fresh block tree for the whole
message, so the cost grows with message length. Capping redraws at one per 16 ms bounds the work per second. Parsing only the appended tail would remove
the growth, but it needs care around open code fences and partial inline markup.
