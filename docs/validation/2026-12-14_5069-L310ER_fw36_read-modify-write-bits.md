# 2026-12-14 Real-Hardware Validation - 5069-L310ER firmware 36: bit writes with Read Modify Write Tag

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
| DINT | applied (low byte) | accepted(1) | applied(2) | `0x03`, unchanged |
| `BOOL[64]` element (one DWORD) | accepted(1) | accepted(1) | applied(2) | `0x03`, unchanged |
| REAL | **applied: `0.0` -> `3e-45`** | applied | applied | `0x03`, unchanged |
| INT | applied | applied | `0x03`, unchanged | `0x03`, unchanged |
| SINT | applied | `0x03`, unchanged | `0x03`, unchanged | `0x03`, unchanged |
| BOOL | accepted, value unchanged (bit 1 set) | `0x03` | `0x03` | `0x03` |

(1) Sent after an earlier request had already set the bit, so the reply shows
the size is accepted, not that the mask was applied. (2) Set and cleared in a
separate run, read back each time. REAL, INT, SINT and BOOL were restored
between sizes, so their "applied" entries were each observed.

This matches 1756-PM020 ("Read Modify Write Tag Service (0x4e)", transcribed
in `docs/Logix_5000_Controllers_Data_Access.md`): request
`[mask size][OR masks][AND masks]`, sizes 1, 2, 4, 8 or 12, and error `0x03`
for a size greater than the element. An unknown tag answers `0x04`. The controller does not check the data type,
only the mask size, which is why the client keeps its type-checking read.

## Library Results

| Call | Value before -> after | Expected |
|---|---|---|
| `write_tag("<dint>.3", true)` | `0x00000000` -> `0x00000008` | yes |
| `write_tag("<dint>.31", true)` | `0x00000008` -> `0x80000008` | yes |
| `write_tag("<dint>.3", false)` | `0x80000008` -> `0x80000000` | yes |
| `write_tag("<dint>.31", false)` | `0x80000000` -> `0x00000000` | yes |
| `write_tag("<real>.1", true)` | refused, `DataTypeMismatch`; REAL unchanged | yes |
| `write_tag("<bool64>[36]", true)` | DWORD 1 `C0000103` -> `C0000113` | yes |
| `write_tag("<bool64>[63]", false)` | `C0000113` -> `40000113` | yes |
| `write_tag("<bool64>[36]", false)` | `40000113` -> `40000103` | yes |
| `write_tag("<bool64>[63]", true)` | `40000103` -> `C0000103` | yes |

The client never recorded `0x4E` as unsupported, so every bit write above went
through `0x4E`.

## Other Path Shapes

A program-scope tag of a user-defined type with a DINT member and a
`BOOL[32]` member (`Program:<program>.<udt tag>`), all zero at the start:

| Call | Value before -> after | Expected |
|---|---|---|
| `write_tag("<udt>.<dint member>.7", true)` | `0x00000000` -> `0x00000080` | yes |
| `write_tag("<udt>.<dint member>.7", false)` | `0x00000080` -> `0x00000000` | yes |
| `write_tag("<udt>.<bool[32] member>[3]", true)` | bits `0x00000000` -> `0x00000008` | yes |
| `write_tag("<udt>.<bool[32] member>[3]", false)` | `0x00000008` -> `0x00000000` | yes |

The DINT member was unchanged by the BOOL member writes, `0x4E` was never
refused, and every value was back to zero at the end. A bit of a DINT array
element (`<dint array>[2].5`) is covered by a simulator test only.

## Batched Writes

With batched packed BOOL writes also sent as `0x4E` (one read per DWORD kept
as the type check), one `execute_batch` changed ten bits of the `BOOL[64]`
across both DWORDs (bits 0, 1, 32, 33 and 63 cleared; 2, 3, 4, 34 and 35 set),
and a second batch restored them. The controller accepted `0x4E` inside the
Multiple Service Packet; the client never fell back to whole-DWORD writes.

| Step | Expected | Read back raw |
|---|---|---|
| Change batch | `800000BC 4000010C` | `800000BC 4000010C` |
| Restore batch | `800000A3 C0000103` | `800000A3 C0000103` |

Rechecked after the first review (case-insensitive pending DWORDs,
`continue_on_error` handling), from a captured raw start of
`00000000 00000000`: one batch set the ten pattern bits (0, 1, 5, 7, 31, 32,
33, 40, 62, 63) and read back `800000A3 C0000103`; a second batch cleared
them and read back `00000000 00000000`, the captured start.

## Not Covered

- Later revisions, simulator only: the narrowed `0x1E` handling (a packet fails
  without `continue_on_error` only when a failure was not recovered), and the
  whole-DWORD path's dependent writes (one per packet, built from the
  controller-confirmed value), which apply only once a controller is known to
  refuse `0x4E`. The `0x4E` path checked here still sends one type-check read
  and one packet per DWORD.
- Atomicity against a program writing the same word between the read and the
  write: the test tags are not written by the program, so this is covered by
  simulator tests that change another bit between the two requests.

## Restore Confirmation

DINT back to `0x00000000`, REAL back to `0.0` (same bits), the `BOOL[64]` back
to its starting DWORDs, INT, SINT and BOOL back to their starting values.

## Verdict

PASS.
