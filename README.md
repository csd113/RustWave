# RustWave

RustWave is a **multi-application mesh network coordinator in development**. Its goal is to let applications exchange data through one local gateway while RustWave handles the choice of wireless transport.

Today the gateway can turn a file into an AFSK WAV, forward it to an external Broadcaster, and queue files recovered from incoming WAVs. RustChan can use the same gateway through its ChanNet integration. You can also encode and decode files entirely offline.

**Audio is the first working transport.** Bluetooth Low Energy (BLE) is planned as the second. Peer identity, discovery, mesh routing, delivery guarantees, authentication and encryption are future work. RustWave does not operate radio hardware or transmit over the air by itself.

## Build and run

Install [Rust with rustup](https://rustup.rs/) and a native build toolchain. This checkout pins Rust **1.101.0** and uses the **2024** language and formatting editions. The desktop interface uses OpenGL. On Debian or Ubuntu the build also needs `pkg-config`, `libssl-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, `libxkbcommon-dev`, `libfontconfig-dev` and `libfreetype-dev`.

```sh
git clone --branch indev-baofeng-implement https://github.com/csd113/RustWave.git
cd RustWave
cargo build --locked --release
./target/release/rustwave-cli --help
```

To put the same executable on your Cargo bin path, run `cargo install --locked --path .`. The examples below use the installed name. On Windows the executable is `rustwave-cli.exe`.

### Try a file round trip

```sh
printf 'Hello from RustWave\n' > message.txt
rustwave-cli encode -i message.txt -o signal.wav
rustwave-cli decode -i signal.wav -o recovered.txt
cmp message.txt recovered.txt
```

Without `-o`, decoding restores the embedded filename beside the WAV. Automatic restore requires a single safe filename and refuses to overwrite an existing file. Choose an explicit output path to replace a file intentionally.

Run `rustwave-cli gui` or `rustwave-cli --gui` to open the drag-and-drop window. Dropping a WAV decodes it. Dropping another file writes `<stem>_encoded.wav`. The GUI saves both kinds of output beside the executable, so that directory must be writable.

## Local application gateway

Run `rustwave-cli serve` for the full HTTP API. The default listener is `127.0.0.1:7071`. To change it for one run, use `rustwave-cli serve --bind 127.0.0.1:8080`. GUI mode starts a background listener with only the broadcast and ChanNet routes. Use different addresses if you run both modes at once.

The API has permissive CORS and no authentication. Keep it on a trusted loopback interface. Multiple callers share one in-memory queue. Reading an incoming file removes it for all callers, and stopping the process discards pending files.

| Method and path | What it does | Mode |
| --- | --- | --- |
| `GET /wave/status` | Reports service, codec and package version | Serve |
| `POST /wave/encode` | Returns an uploaded file as `audio/wav` | Serve |
| `POST /wave/decode` | Returns the original bytes and filename from a WAV | Serve |
| `GET /broadcast/status` | Probes Broadcaster and ChanNet and reports queue depth and limit | Both |
| `POST /broadcast/transmit` | Encodes an upload and posts a WAV to Broadcaster | Both |
| `POST /broadcast/receive` | Decodes an uploaded WAV and enqueues its payload | Both |
| `GET /broadcast/incoming` | Takes the oldest payload as `snapshot.zip` or returns `{"status":"empty"}` | Both |
| `POST /chan/request` | Sends a JSON command to ChanNet and forwards its ZIP response as a WAV to Broadcaster | Both |

In a second terminal, try the codec endpoints without any other services running.

```sh
base=http://127.0.0.1:7071
curl -fsS "$base/wave/status"
curl -fsS -F 'file=@message.txt' "$base/wave/encode" -o upload.wav
curl -fsS -F 'file=@upload.wav' "$base/wave/decode" -o downloaded.txt
cmp message.txt downloaded.txt
```

Send the file as the first multipart field. Empty uploads are rejected. The request middleware caps bodies at 10 MiB and Axum's extractors apply their own default 2 MiB limit. Start small because one payload byte becomes 588 bytes of PCM before framing and silence.

### RustChan and Broadcaster

RustChan can post a snapshot to `/broadcast/transmit` and poll `/broadcast/incoming` for received snapshots. A receiving application supplies the WAV through `/broadcast/receive`. When the queue is full the gateway returns HTTP 503 with `QUEUE_FULL`.

For a command-driven export, the gateway forwards a [typed command](src/gateway/applications/channet.rs) to the paired node's `/chan/command`. It wraps the returned bytes as `channet_payload.zip` and sends a multipart `file` to the configured Broadcaster. A successful response confirms that Broadcaster accepted the WAV. It carries no acknowledgement from a remote peer.

| Environment variable | Default | Purpose |
| --- | --- | --- |
| `RUSTWAVE_BIND` | `127.0.0.1:7071` | Listener address, overridden by `serve --bind` |
| `RUSTWAVE_BROADCASTER_URL` | `http://localhost:9090` | Exact upload and status URL |
| `RUSTWAVE_CHANNET_URL` | `http://localhost:7070` | Base URL for `/chan/status` and `/chan/command` |
| `RUSTWAVE_QUEUE_DEPTH` | `256` | Maximum number of queued files |
| `RUSTWAVE_LOG` | `info` | Console filter, for example `rustwave=debug` |

The executable also writes daily JSON logs beside itself when that directory is writable.

## Architecture

One executable, `rustwave-cli`, dispatches to the CLI, daemon or GUI. The shared `rustwave` library owns the gateway and transport code. The [source tree](docs/RustWave-tree-annotated.txt) contains only working modules. Planned components are marked below.

```text
src/
├── main.rs                         executable entry point
├── lib.rs                          shared library and compatible exports
├── interface/                      cli, daemon, gui, logging
├── gateway/
│   ├── api/                        Axum routes, responses and errors
│   ├── applications/               ChanNet and Broadcaster clients
│   ├── channels.rs                 payload handoff to the audio transport
│   ├── state.rs, errors.rs          shared gateway state and failures
│   └── events                      planned
├── storage/                        in-memory queue and configuration
├── transports/
│   ├── audio/                      encoder, decoder, framing, wav, configuration
│   └── bluetooth                   planned BLE transport
└── core/                           planned identity, discovery, routing,
                                    delivery and security
```

HTTP handlers accept files and commands. The channel adapter runs codec work on blocking workers, and the audio code has no dependency on Axum, RustChan or Broadcaster. Future wireless transports can sit alongside audio behind this boundary. The existing `/wave/*` endpoints remain audio-specific.

The audio transport uses continuous-phase tones at 1,200 Hz and 2,200 Hz, 1,200 baud and 44,100 Hz mono 16-bit PCM. A frame contains 24 preamble bytes, a two-byte sync word, a length-prefixed UTF-8 filename, a length-prefixed payload and CRC-16/CCITT. The Goertzel decoder searches bit alignments and checks the CRC. The checksum detects corruption and provides no authentication.

### Shared library

The original top-level codec calls remain available. Run `cargo doc --locked --no-deps --open` for the Rust API.

```rust
use rustwave::{decode_file, encode_file};

fn main() -> Result<(), String> {
    encode_file("message.txt", "signal.wav")?;
    decode_file("signal.wav", Some("recovered.txt".into()))?;
    Ok(())
}
```

## Development checks

Install the dependency checkers with `cargo install --locked cargo-deny cargo-audit`. Run the following from the repository root.

```sh
cargo fmt --all --check
cargo check --locked --workspace --all-targets --all-features
cargo clippy --locked --workspace --all-targets --all-features -- \
  -D warnings -D clippy::all -D clippy::pedantic -D clippy::nursery -D clippy::cargo
cargo test --locked --workspace --all-features
cargo audit --deny yanked
cargo deny --locked --all-features check -D warnings
git diff --check
```

[Cargo.toml](Cargo.toml) also denies selected reliability lints, including unchecked indexing, panic shortcuts and unfinished code. Review [duplicate dependency constraints](clippy.toml) and [the licensing and advisory policy](deny.toml) whenever changing the lockfile. Cargo Audit also reports maintenance notices from transitive packages. The Unix accessibility backend currently depends on the zbus 5 family, including the unmaintained standalone crates `zbus_names`, `zvariant` and `zvariant_derive`.

## License and acknowledgements

[MIT](LICENSE) © 2026 csd113.

RustWave builds on [hound](https://github.com/ruuda/hound) for WAV I/O, [clap](https://github.com/clap-rs/clap) for commands, [eframe and egui](https://github.com/emilk/egui) for the desktop, and [Axum and Tokio](https://github.com/tokio-rs/axum) for the gateway. The audio design uses the Bell 202 tone pair and the Goertzel algorithm. [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) checks the dependency policy.

The [HAMNET-RELAY roadmap](docs/hamnet-relay-build-roadmap.md) records earlier radio integration plans. Its hardware and mesh milestones are proposals.
