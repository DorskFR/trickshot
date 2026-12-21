<img src="docs/assets/icon.svg" width="64" height="64" alt="">

# trickshot

Screenshot API: `GET /shot?url=…` renders the page in a warm headless Chromium and returns a PNG.

[![CI](https://github.com/DorskFR/trickshot/actions/workflows/ci.yml/badge.svg)](https://github.com/DorskFR/trickshot/actions/workflows/ci.yml)
[![image](https://img.shields.io/github/v/tag/DorskFR/trickshot?label=ghcr.io)](https://github.com/DorskFR/trickshot/pkgs/container/trickshot)
[![license](https://img.shields.io/github/license/DorskFR/trickshot)](LICENSE)

```console
$ curl -s -H 'X-API-Key: <key>' -o rust.png 'localhost:8900/shot?url=https://www.rust-lang.org/&w=1280&h=800'
$ file rust.png
rust.png: PNG image data, 1280 x 800, 8-bit/color RGB, non-interlaced
```

<img alt="rust-lang.org home page rendered by trickshot at 1280x800" src="docs/assets/hero.png" width="900">

One Chromium process stays up and each shot gets its own browser context, so a request costs a navigation and a capture, not a browser launch. A `ts` CLI requests shots and tunnels them through its own network for private URLs.

## Quick start

```sh
docker run --rm --security-opt seccomp=unconfined -p 8900:8900 \
  -e TRICKSHOT_BOOTSTRAP_ADMIN_KEY=local-key ghcr.io/dorskfr/trickshot:0.9.0
```

```console
$ curl -s localhost:8900/version
{"version":"0.9.0"}
$ curl -s -H 'X-API-Key: local-key' -o example.png 'localhost:8900/shot?url=https://example.com'
```

`seccomp=unconfined` lets Chromium create its own sandbox; see [docs/security.md](docs/security.md).

## Usage

| Request | Result |
|---|---|
| `GET /shot?url=https://example.com&w=1920&h=1080&dpr=2` | 3840x2160 PNG |
| `GET /shot?url=http://169.254.169.254/` | `400` blocked range |
| `GET /shot?url=https://intranet.example/&tunnel=<id>` | rendered through a [reverse tunnel](docs/tunnels.md) |
| `GET /healthz` | `ok`, `503` when Chrome is gone |

```sh
ts auth https://shot.example.com <key>
ts https://example.com -w 1920 --dpr 2 -o shot.png
ts keys create --label ci
```

Full API: [docs/api.md](docs/api.md). CLI: [docs/ts.md](docs/ts.md).

## Configuration

| Variable | Default | Effect |
|---|---|---|
| `TRICKSHOT_BIND` | `0.0.0.0:8900` | listen address |
| `TRICKSHOT_KEYS_FILE` | `/data/keys.json` | hashed API-key store |
| `TRICKSHOT_BOOTSTRAP_ADMIN_KEY` | unset | first admin key; unset mints one and logs it once |
| `TRICKSHOT_CHROME_MAX_CONCURRENCY` | `4` | simultaneous renders |
| `TRICKSHOT_RENDER_TIMEOUT_SECS` | `60` | per-shot cap |
| `TRICKSHOT_RATE_LIMIT_PER_SEC` / `_BURST` | `2` / `20` | per-client token bucket, `0` disables |
| `TRICKSHOT_TRUST_X_FORWARDED_FOR` | `false` | key the limit on the last `X-Forwarded-For` hop |
| `TRICKSHOT_ALLOW_PRIVATE_TARGETS` | `false` | allow private and reserved addresses |
| `RUST_LOG` | `info` | log filter; `chromiumoxide::handler` is held at `error` unless `RUST_LOG` names it |

All variables: [.env.example](.env.example).

## Limitations

- PNG only, viewport-sized (no full-page capture).
- Width and height ≤ 4096 px, `dpr` ≤ 3.
- Needs unprivileged user namespaces for the Chromium sandbox, or `TRICKSHOT_CHROME_NO_SANDBOX=true`.

## Development

```sh
git clone https://github.com/DorskFR/trickshot && cd trickshot
make fmt lint test
make run
```

More in [docs/development.md](docs/development.md).

## License

[MIT](LICENSE)
