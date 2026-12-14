//! Read-only round-trip and latency bench against a real controller.
//!
//! Every CIP request travels in one encapsulation `SendRRData` (`0x006F`)
//! frame, so the bench wraps the TCP stream, counts those frames, and reports
//! CIP round trips per call next to p50/p95 latency for each call shape.
//!
//! The bench never writes. It pauses after every `BENCH_BURST` requests
//! (default 150) for `BENCH_PAUSE_SECS` (default 20) so a production controller
//! is not flooded; pauses happen between calls and do not enter the latency.
//!
//! Tag names come from the environment so no controller-specific name is baked in:
//!
//! | Variable | Call shape | Example |
//! |---|---|---|
//! | `BENCH_DINT` | `read_tag` of a scalar | `MyDint` |
//! | `BENCH_ARRAY_ELEMENT` | `read_tag` of a top-level array element | `MyDintArray[5]` |
//! | `BENCH_MEMBER_ELEMENT` | `read_tag` of an array element inside a UDT | `MyUdt.Values[3]` |
//! | `BENCH_RANGE` | `read_array_range` as `name:start:count` (repeatable with `;`) | `MyRealArray:0:100` |
//! | `BENCH_LARGE_UDT` | `read_tag` of a structure larger than one reply | `MyLargeUdt` |
//! | `BENCH_BATCH` | `execute_batch` reads, comma-separated | `A[0],B[1],C[2]` |
//!
//! `BENCH_NO_ROUTE=1` connects without a route path (as `EipClient::connect`
//! does). `BENCH_VERIFY_RANGE=name:start:count` first compares
//! `read_array_range` with element-by-element `read_tag` reads of the same range.
//!
//! `BENCH_DECLARE=name=bool;other=ordinary` declares array kinds with
//! `declare_array_kind` (re-declared after every refresh), so cold reads can
//! skip the type probe.
//!
//! Cold calls run right after `refresh_schema()`, which clears the array-kind
//! cache, so they pay any type probe; warm calls reuse it.
//!
//! ```text
//! TEST_PLC_ADDRESS=10.0.0.10:44818 TEST_PLC_SLOT=0 BENCH_ITERATIONS=30 \
//!   BENCH_DINT=MyDint BENCH_RANGE="MyRealArray:0:100" \
//!   cargo run --release --example round_trip_bench -- --json out.json
//! ```

use rust_ethernet_ip::{ArrayKind, BatchOperation, EipClient, RoutePath};
use serde::Serialize;
use std::env;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;

const SEND_RR_DATA: u16 = 0x006F;
const ENCAP_HEADER_LEN: usize = 24;

type BoxError = Box<dyn std::error::Error>;

/// TCP stream that counts outgoing `SendRRData` encapsulation frames.
struct CountingStream {
    inner: TcpStream,
    pending: Vec<u8>,
    send_rr_frames: Arc<AtomicU64>,
}

impl CountingStream {
    fn record(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
        while self.pending.len() >= ENCAP_HEADER_LEN {
            let command = u16::from_le_bytes([self.pending[0], self.pending[1]]);
            let length = u16::from_le_bytes([self.pending[2], self.pending[3]]) as usize;
            if self.pending.len() < ENCAP_HEADER_LEN + length {
                break;
            }
            if command == SEND_RR_DATA {
                self.send_rr_frames.fetch_add(1, Ordering::Relaxed);
            }
            self.pending.drain(..ENCAP_HEADER_LEN + length);
        }
    }
}

impl AsyncRead for CountingStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl AsyncWrite for CountingStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let poll = Pin::new(&mut self.inner).poll_write(cx, buf);
        if let Poll::Ready(Ok(written)) = poll {
            self.record(&buf[..written]);
        }
        poll
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[derive(Debug, Serialize)]
struct ShapeResult {
    shape: String,
    target: String,
    mode: &'static str,
    calls: usize,
    round_trips_min: u64,
    round_trips_max: u64,
    round_trips_mean: f64,
    latency_p50_ms: f64,
    latency_p95_ms: f64,
    errors: usize,
}

