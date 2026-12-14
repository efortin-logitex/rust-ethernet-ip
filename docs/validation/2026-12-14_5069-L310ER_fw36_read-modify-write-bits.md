# 2026-12-14 Real-Hardware Validation — 5069-L310ER firmware 36: bit writes with Read Modify Write Tag

## Target

| Field | Value |
|---|---|
| Processor | CompactLogix 5380, 5069-L310ER/A |
| Firmware | 36 |
| Topology | Direct Ethernet to the controller's embedded port, route `[1,0]` (CPU slot 0) |
| Binding | Rust, scratch programs against the library |
| Test tags | Controller-scope tags created for this test and unused by the program: a DINT, a REAL, an INT, a SINT, a BOOL and a `BOOL[64]` |

## Safety and Restore Plan

Writes were authorized by the maintainer for these test tags only. Each run
captured the starting value, compared every step with the expected value, and
wrote the starting value back, then confirmed it by reading (raw DWORDs for
the `BOOL[64]`, bit-exact for the REAL).

## Service Behaviour (raw `0x4E`, one bit set per request)

| Target | Mask size 1 | 2 | 4 | 8 |
|---|---|---|---|---|
| DINT | applied (low byte) | applied | applied | `0x03`, unchanged |
| `BOOL[64]` element (one DWORD) | applied | applied | applied | `0x03`, unchanged |
| REAL | **applied: `0.0` → `3e-45`** | applied | applied | `0x03`, unchanged |
| INT | applied | applied | `0x03`, unchanged | `0x03`, unchanged |
| SINT | applied | `0x03`, unchanged | `0x03`, unchanged | `0x03`, unchanged |
| BOOL | accepted, value unchanged (bit 1 set) | `0x03` | `0x03` | `0x03` |

An unknown tag answers `0x04`. The controller does not check the data type,
only the mask size, which is why the client keeps its type-checking read.

## Library Results

| Call | Value before → after | Expected |
|---|---|---|
| `write_tag("<dint>.3", true)` | `0x00000000` → `0x00000008` | yes |
| `write_tag("<dint>.31", true)` | `0x00000008` → `0x80000008` | yes |
| `write_tag("<dint>.3", false)` | `0x80000008` → `0x80000000` | yes |
| `write_tag("<dint>.31", false)` | `0x80000000` → `0x00000000` | yes |
| `write_tag("<real>.1", true)` | refused, `DataTypeMismatch`; REAL unchanged | yes |
| `write_tag("<bool64>[36]", true)` | DWORD 1 `C0000103` → `C0000113` | yes |
| `write_tag("<bool64>[63]", false)` | `C0000113` → `40000113` | yes |
| `write_tag("<bool64>[36]", false)` | `40000113` → `40000103` | yes |
| `write_tag("<bool64>[63]", true)` | `40000103` → `C0000103` | yes |

The client never recorded `0x4E` as unsupported, so every bit write above went
through `0x4E`.

## Not Covered

- Atomicity against a program writing the same word between the read and the
  write: the test tags are not written by the program, so this is covered by
  simulator tests that change another bit between the two requests.
- Batched BOOL writes: unchanged by this change.

## Restore Confirmation

DINT back to `0x00000000`, REAL back to `0.0` (same bits), the `BOOL[64]` back
to its starting DWORDs, INT, SINT and BOOL back to their starting values.

## Verdict

PASS.
