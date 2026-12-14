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

No call failed; round-trip counts had zero spread. Warm calls were already one
round trip through the cache. The p95 of the declared single reads is wider
than the undeclared run's; the cause is not established, and the warm rows of
the same run show the same spread.

## Not Covered

- Packed `BOOL[]` arrays: the controller had no BOOL array during this run.
  The packed-BOOL declared path is covered by simulator tests only.
- Writes: not exercised (read-only session). By design writes ignore
  declarations; simulator tests pin that a wrongly declared packed BOOL array
  still gets its probe and its DWORD read-modify-write.

## Restore Confirmation

Not applicable: read-only.

## Verdict

PASS for ordinary arrays. Packed BOOL arrays pending a hardware run.
