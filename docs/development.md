# Development

## Building the console

The console is a [SvelteRust](https://github.com/chrismoos/svelterust) application in `ui`. Its pages are Svelte components. Its server code is Rust, in the `.rs` files under `ui/src`, and Cargo compiles it into `dimrs-bts`.

The built pages are in `ui/build`, and Cargo embeds them in the binary. Node.js is required only to change the console.

After changing the UI source or `proto/operations.proto`, install Node.js 22 or later and build the console. The build also checks the types and generates the bindings in `ui/src/gen`:

```sh
cd ui
npm ci
npm run build
npm run test:audio
```

Then build the binary with Cargo. Commit `ui/build` and `ui/src/gen` with the source change, because CI fails when they differ from the source.

## Building and testing

These commands run the format check, the build, Clippy and the tests:

```sh
cargo fmt --all -- --check
cargo build --release --workspace --all-targets
cargo clippy --release --workspace --all-targets -- -D warnings
cargo test --release --workspace --all-targets
```

The tests do not require a radio, recordings or a hub. To include SIP, install libre and add `--features dimrs-bts/sip-backend`.

## Browser tests

Run the browser tests from the `ui` directory. `IDEN_TEST_BINARY` specifies the release build of `dimrs-bts` to test:

```sh
IDEN_TEST_BINARY=/absolute/path/to/dimrs-bts npm test
```

The tests start that binary with a temporary configuration and database, and without transmitting. They stop it when they finish. `IDEN_TEST_URL` changes its address, which must be on `127.0.0.1` with a port.

When `IDEN_TEST_BINARY` is not set, the tests use the server that is already running at `IDEN_TEST_URL`. The default is `http://127.0.0.1:8082`. The tests create and delete records, so do not run them against a server with data to keep.

Some tests require a registered phone or a hub. They are skipped until their environment variables are set, and the skip message describes what each test requires.
