# 2026-12-14 Real-Hardware Validation — 5069-L310ER firmware 36: declared array kinds

## Target

| Field | Value |
|---|---|
| Processor | CompactLogix 5380, 5069-L310ER/A |
| Firmware | 36 |
| Topology | Direct Ethernet to the controller's embedded port, route `[1,0]` (CPU slot 0) |
| Build | `declare_array_kind` branch (on top of the fragmented-read changes) |
| Binding | Rust (`examples/round_trip_bench.rs`, release build) |
| Access | Read-only. No tag was written. |

## Safety and Restore Plan

Read-only reads against a controller running its production program, paused
20 s after every 150 requests; the two runs were sequential. Nothing to
restore.

## Method

Same binary run twice: without declarations, then with `BENCH_DECLARE`
declaring every array involved as ordinary. Cold calls run after
`refresh_schema()` and re-declare, so each cold call is a first access.
Round trips are counted on the wire (`SendRRData` frames). 30 calls per row.

## Performance Results

| Call | Undeclared RTT cold / warm | Declared RTT cold / warm | Cold p50 / p95 ms, undeclared → declared |
|---|---|---|---|
| `read_tag` element of a controller DINT array | 2 / 1 | **1** / 1 | 1.16 / 1.36 → 0.73 / 2.53 |
| `read_tag` element of a DINT array inside a UDT | 2 / 1 | **1** / 1 | 1.16 / 1.44 → 0.63 / 2.45 |
| `execute_batch` 6 reads, 5 of them elements of distinct arrays | 6 / 1 | **1** / 1 | 3.99 / 4.79 → 1.04 / 1.27 |

A second pair of runs used a controller-scope `BOOL[64]` (packed DWORDs on
the wire), declared as packed BOOL, with the DINT array declared ordinary:

| Call | Undeclared RTT cold / warm | Declared RTT cold / warm | Cold p50 / p95 ms, undeclared → declared |
|---|---|---|---|
| `read_tag` element 33 of the `BOOL[64]` | 2 / 1 | **1** / 1 | 1.15 / 1.35 → 0.58 / 0.80 |
| `execute_batch` 2 `BOOL[]` elements + 1 DINT element | 3 / 1 | **1** / 1 | 2.00 / 3.09 → 0.84 / 1.96 |

No call failed; round-trip counts had zero spread. Warm calls were already one
round trip through the cache. The p95 of the declared single reads is wider
than the undeclared run's; the cause is not established, and the warm rows of
the same run show the same spread.

## Value Check

All 64 elements of the `BOOL[64]`, read one by one with no declaration, with
a packed-BOOL declaration and with a wrong ordinary declaration, matched the
bits of a raw two-DWORD Read Tag. The wrong declaration produced one recorded
type contradiction and one successful read recovery, and no wrong value.
Every bit of the array was 0 during the run, so this check proves the
recovery path but not the bit addressing; the bit addressing is pinned by
simulator tests with a mixed bit pattern.

## Not Covered

- Writes: not exercised (read-only session). By design writes ignore
  declarations; simulator tests pin that a wrongly declared packed BOOL array
  still gets its probe and its DWORD read-modify-write.

## Restore Confirmation

Not applicable: read-only.

## Verdict

PASS. The packed-BOOL bit addressing on hardware awaits an array with bits set.
