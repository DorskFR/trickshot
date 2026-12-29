# Development

```sh
make fmt lint test     # nightly rustfmt, clippy -D warnings, cargo test
make run               # needs a Chrome/Chromium binary (TRICKSHOT_CHROME_BIN or auto-detect)
make image/build       # ghcr.io/dorskfr/trickshot:<Cargo.toml version>
```

Configuration is environment-only; every variable is listed in `.env.example`.

Real-browser end-to-end test (egress guard, teardown, liveness):

```sh
TRICKSHOT_TEST_CHROME=/path/to/chromium cargo test -p trickshot -- --ignored
```

The checks at a commit (fmt + clippy) and a push (tests) are listed in `kihon.toml`; [kihon](https://github.com/DorskFR/kihon) runs them.

## README hero

`docs/assets/hero.png` is a real `/shot` of a public page, regenerated against a running server:

```sh
docker run -d --rm --name ts-hero --security-opt seccomp=unconfined -p 8900:8900 \
  -e TRICKSHOT_BOOTSTRAP_ADMIN_KEY=local-key ghcr.io/dorskfr/trickshot:<version>
docs/assets/hero.sh http://localhost:8900 local-key
docker stop ts-hero
```
