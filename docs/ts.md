# `ts` CLI

Standalone client (no Chrome): requests a shot and saves the PNG; with `--tunnel` it is also the reverse-tunnel agent for URLs only reachable from the caller's network.

## Install

Binaries for `linux-amd64`, `linux-arm64` and `darwin-arm64` are on the [Releases](https://github.com/DorskFR/trickshot/releases) page, with `SHA256SUMS`.

```sh
curl -fsSL -o ts https://github.com/DorskFR/trickshot/releases/latest/download/ts-linux-amd64
chmod +x ts && sudo mv ts /usr/local/bin/
```

## Usage

```sh
ts auth https://shot.example.com <key> prod    # save url+key; name defaults to "default"
ts servers                                      # list (* marks the default)
ts default prod                                 # switch default
ts https://example.com -w 1920 --height 1080 --dpr 2 -o shot.png
ts https://intranet.example/dashboard --tunnel -o shot.png
TRICKSHOT_URL=https://shot.example.com TRICKSHOT_API_KEY=<key> ts https://example.com -o shot.png
```

Credentials resolve from `TRICKSHOT_URL` + `TRICKSHOT_API_KEY` (both set), else `--server <name>`, else the default (or only) server in `~/.config/trickshot/config.json` (mode `0600`, `{"default":"…","servers":{"…":{"url","key"}}}`).

| Flag | Default | Effect |
|---|---|---|
| `<URL>` | | page to render |
| `--server <name>` | default server | named server from the config |
| `--server-url` / `TRICKSHOT_URL` | config | server base URL |
| `--api-key` / `TRICKSHOT_API_KEY` | config | sent as `X-API-Key` |
| `-w`, `--width` | server default | viewport width |
| `--height` | server default | viewport height (`-h` is help) |
| `--dpr`, `--scale` | `1.0` | device pixel ratio |
| `--timeout` | server default | render timeout, seconds |
| `-o`, `--output` | `<host>.png` | output file, `-` for stdout |
| `--tunnel` | off | open a reverse tunnel for this shot |

## Key management

Needs an admin key (`ts auth … <admin-key>`).

```sh
ts keys create --label ci [--role render|admin]   # prints the secret once
ts keys list                                       # id, label, role, created, status
ts keys disable <id>
ts keys enable <id>
ts keys delete <id>
ts keys promote <id>                               # render -> admin
ts keys demote <id>                                # admin -> render
```

A `render` key gets `insufficient permission: needs an admin key`. Disabling or deleting a key closes its tunnels.
