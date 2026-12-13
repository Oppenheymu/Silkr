# Codec performance

## Repeatable Node benchmark

Use a release build for each revision. From `crates/silkr-napi` run `npm ci` and
`npm run --silent build` in each checkout, then run the following commands
from the checkout containing the benchmark. The optional argument points to
the other checkout's public CommonJS entry. Use separate Node processes so
each run loads only its own native binary.

```powershell
$env:UV_THREADPOOL_SIZE = '1'
$process = [Diagnostics.Process]::GetCurrentProcess()
$prior = $process.ProcessorAffinity
try {
  $process.ProcessorAffinity = 15
  node scripts/performance.ts C:\baseline\crates\silkr-napi\lib\index.cjs
  node scripts/performance.ts
} finally {
  $process.ProcessorAffinity = $prior
}
```

The script emits JSON Lines with hashes and per-round mean latency in
microseconds per call. It generates signed 16-bit mono PCM at 24 kHz using
a modulated two-tone signal and seeded noise. Both lengths use 24 kbps,
complexity 2, Tencent framing and DTX off. Each case warms up for one batch
and reports the median of seven subsequent batches. Async calls run
sequentially, including the input snapshot, worker scheduling and delivery.
Each batch's last result is compared with the synchronous reference outside
the timer. The two copy cases use `Buffer.from` as a separate cost estimate.
They do not directly measure Rust allocation or task setup.

### Local release results

Windows x64, Intel Core i7-12700K, affinity `0xF`, Node 24.16.0,
Rust 1.99.0 (MSVC), thin LTO and one codegen unit. Both runs used one libuv
worker. Each cell below reports median microseconds per call.

| Audio (ms) | Case | Calls per batch | `fbf7243` | Hardened build with LPC dispatch |
| ---: | --- | ---: | ---: | ---: |
| 20 | `encodeSync` | 128 | 112.136 | 111.698 |
| 20 | `encode` | 128 | 148.362 | 138.148 |
| 20 | `decodeSync` | 128 | 10.633 | 10.027 |
| 20 | `decode` | 128 | 36.570 | 25.449 |
| 20 | `getDuration` | 1024 | 1.773 | 1.726 |
| 20 | `copyPCM` | 1024 | 0.557 | 0.607 |
| 20 | `copySILK` | 1024 | 0.125 | 0.075 |
| 10000 | `encodeSync` | 1 | 68724.200 | 71586.400 |
| 10000 | `encode` | 1 | 69135.500 | 69208.300 |
| 10000 | `decodeSync` | 1 | 6304.500 | 5947.100 |
| 10000 | `decode` | 1 | 6399.500 | 6019.500 |
| 10000 | `getDuration` | 8 | 2180.913 | 2119.550 |
| 10000 | `copyPCM` | 8 | 115.013 | 126.675 |
| 10000 | `copySILK` | 8 | 9.100 | 10.025 |

The 20 ms and 10 s inputs produced 70 and 28,965 bytes of SILK respectively.
SHA-256 digests for both PCM inputs, SILK outputs and decoded PCM outputs
matched across the two builds. Thread scheduling, power management and
allocation noise affect short calls especially. Use the measurements to
investigate changes locally. There is no absolute timing gate in CI.

The 10 s synchronous encode median rose by 4.16% in the table. A follow-up
ABBA sequence of the same two Node builds (14 measured batches per build)
produced pooled medians of 67,653.50 and 67,708.25 microseconds respectively,
a 0.08% difference. The initial encoder slowdown did not reproduce at the
same magnitude. Both sequences showed lower long-input decode medians,
with 6.71% lower synchronous and 7.30% lower async times in the follow-up.

After the final capacity and cancellation fixes, a second comparison ran
ABBA followed by BAAB, with A at `fbf7243` and B at the revised build.
All eight processes produced matching SILK and decoded PCM hashes at each
duration. The following medians pool 28 measured batches per build, in
microseconds per call.

| Case | 20 ms A | 20 ms B | 10 s A | 10 s B |
| --- | ---: | ---: | ---: | ---: |
| `encodeSync` | 109.1595 | 111.238 | 66581.25 | 67800.35 |
| `encode` | 123.823 | 131.585 | 67769.2 | 67219.95 |
| `decodeSync` | 9.6135 | 10.028 | 6132.3 | 5730.7 |
| `decode` | 25.3835 | 26.0025 | 6173.4 | 5882.85 |
| `getDuration` | 1.692 | 1.768 | 2186.969 | 2114.25 |

Long-input decode remained faster in the final comparison. All five short
calls took longer in this run, with the largest relative increase in async
encode (6.27%). Short-call results varied in direction between runs.

The separate `npm run benchmark` script still exercises the five-minute QQ
fixture workflow described in [migration status](migration-status.md).

## Native investigation

A temporary copy of the pre-optimization Rust core used `std::time::Instant`
around individual stages, accumulating elapsed nanoseconds across the same
500-frame signal. It also counted changes to output vector capacity and
summed the size of the history copied by `Decoder`. The instrumented binary
used `rustc` with optimization level 3, one codegen unit and thin LTO.
The production core retained its portable build. After one warm-up run,
the median of seven per-run ratios gave these approximate shares. Nested
rows overlap their parent. Timer overhead is included, which matters for
small intervals.

| Operation | Stage | Share |
| --- | --- | ---: |
| Encode | Frame analysis | 54.38% |
| Encode | Prediction coefficients within analysis | 22.73% |
| Encode | Noise shaping within analysis | 14.38% |
| Encode | Pitch search within analysis | 10.19% |
| Encode | Main quantization | 41.13% |
| Encode | Parameter coding | 2.49% |
| Decode | Frame reconstruction and filtering | 40.18% |
| Decode | History clone | 0.62% |
| Decode | Output reservation and append | 0.74% |

Both the SILK and PCM vectors grew ten times. The history clones covered
6,300,000 bytes in total. Keeping them preserves transactional decoding
on malformed packets. The asynchronous snapshot similarly preserves the
input when callers mutate or detach its backing store. The measurements
gave little reason to compromise either guarantee.

### LPC synthesis experiment

The decoder now dispatches once per subframe for 10- and 16-tap LPC orders,
exposing constant slice lengths to the compiler inside the sample loop.
The dynamic fallback uses the same fixed-point arithmetic. An encoder
warped-filter specialization failed to show a consistent gain and was
discarded.

A separate uninstrumented A/B test isolated the decoder dispatch. Two Rust
binaries differed only in `decoder/prediction.rs`. A driver ran
`encode_silk` and `decode_silk` with default options on the 10 s PCM input,
timing each operation separately and comparing both results byte for byte
against saved pre-change outputs after every run. The two variants ran in
ABBA order twice with the same build flags and CPU affinity. Each process
discarded one warm-up and contributed seven measurements.

| Variant | Decode medians by process (ms) | Pooled median (28 calls, ms) |
| --- | --- | ---: |
| Dynamic LPC order | 6.3567, 6.3868, 6.4347, 6.4867 | 6.41525 |
| Specialized dispatch | 5.9707, 5.9716, 6.0329, 5.9661 | 5.98015 |

The pooled decode median fell by 6.78% on this workload. This comparison
covers the Rust operation alone. Different architectures, rates and codec
settings may show different results.
