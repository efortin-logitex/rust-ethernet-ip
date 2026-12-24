# 2026-12-24 Real-Hardware Validation - 5069-L310ER firmware 36: data type of single array element writes

## Target

| Field | Value |
|---|---|
| Processor | CompactLogix 5380, 5069-L310ER/A |
| Firmware | 36 |
| Topology | Direct Ethernet to the controller's embedded port, route `[1,0]` (CPU slot 0) |
| Binding | Rust, scratch programs against the library |
| Test tags | Dedicated controller-scope `DINT[10]`, `DINT` and `BOOL[64]`, not used by the program |

## Safety and Restore Plan

Writes were authorized by the maintainer of the controller for the dedicated
test tags only. The starting values were captured and checked unchanged two
seconds later, to confirm the program does not write the tags. Every run ended
by writing them back and comparing.

## Before the Fix

`write_tag("Array[3]", value)` on the `DINT[10]`, starting from 7. The client
read the array's type first and labelled the value's bytes with it:

| Value | Result | Element 3 after |
|---|---|---:|
| `Real(1.0)` | Ok | 1065353216 |
| `Lint(6)` | Ok (low 4 bytes stored) | 6 |
| `Udint(9)` | Ok | 9 |
| `Int(5)` | error `0x13` | 7 |

The same element, written with raw requests that carry the value's own type:

| Data type in the request | Reply | Element 3 after |
|---|---|---:|
| `DINT` | `CD 00 00 00` | 7 |
| `REAL`, `UDINT`, `DWORD`, `INT`, `LINT` | `CD 00 FF 01 07 21` | 7 |

The controller therefore checks the type itself, including types of the same
size.

## After the Fix

| Write | Result | Read back |
|---|---|---|
| `DINT[3]` = `Dint(7)` | Ok | 7 |
| `DINT[3]` = `Udint(4000000000)` | Ok, stored with the other signedness | -294967296 |
| `DINT[3]` = `Real(1.0)`, `Lint(4294967302)`, `Int(5)`, `Bool(true)` | `0x2107` | 7 |
| `DINT[10]` (past the end) | `0x05` | - |
| `DINT` tag = `Real(1.0)` | `0x2107` | unchanged |
| `BOOL[0]` = `Dint` holding the stored word | `0x2107` | unchanged |
| `BOOL[33]` = true, then false | Ok | only bit 33 changed |

The neighbour element stayed at 0 throughout. A `DINT` element write now takes
one request instead of two.

## Restore Confirmation

All ten elements, the `DINT` tag and both raw packed words equal to the
captured starting values.

## Verdict

PASS for `DINT[]` and packed `BOOL[]` elements. `STRING` and structure elements
were not tested on the controller.