struct Bench {
    client: EipClient,
    frames: Arc<AtomicU64>,
    burst: u64,
    pause: Duration,
    since_pause: u64,
    iterations: usize,
    declarations: Vec<(String, ArrayKind)>,
    results: Vec<ShapeResult>,
}

#[derive(Clone)]
enum Call {
    Read(String),
    Range(String, u32, u32),
    Batch(Vec<String>),
}

impl Bench {
    async fn pace(&mut self) {
        if self.since_pause >= self.burst {
            eprintln!(
                "[bench] pausing {:?} after {} requests",
                self.pause, self.since_pause
            );
            tokio::time::sleep(self.pause).await;
            self.since_pause = 0;
        }
    }

    /// Runs one call, returning (round trips, elapsed, ok).
    async fn run_once(&mut self, call: &Call) -> (u64, Duration, bool) {
        self.pace().await;
        let before = self.frames.load(Ordering::Relaxed);
        let start = Instant::now();
        let ok = match call {
            Call::Read(tag) => self.client.read_tag(tag).await.is_ok(),
            Call::Range(tag, start_index, count) => self
                .client
                .read_array_range(tag, *start_index, *count)
                .await
                .is_ok(),
            Call::Batch(tags) => {
                let operations: Vec<BatchOperation> = tags
                    .iter()
                    .map(|tag_name| BatchOperation::Read {
                        tag_name: tag_name.clone(),
                    })
                    .collect();
                match self.client.execute_batch(&operations).await {
                    Ok(results) => results.iter().all(|result| result.result.is_ok()),
                    Err(_) => false,
                }
            }
        };
        let elapsed = start.elapsed();
        let round_trips = self.frames.load(Ordering::Relaxed) - before;
        self.since_pause += round_trips;
        (round_trips, elapsed, ok)
    }

    async fn measure(&mut self, shape: &str, target: &str, call: Call, cold: bool) {
        let mut round_trips = Vec::with_capacity(self.iterations);
        let mut latencies = Vec::with_capacity(self.iterations);
        let mut errors = 0;
        for _ in 0..self.iterations {
            if cold {
                self.client.refresh_schema().await;
                for (array_path, kind) in &self.declarations {
                    self.client.declare_array_kind(array_path, *kind);
                }
            }
            let (trips, elapsed, ok) = self.run_once(&call).await;
            round_trips.push(trips);
            latencies.push(elapsed.as_secs_f64() * 1000.0);
            errors += usize::from(!ok);
        }
        latencies.sort_by(f64::total_cmp);
        let percentile = |p: f64| {
            let index = ((latencies.len() as f64 - 1.0) * p).round() as usize;
            latencies.get(index).copied().unwrap_or(0.0)
        };
        let result = ShapeResult {
            shape: shape.to_string(),
            target: target.to_string(),
            mode: if cold { "cold" } else { "warm" },
            calls: round_trips.len(),
            round_trips_min: round_trips.iter().copied().min().unwrap_or(0),
            round_trips_max: round_trips.iter().copied().max().unwrap_or(0),
            round_trips_mean: round_trips.iter().sum::<u64>() as f64
                / round_trips.len().max(1) as f64,
            latency_p50_ms: percentile(0.50),
            latency_p95_ms: percentile(0.95),
            errors,
        };
        println!(
            "{:<16} {:<5} {:>3} calls  RTT/call {:>5.2} (min {}, max {})  p50 {:>7.2} ms  p95 {:>7.2} ms  errors {}  [{}]",
            result.shape,
            result.mode,
            result.calls,
            result.round_trips_mean,
            result.round_trips_min,
            result.round_trips_max,
            result.latency_p50_ms,
            result.latency_p95_ms,
            result.errors,
            result.target
        );
        self.results.push(result);
    }
}

/// Parses `name:start:count`, splitting from the right because program-scoped
/// names contain ':' themselves.
fn parse_range(spec: &str) -> Result<(String, u32, u32), BoxError> {
    let parts: Vec<&str> = spec.rsplitn(3, ':').collect();
    let [count, start, name] = parts.as_slice() else {
        return Err(format!("range '{spec}' is not name:start:count").into());
    };
    Ok((name.to_string(), start.parse()?, count.parse()?))
}

