# Security

## Target address block

Blocked: RFC1918 (`10/8`, `172.16/12`, `192.168/16`), loopback (`127/8`, `::1`), link-local (`169.254/16` incl. cloud metadata, `fe80::/10`), `0/8`, CGNAT `100.64/10`, `192.0.0/24`, `198.18/15`, multicast, `240/4`, ULA `fc00::/7`, and IPv6 forms embedding a blocked IPv4 (mapped, NAT64, 6to4).

- The submitted URL is resolved up front; any blocked address returns `400`.
- Every connection Chrome makes (redirects, iframes, subresources, fetch, workers, WebSockets) goes through an in-process loopback SOCKS5 egress guard. It resolves the host itself, refuses blocked addresses, and dials the exact address it checked, so DNS rebinding gets no second lookup. Chrome's implicit loopback proxy bypass is off and WebRTC is limited to proxied traffic.

`TRICKSHOT_ALLOW_PRIVATE_TARGETS=true` lifts the block. Tunneled shots skip it: reachability is the tunnel owner's network.

## Chromium sandbox

Chromium runs as uid `65532` with its sandbox on. The sandbox needs unprivileged user namespaces, which the container runtimes' default seccomp profile blocks, so the pod runs with `seccompProfile: Unconfined`; renderers then get Chromium's own seccomp-bpf filter plus user, pid and network namespaces. `TRICKSHOT_CHROME_NO_SANDBOX=true` turns the sandbox off for hosts without user namespaces.

## Abuse limits

Per-client rate limit and 64 KiB body cap: see [api.md](api.md#rate-limiting). Render parameters are bounded (`w`, `h` ≤ 4096, `dpr` ≤ 3, `timeout` ≤ the server cap); `TRICKSHOT_CHROME_MAX_CONCURRENCY` bounds simultaneous renders.
