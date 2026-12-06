# HTTP API

| Route | Auth | Returns |
|---|---|---|
| `GET /shot?url=<URL>` | key | `image/png` of the rendered page |
| `GET /tunnel` | key | WebSocket upgrade; opens a [reverse tunnel](tunnels.md) |
| `POST/GET /admin/keys`, `…/{id}/disable\|enable\|role`, `DELETE …/{id}` | admin key | key management |
| `GET /health`, `GET /healthz` | none | `ok`, or `503` once Chrome stops answering over CDP |
| `GET /version` | none | `{"version":"x.y.z"}` |

## `/shot` parameters

| Param | Aliases | Default | Range |
|---|---|---|---|
| `url` | | required | `http` / `https` |
| `width` | `w` | `TRICKSHOT_DEFAULT_WIDTH` | `1..=4096` px |
| `height` | `h` | `TRICKSHOT_DEFAULT_HEIGHT` | `1..=4096` px |
| `scale` | `dpr` | `1.0` | `0.5..=3` |
| `timeout` | | `TRICKSHOT_RENDER_TIMEOUT_SECS` | at most that value, seconds |
| `tunnel` | | | id of an open reverse tunnel owned by the same key |

Out-of-range values return `400`.

## Authentication

A key is read from, in order: `X-API-Key: <key>`, `Authorization: Bearer <key>`, or the `api_key` / `apiKey` query parameter. Missing or invalid key: `401` with a JSON body. Keys are stored as SHA-256 hashes; the matched key id, label and role are logged per request.

Keys live in `TRICKSHOT_KEYS_FILE` (default `/data/keys.json`), hot-reloaded on change and on `SIGHUP`.

| Role | `/shot`, `/tunnel` | `/admin/keys…` |
|---|---|---|
| `render` (default) | yes | `403 insufficient permission` |
| `admin` | yes | yes |

### First admin key

On startup with no enabled admin key, the server seeds one: the value of `TRICKSHOT_BOOTSTRAP_ADMIN_KEY` if set, otherwise a minted key whose secret is logged once (`Save this secret now (shown once): …`). Further management goes through [`ts keys`](ts.md#key-management).

## Rate limiting

Every route except `/health`, `/healthz` and `/version` shares a per-client token bucket: `TRICKSHOT_RATE_LIMIT_PER_SEC` (default `2`, `0` disables) refill, `TRICKSHOT_RATE_LIMIT_BURST` (default `20`) capacity. It runs before authentication. Over the limit:

```
HTTP/1.1 429 Too Many Requests
retry-after: 1

{"error":"rate limited"}
```

The client is the socket peer, or the last `X-Forwarded-For` hop with `TRICKSHOT_TRUST_X_FORWARDED_FOR=true` (only behind a proxy that appends it). IPv6 clients share a bucket per /64.

Request bodies are capped at 64 KiB (`413`).

## Errors

All errors are JSON: `{"error":"<message>"}`.

| Status | Cause |
|---|---|
| `400` | bad parameter, blocked target address |
| `401` / `403` | missing or invalid key / non-admin key on an admin route |
| `404` | unknown tunnel or one owned by another key |
| `413` | body over 64 KiB |
| `429` | rate limited |
| `502` | render failed |
| `504` | render timed out |
