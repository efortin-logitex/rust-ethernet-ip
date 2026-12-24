# CIP and Encapsulation Framing

Use this page when reviewing or modifying anything that emits or parses bytes on the wire — encapsulation headers, CIP requests, or `PlcValue` codecs. The wire codec layer is the contract with Allen-Bradley controllers; it is not a refactoring playground.

Verified against the `src/protocol/` layout as of CODEX-C/D refactor.

## Wire codec lives in `src/protocol/`, not `client.rs`

- `protocol/mod.rs` defines the `Encode` / `Decode` traits and the public re-exports.
- `protocol/encap.rs` owns EtherNet/IP encapsulation framing (`EncapsulationHeader`, `SendRRData`, `RegisterSession`).
- `protocol/cip.rs` owns CIP framing (request/response paths, service codes).
- `protocol/values.rs` owns `PlcValue` encode/decode for all 13 AB types.
- `protocol/tests.rs` owns pinned-byte tests against the AB spec.

`src/client.rs` orchestrates sessions, retries, batching, and tag-level operations. It calls *into* `protocol/`. It must not emit raw bytes inline. If a code change makes it tempting to write a `BytesMut::extend_from_slice` in `client.rs`, the codec for that thing belongs in `protocol/`.

## Why the split exists

Prior to CODEX-C/D, `client.rs` was ~7k+ lines with encap and CIP framing inline. Verifying that a 12-byte encapsulation header matched the AB spec required spinning up a full client. The split lets `protocol/tests.rs` pin specific byte sequences against the spec with no session state, no async, no network.

Do not collapse the split back into `client.rs` even when an inline call site would be shorter. The cost being paid is testability and review surface, not line count.

## Pinned-byte tests are the spec contract

- Tests in `protocol/tests.rs` encode an `EncapsulationHeader` or CIP request and assert exact byte sequences (e.g. `[0x65, 0x00, 0x04, 0x00, …]`).
- These byte sequences come from the AB CIP and EtherNet/IP specifications. They are not arbitrary fixtures.
- If a pinned-byte test fails after an implementation change, the implementation drifted from the spec — the test is correct. Do not "update the expected bytes to match the new output" without first proving the new output is what the spec actually requires.

## Adding a new CIP service or `PlcValue` type

1. Add the encode/decode logic in `protocol/cip.rs` or `protocol/values.rs`.
2. Add a pinned-byte test in `protocol/tests.rs` against the spec.
3. Surface the operation through `EipClient` in `client.rs` — that file orchestrates, it does not encode.
4. Wire the C FFI export in `ffi.rs` if the surface should be reachable from C#.

Skipping step 2 is the most common shortcut and the most expensive one. Without a pinned test, a future refactor to `protocol/` can silently break the wire contract while the unit tests around `EipClient` keep passing.

## Encapsulation status vs CIP general status

- Encapsulation status (in the 24-byte EtherNet/IP header) and CIP general status (inside the CIP response body) are different layers. Both must be checked.
- `send_rr_data_item` checks encapsulation status. CIP-level errors come back as a non-zero general status inside the CIP response and are unwrapped by the caller. Don't conflate the two when surfacing errors.

## Read Tag Fragmented replies repeat the type prefix

Captured on a CompactLogix 5380 (5069-L310ER, firmware 36), route `[1,0]`:

- A plain Read Tag (`0x4C`) of a whole structure larger than one reply answers
  status `0x06` with only the abbreviated type (`A0 02 <handle>`) and no data.
  Nothing is lost by switching to `0x52`; the `0x4C` round trip is simply dry.
- Every Read Tag Fragmented (`0x52`) reply carries the abbreviated type prefix
  (2 bytes, or 4 for `0x02A0` plus the structure handle) followed by up to 492
  data bytes. The request offset counts data bytes only: an offset equal to the
  data length answers the bare prefix with success, and a larger one answers
  extended status `0x2105`.
- An atomic array read with a count that does not fit answers `0x06` with the
  first 492 data bytes present, unlike the whole-structure case above.

`read_tag_fragmented` therefore keeps the first prefix, requires the same
prefix on every later fragment, and advances the offset by data bytes. The
earlier implementation assumed later fragments were raw data; it corrupted the
4 data bytes at each fragment boundary while keeping the total length correct,
so a check of length, or of members away from the boundaries, cannot detect it.
If a firmware ever omits the repeated prefix, the prefix check fails the read
closed rather than returning shifted data. The
test simulator models this format; keep it in step with any new capture.

## Read Modify Write Tag (`0x4E`) does not check the data type

Request: `[0x4E][path words][path][mask size: UINT][OR mask][AND mask]`; the
controller sets the OR bits, keeps only the AND bits, and answers `CE 00 00 00`
(1756-PM020, transcribed in `docs/Logix_5000_Controllers_Data_Access.md`).
Captured on a CompactLogix 5380 (5069-L310ER, firmware 36), route `[1,0]`:

- It works on a DINT, an INT, a SINT and on one packed DWORD of a `BOOL[]`
  addressed by element (element index = DWORD index).
- A mask size larger than the target's size is refused with general status
  `0x03` and nothing changes. A smaller one is accepted and applies to the low
  bytes.
- **The data type is not checked: a 4-byte mask on a REAL changes the float's
  bits** (`0.0` became `3e-45`). On a BOOL, a 1-byte mask is accepted but only
  bit 0 has an effect.

Bit writes therefore keep the read that checks the target is a DINT (or a
packed BOOL DWORD) and use `0x4E` only for the write, which makes the write
atomic against concurrent changes to other bits of the same word. Skipping
that read on the strength of a cached type would let a stale cache flip bits
of a REAL. A controller that answers `0x08` (service not supported) gets the
older whole-word write, and the client remembers that answer; no other error
falls back, so a failed write is never sent twice. The test simulator models
this behaviour, REAL included.

The checking read narrows the risk but does not close it. A whole-word Write
Tag carries its data type, so a controller refuses it with `0x2107` if the
tag became a REAL after the read; `0x4E` carries none. A tag replaced online
(or a route changed by another clone) between the read and the `0x4E` is
therefore written without a type check. The window is one round trip for a
single write; in a batch, every checking read runs before the first packet
is sent. Callers that edit tags online should pause bit writes around the
edit and call `refresh_schema()` afterwards.
