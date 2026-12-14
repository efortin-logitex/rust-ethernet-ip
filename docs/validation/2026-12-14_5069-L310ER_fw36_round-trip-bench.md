# 2026-12-14 Real-Hardware Validation — 5069-L310ER firmware 36: CIP round trips per call

## Target

| Field | Value |
|---|---|
| Processor | CompactLogix 5380, 5069-L310ER/A |
| Firmware | 36 |
| Topology | Direct Ethernet to the controller's embedded port, route `[1,0]` (CPU slot 0) |
| Before | `main` at 2a0b28f |
| After | 2a0b28f + fragmented-read reassembly fix + `read_array_range` over `0x52` |
| Binding | Rust (`examples/round_trip_bench.rs`, release build) |
| Access | Read-only. No tag was written. |

## Safety and Restore Plan

Read-only reads against a controller running its production program. The bench
paused 20 s after every 150 requests, and the before and after runs were
sequential, never concurrent. Nothing to restore.

## Method

`round_trip_bench` wraps the TCP stream and counts outgoing `SendRRData`
frames, one per CIP request, so "round trips per call" is measured on the wire
rather than inferred. Each shape ran 30 calls cold (after `refresh_schema()`,
which empties the array-kind cache) and 30 calls warm. Latency is wall time per
call. Tag names are generic descriptions of the controller's tags.

## Performance Results

| Call | Before RTT | After RTT | Before p50 / p95 ms | After p50 / p95 ms |
|---|---:|---:|---:|---:|
| `read_array_range` REAL[≥128], 100 elements | 14 | **1** | 8.15 / 9.35 | **0.58 / 0.65** |
| `read_array_range` REAL[≥128], 128 elements | 17 | **2** | 9.47 / 12.53 | **1.11 / 1.52** |
| `read_array_range` DINT[≥20], 20 elements | 4 | **1** | 1.93 / 2.56 | **0.53 / 0.63** |
| `read_array_range` program DINT[≥64], 64 elements | 9 | **1** | 4.97 / 6.31 | **0.56 / 0.88** |
| `read_tag` scalar DINT | 1 | 1 | 0.57 / 1.09 | 0.53 / 0.81 |
| `read_tag` array element, cold / warm | 2 / 1 | 2 / 1 | 1.10 / 0.55 (p50) | 1.05 / 0.52 (p50) |
| `read_tag` UDT member array element, cold / warm | 2 / 1 | 2 / 1 | 1.30 / 1.13 (p50) | 1.10 / 0.55 (p50) |
| `read_tag` whole 1,308-byte UDT | 4 | 4 | 5.72 / 15.74 | 2.29 / 2.90 |
| `execute_batch` 6 reads (5 elements of distinct arrays), cold / warm | 6 / 1 | 6 / 1 | 3.80 / 0.99 (p50) | 3.83 / 1.01 (p50) |

Range rows are warm; range reads do not use the array-kind cache, so cold and
warm match. Round-trip counts had zero spread (min = max) in every row, and no
call failed.

One unchanged round trip costs about 0.53 ms on this link. The whole-UDT row
did not change in round trips; its "before" latency was taken during a burst of
controller-side load (the first baseline run that day measured 2.30 / 3.67 ms
for the same 4 round trips), so only its round-trip count is comparable.

## Anomalies and Interpretation

- The eight-element chunk size in the former `read_array_in_chunks` came from
  early truncation symptoms. On this controller a single reply carries 492 data
  bytes, so a 100-element REAL range fits in one reply.
- Cold array-element reads still pay one type probe per distinct array, and a
  cold batch pays one probe per distinct array before its packet. The
  array-kind cache removes them on warm calls; these shapes are unchanged here.

## Restore Confirmation

Not applicable: read-only.

## Verdict

PASS. Range reads now cost one round trip per 492 data bytes with no probe;
other call shapes are unchanged in round trips and results.