/// Parses `name=bool;name=ordinary` array-kind declarations.
fn parse_declarations(spec: &str) -> Result<Vec<(String, ArrayKind)>, BoxError> {
    spec.split(';')
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let (name, kind) = entry
                .rsplit_once('=')
                .ok_or_else(|| format!("declaration '{entry}' is not name=bool|ordinary"))?;
            let kind = match kind {
                "bool" => ArrayKind::PackedBool,
                "ordinary" => ArrayKind::Ordinary,
                other => return Err(format!("unknown array kind '{other}'").into()),
            };
            Ok((name.to_string(), kind))
        })
        .collect()
}

fn env_or(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_string())
}

fn env_number<T: std::str::FromStr>(name: &str, default: T) -> T {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    let address = env_or("TEST_PLC_ADDRESS", "192.168.0.1:44818");
    let slot: u8 = env_number("TEST_PLC_SLOT", 0);
    let json_path = env::args().skip_while(|arg| arg != "--json").nth(1);

    let frames = Arc::new(AtomicU64::new(0));
    let stream = CountingStream {
        inner: TcpStream::connect(&address).await?,
        pending: Vec::new(),
        send_rr_frames: Arc::clone(&frames),
    };
    let route = if env::var("BENCH_NO_ROUTE").is_ok() {
        None
    } else {
        Some(RoutePath::new().add_slot(slot))
    };
    let mut client = EipClient::connect_with_stream(stream, route).await?;

    if let Ok(spec) = env::var("BENCH_VERIFY_RANGE") {
        let (name, start, count) = parse_range(&spec)?;
        let range = client.read_array_range(&name, start, count).await?;
        let mut differences = 0;
        for (offset, value) in range.iter().enumerate() {
            let element = client
                .read_tag(&format!("{name}[{}]", start + offset as u32))
                .await?;
            if &element != value {
                differences += 1;
                println!(
                    "  {name}[{}]: range {value:?}, element {element:?}",
                    start + offset as u32
                );
            }
        }
        let distinct = range
            .iter()
            .map(|value| format!("{value:?}"))
            .collect::<std::collections::HashSet<_>>()
            .len();
        println!(
            "verify {spec}: {} values, {differences} differ from element reads, {distinct} distinct values",
            range.len()
        );
        tokio::time::sleep(Duration::from_secs(env_number("BENCH_PAUSE_SECS", 20))).await;
    }

    let mut bench = Bench {
        client,
        frames,
        burst: env_number("BENCH_BURST", 150),
        pause: Duration::from_secs(env_number("BENCH_PAUSE_SECS", 20)),
        since_pause: 0,
        iterations: env_number("BENCH_ITERATIONS", 30),
        declarations: parse_declarations(&env_or("BENCH_DECLARE", ""))?,
        results: Vec::new(),
    };
    for (array_path, kind) in &bench.declarations {
        bench.client.declare_array_kind(array_path, *kind);
    }

    for (variable, shape) in [
        ("BENCH_DINT", "scalar"),
        ("BENCH_ARRAY_ELEMENT", "array_element"),
        ("BENCH_MEMBER_ELEMENT", "member_element"),
        ("BENCH_LARGE_UDT", "large_udt"),
    ] {
        if let Ok(tag) = env::var(variable) {
            let call = Call::Read(tag.clone());
            bench.measure(shape, &tag, call.clone(), true).await;
            bench.measure(shape, &tag, call, false).await;
        }
    }
    if let Ok(ranges) = env::var("BENCH_RANGE") {
        for spec in ranges.split(';').filter(|spec| !spec.is_empty()) {
            let (name, start, count) = parse_range(spec)?;
            let call = Call::Range(name, start, count);
            bench.measure("array_range", spec, call.clone(), true).await;
            bench.measure("array_range", spec, call, false).await;
        }
    }
    if let Ok(list) = env::var("BENCH_BATCH") {
        let tags: Vec<String> = list.split(',').map(str::to_string).collect();
        let call = Call::Batch(tags);
        bench.measure("batch", &list, call.clone(), true).await;
        bench.measure("batch", &list, call, false).await;
    }

    if let Some(path) = json_path {
        std::fs::write(&path, serde_json::to_string_pretty(&bench.results)?)?;
        eprintln!("[bench] wrote {path}");
    }
    Ok(())
}
