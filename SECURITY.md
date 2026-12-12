# Security policy

## Reporting a vulnerability

Do not report vulnerabilities in public issues, pull requests, or discussions.

Report them privately through GitHub: open the repository's [Security tab](https://github.com/Timpan4/layercove/security) and choose **Report a vulnerability**. Include:

- a description of the vulnerability and its impact;
- steps to reproduce;
- the affected LayerCove version or commit;
- a suggested fix, if you have one.

Reports are handled on a best-effort basis with no guaranteed response time. Reporters are credited in the fix's release notes unless they ask not to be.

## Supported versions

Only the latest published image (`ghcr.io/timpan4/layercove:latest`) and the `main` branch receive security fixes. Update before reporting an issue you found on an older build.

## Scope

In scope:

- authentication or authorization bypass;
- remote code execution;
- SQL injection;
- cross-site scripting (XSS) and cross-site request forgery (CSRF);
- sensitive data exposure;
- insecure direct object references.

Out of scope:

- vulnerabilities in dependencies (report them to that project);
- social engineering;
- denial of service;
- attacks that need physical access to the server or printers.

## Deployment guidance

### Network

LayerCove talks to Bambu printers on the local network over MQTT over TLS (port 8883) and FTPS (port 990).

Moonraker support assumes an administrator-configured, trusted printer origin. LayerCove makes backend HTTP and WebSocket connections to that origin, so adding a Moonraker printer grants LayerCove access to that printer's control API. Only administrators should create or edit printer connections.

Moonraker connections enforce these boundaries:

- Only credential-free `http://` or `https://` origins are accepted. API keys and authorization values are stored separately and encrypted at rest. Over `http://`, the API key or authorization header crosses the network in cleartext; use `https://` when you configure credentials.
- DNS is resolved for each connection and the socket is pinned to an approved result. Loopback, link-local, multicast, unspecified, and known cloud metadata addresses are rejected. Private LAN and VPN addresses are allowed because they are the supported deployment topology.
- HTTP and WebSocket redirects are rejected. Configure the final Moonraker origin directly.
- Proxy environment variables are ignored for printer traffic. Connections have bounded timeouts and response sizes. Uploads accept only safe `.gcode` names and are size-bounded.
- TLS certificate verification is on by default for each printer. For a private certificate authority, install its CA certificate in the LayerCove host or container trust store. Disabling verification is a per-printer fallback for a trusted network only.
- Moonraker credentials are omitted from printer API responses and scrubbed from logs and support bundles. Redact exported diagnostics before publishing them anyway.
- Upload/start, pause, resume, cancel, and emergency stop require printer permissions. Emergency stop also requires an explicit confirmation payload. LayerCove exposes no generic G-code console, shell, or URL proxy.

See [docs/moonraker-configuration.md](docs/moonraker-configuration.md) for the full connection policy.

### Remote access and reverse proxies

Keep LayerCove and Moonraker on a trusted LAN or a private overlay such as Tailscale. For remote browser access, put LayerCove behind an authenticated HTTPS boundary such as a reverse proxy with authentication or Cloudflare Access. Never publish Moonraker directly. A tunnel alone is not application authorization.

The optional Tailscale certificate integration in `docker-compose.yml` mounts the host's `tailscaled` socket into the LayerCove container. That socket gives the container full control of the host's Tailscale daemon, including logging the node out, changing routes and exit nodes, and enabling Tailscale SSH or Funnel. Leave the mount commented out unless you accept that trust, and treat a compromise of the container as a compromise of the host's tailnet identity.

Enable LayerCove authentication before any untrusted client can reach it. Grant printer-control and printer-file permissions only to users allowed to move, heat, start, or stop hardware. Keep Moonraker API keys and long-lived LayerCove tokens out of URLs, browser-visible configuration, proxy logs, and support tickets.

LayerCove ignores forwarded client-address headers unless `TRUSTED_PROXY_IPS` lists the direct proxy peers. Set it to the proxy addresses that actually connect to LayerCove, not to client networks or a broad subnet. LayerCove then reads `X-Forwarded-For` from right to left and uses the first address that is not a trusted proxy. Configure the proxy to set forwarded headers consistently, and make sure clients cannot bypass the proxy.

A public reverse proxy does not make printer protocols safe on the internet. Keep LayerCove-to-printer traffic on the trusted LAN or VPN, restrict routes and firewall rules to the required destinations, and protect backups, which contain encrypted credentials and application data. Connections validate and pin resolved peers to defend against DNS rebinding, but administrators still control the DNS zone and network path.

### Checklist

1. Keep LayerCove and printer protocols on a trusted LAN or private VPN.
2. Enable authentication and put remote access behind an authenticated HTTPS proxy or access gateway.
3. Never expose Moonraker directly.
4. Run the latest image.
5. Treat LayerCove and Moonraker API keys like passwords. Keep them out of URLs and public diagnostics.
6. Prefer a trusted private CA. Disable per-printer TLS verification only on a controlled network.
7. Do not share your Bambu printer's Developer Mode access code.

## Security rules for contributors

1. Keep public routes narrowly defined in [auth.rs](rust/layercove-rs/src/auth.rs). Each handler must check the caller's permissions, printer restrictions and record ownership. Check shared state again when a worker executes a delayed operation.
2. Keep [API key scopes](rust/layercove-rs/src/auth/permissions.rs) explicit. A key receives only the permissions in its enabled scopes. Group membership and session revocation live in the database.
3. Return an error if authorization, credential lookup or decryption fails. Preserve the installation's original signing and encryption keys through upgrades. Do not copy secret values into telemetry, client errors or test output.
4. Use the existing network and provider clients for outbound connections. Keep printer destinations limited to configured devices. Browser tests use local fixtures. Never turn on the test-only loopback scope in a production request.
5. Keep filesystem access within the configured storage roots. Validate archive members before writing them, bound decompression and reject paths that follow links outside the intended directory. Use `App::file` for internal file records and the library resolver for explicitly approved external files.
6. Use the integration tests under [rust/layercove-rs/tests](rust/layercove-rs/tests/) to cover denied and permitted behavior. Include cross-replica tests when a change affects sessions, printer commands or shared records.

For replica setup and controlled recovery, see the [Kubernetes guide](deploy/kubernetes/README.md) and [upgrade guide](UPDATING.md).
