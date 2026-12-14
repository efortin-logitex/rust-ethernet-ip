# 2026-12-14 Real-Hardware Validation - 5069-L310ER firmware 36: declared array kinds

## Target

| Field | Value |
|---|---|
| Processor | CompactLogix 5380, 5069-L310ER/A |
| Firmware | 36 |
| Topology | Direct Ethernet to the controller's embedded port, route `[1,0]` (CPU slot 0) |
| Build | `declare_array_kind` branch (on top of the fragmented-read changes) |
| Binding | Rust (`examples/round_trip_bench.rs`, release build) |
| Access | Read-only, except the two write runs described under Value Check, made on a dedicated test tag with the maintainer's authorization |

## Safety and Restore Plan

Read-only reads against a controller running its production program, paused
20 s after every 150 requests; the two runs were sequential.

The two write runs (see Value Check) were authorized by the maintainer and
ran only on a dedicated controller-scope `BOOL[64]` created for these tests
and unused by the program. Each run captured the starting DWORDs raw
(`00000000 00000000`, stable over 2 s), and every written bit was written back
to its starting value and confirmed raw at the end of that run.

## Method

Same binary run twice: without declarations, then with `BENCH_DECLARE`
declaring every array involved as ordinary. Cold calls run after
`refresh_schema()` and re-declare, so each cold call is a first access.
Round trips are counted on the wire (`SendRRData` frames). 30 calls per row.

## Performance Results

| Call | Undeclared RTT cold / warm | Declared RTT cold / warm | Cold p50 / p95 ms, undeclared -> declared |
|---|---|---|---|
| `read_tag` element of a controller DINT array | 2 / 1 | **1** / 1 | 1.16 / 1.36 -> 0.73 / 2.53 |
| `read_tag` element of a DINT array inside a UDT | 2 / 1 | **1** / 1 | 1.16 / 1.44 -> 0.63 / 2.45 |
| `execute_batch` 6 reads, 5 of them elements of distinct arrays | 6 / 1 | **1** / 1 | 3.99 / 4.79 -> 1.04 / 1.27 |

A second pair of runs used a controller-scope `BOOL[64]` (packed DWORDs on
the wire), declared as packed BOOL, with the DINT array declared ordinary:

| Call | Undeclared RTT cold / warm | Declared RTT cold / warm | Cold p50 / p95 ms, undeclared -> declared |
|---|---|---|---|
| `read_tag` element 33 of the `BOOL[64]` | 2 / 1 | **1** / 1 | 1.15 / 1.35 -> 0.58 / 0.80 |
| `execute_batch` 2 `BOOL[]` elements + 1 DINT element | 3 / 1 | **1** / 1 | 2.00 / 3.09 -> 0.84 / 1.96 |

No call failed; round-trip counts had zero spread. Warm calls were already one
round trip through the cache. The p95 of the declared single reads is wider
than the undeclared run's; the cause is not established, and the warm rows of
the same run show the same spread.

## Value Check

The `BOOL[64]` held a known pattern written for this purpose on a test tag
(`800000A3 C0000103`: ten bits set across both DWORDs, including bits 0, 31,
32 and 63). All 64 elements were read one call each and again in one
`execute_batch`, with no declaration, with a packed-BOOL declaration and with
a wrong ordinary declaration. Every value matched the bits of a raw two-DWORD
Read Tag.

The wrong declaration recorded one type contradiction and one successful
recovery for the single reads, and one per element (64) for the batch, with
no wrong value. On this controller the batch case needs the client to accept
a Multiple Service Packet reply with general status `0x1E` (embedded service
error): without that fix the whole batch returns errors (never wrong values)
instead of recovering.

A `write_tag` of five elements with a wrong ordinary declaration wrote the
packed DWORD correctly (`800000A3` read back raw), the write path having
confirmed the kind with the controller.

The value check read element 0 first, which a wrong ordinary declaration
reads as DWORD 0 and recovers from. A later read-only capture checked the
other case: read as an ordinary element, an index past the DWORD count (2
and 34 on this `BOOL[64]`) answers general status `0x05`, while index 1
answers a `0xD3` DWORD. The client treats `0x05` as possible schema drift,
so that read recovers too; the simulator now answers `0x05` the same way and
a test pins a first read at index 39. Rechecked on this controller with the
array holding the known pattern: a fresh client with a wrong ordinary
declaration read element 34 as false and element 40 as true as its first
read, each with one type contradiction and one successful recovery. That run
wrote the pattern in one batch and cleared it in another, on the same
dedicated test tag, from and back to the captured raw start
`00000000 00000000`.

## Not Covered

- Writes beyond the one test above. By design writes ignore declarations;
  simulator tests pin that a wrongly declared packed BOOL array still gets its
  probe and its DWORD read-modify-write, for a top-level array and for an
  array inside a structure.

## Restore Confirmation

Each write run restored every bit it changed; the raw read at the end of each
returned its starting DWORDs.

## Verdict

PASS.
