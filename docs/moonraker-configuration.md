# Moonraker configuration

LayerCove stores one Moonraker origin per Moonraker printer. Creating a printer
requires `printers:create` and probes `GET /server/info` before saving. A failed
probe leaves no printer or credential row behind.

## Configuration

`moonraker_config` accepts:

- `base_url`: HTTP(S) origin only, with no credentials, path, query, or fragment.
- `api_key`: sent as `X-Api-Key`.
- `authorization`: sent as `Authorization`.
- `tls_verify` is optional and accepts only `true`. Existing rows with `false` also use certificate verification.
- `websocket_url_override`: optional WS(S) endpoint on the same host and effective
  port as `base_url`. HTTPS origins require WSS; HTTP origins may use WS.

`api_key` and `authorization` are mutually exclusive. Credentials are encrypted
at rest and responses expose only `api_key_configured` or
`authorization_configured`.

HTTPS, secure WebSockets and Moonraker camera discovery verify the printer
certificate and hostname. For a private CA or a self-signed certificate,
install the trusted issuer or certificate in the trust store used by the
LayerCove service. On Linux you can set `SSL_CERT_FILE` to a PEM bundle that
includes the normal system roots as well as your local CA. Use the hostname
or IP address listed in the printer certificate.

## Connection test

Call:

```text
POST /api/v1/printers/{printer_id}/test-connection
```

The endpoint requires `printers:update`, uses only stored configuration, and
returns a safe success or failure message. It accepts no URL, credential, or
request target. Updating a Moonraker config saves the update without probing;
call this endpoint afterward to validate the stored values.

## Connection diagnostics

From the System page, run Connection Diagnostic for a saved printer. This
requires `printers:read`. For Moonraker, LayerCove checks the saved API
configuration with a read-only `GET /server/info` and reports Klipper status
from normalized live telemetry. Missing, disconnected, stale, or unknown
telemetry is reported as unavailable; a reported Klipper error fails that
check. Passing checks confirm connectivity and available status, not print
readiness. The support diagnostic snapshot uses the same checks and sanitizes
sensitive values. Bambu printers keep their existing connection checks.

## Live status

LayerCove opens one backend-owned WebSocket per active Moonraker printer. It
queries initial printer objects, subscribes to live changes, and forwards only
normalized status through LayerCove's existing frontend event stream. Browsers
never connect to Moonraker and raw provider payloads remain server-internal.

Disconnects retry at 1, 2, 4, 8, 16, then 30 seconds with bounded positive
jitter. A connection stable for 30 seconds resets that sequence. Shutdown
cancels and closes the owned task and socket. Initial query and subscription
responses, DNS, and handshake are bounded. WebSocket heartbeat pings detect a
silent peer and reconnect, while a healthy quiet printer stays connected. A
stalled Moonraker does not block reconnect forever.

## Upload and controls

`POST /api/v1/printers/{printer_id}/moonraker/upload-gcode` accepts one
multipart `file` and optional `start` form field. It requires `printers:files`,
accepts only a single `.gcode` basename, streams at most 4 GiB to Moonraker's
`gcodes` root, and returns Moonraker's `item.path`. `start=true` starts that
returned path. Uploads and print commands are never retried automatically.
The API rejects an oversized request with HTTP 413 while reading ingress,
including chunked requests without `Content-Length`, before multipart parsing
can spool the complete body. A second 4 GiB limit remains on the outbound file
stream. Upload transfer time has a separate four-hour wall-clock ceiling;
normal commands retain the 10-second request deadline.

Pause, resume, and cancel use Moonraker's dedicated print endpoints only when
the normalized state permits them. Emergency stop is separate:

```text
POST /api/v1/printers/{printer_id}/emergency-stop
{"confirmed": true}
```

It requires `printers:control`, calls only Moonraker's immediate
`/printer/emergency_stop` endpoint, and never sends `M112` through a generic
G-code path. Validate this only with a supervised hardware procedure.

## Spoolman usage accounting

Moonraker printers can use an external Spoolman instance configured in LayerCove's
filament settings. Each Moonraker printer has an explicit accounting owner:

- **Moonraker/external** (default): Moonraker, Klipper macros, or another integration
  records consumption. LayerCove records queue, history, and archive lifecycle but
  sends no Spoolman usage writes.
- **LayerCove**: select one active Spoolman spool in the printer settings. LayerCove
  records the sliced G-code's estimated grams on completion and scales that estimate
  by the last known progress for failed or cancelled jobs.

Enable only one writer. If Moonraker-side tracking and LayerCove accounting are both
enabled, the same job can be charged twice. LayerCove mode currently supports one
selected spool for a single active tool; ERCF/AFC, multi-extruder attribution, and
automatic spool switching are not inferred from AMS fields.

To verify ownership, record the selected spool's consumed amount, complete one small
job, and confirm it changes exactly once. Repeat with a cancelled job and verify only
the bounded progress-scaled estimate is recorded. In external-owner mode, LayerCove
must not change the spool.

External Spoolman instances remain supported. To run the optional bundled
Spoolman service instead, see
[UPDATING.md](../UPDATING.md#optional-bundled-spoolman).

## Network policy

- Private and LAN addresses are allowed.
- Loopback, link-local, cloud metadata, multicast, and unspecified addresses
  are blocked, including blocked addresses returned by DNS.
- The HTTP connection is pinned to an approved DNS result and verifies the
  connected peer.
- Redirects and environment proxies are disabled.
- Each request has one 10-second wall-clock deadline covering DNS resolution,
  all peer connection attempts, response headers, and the response body.
- Response bodies are limited to 64 KiB.
- LayerCove exposes no generic Moonraker proxy or arbitrary G-code endpoint.
