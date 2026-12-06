# Reverse tunnels

For URLs only reachable on a VPN or private network, a requester with that reachability opens a tunnel that Chrome then uses as its proxy.

```
ts --tunnel ──wss──> /tunnel ──> per-tunnel loopback SOCKS5 ──> Chrome context
     │                                                              │
     └── dials the private URL on its own network <── tunneled TCP <┘
```

1. The agent (`ts --tunnel`) opens a WebSocket to `GET /tunnel` with its API key. The server binds a loopback SOCKS5 listener and sends `{"tunnel_id":"…"}` as the first text frame.
2. `GET /shot?url=https://intranet.example/&tunnel=<id>` renders in a browser context whose proxy is that listener. Chrome resolves DNS at the proxy, so private hostnames resolve on the requester's side.

| Rule | |
|---|---|
| Lifetime | tied to the WebSocket; closes on drop or after `TRICKSHOT_TUNNEL_IDLE_SECS` idle |
| Cap | `TRICKSHOT_MAX_TUNNELS` concurrent tunnels |
| Ownership | only the opening key may use it; others get `404`. Revoking the key closes it |
| Exposure | SOCKS listener binds loopback only |
| Logging | the id is a bearer capability: the server logs a short hash, `ts` never prints it |

The wire protocol (text hello, then binary `[op][stream_id]` frames multiplexing TCP streams) is documented at the top of `crates/trickshot-server/src/tunnel.rs`.
