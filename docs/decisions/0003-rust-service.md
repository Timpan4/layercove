# ADR 0003. One Rust service with elected printer workers

LayerCove serves one API with separate Bambu and Moonraker providers. Each provider owns its transport and translates device events into shared printer snapshots.

## What runs where

The `layercove-rs` binary serves the Svelte frontend, G-code viewer and Laravel API. It can run the web and worker roles together or separately. Only the worker group runs device subscriptions, dispatch, discovery, slicer jobs, virtual printers and scheduled work. HTTP processes own their active connections and transient caches. A reconnect can land on any web replica.

PostgreSQL holds application records, work claims, printer snapshots, authentication challenges, revocations and events. Every pod uses the same keys and file tree. SQLite remains the default for a single installation. Its lock and database files belong on local storage.

## Coordination

* Web replicas accept requests independently. Reads use ordinary transactions. Write transactions use a PostgreSQL transaction advisory lock or SQLite `BEGIN IMMEDIATE` before reading state for a decision. This trades parallel write throughput for consistent decisions across API families.
* One PostgreSQL session holds the worker lock. The owner checks that session on a deadline. Losing ownership cancels the group. A replacement waits for the former owner to observe a missed heartbeat. Transaction-only connection pooling is incompatible with the worker lock.
* Commands are durable and ordered per printer. A submitted physical operation can succeed just before the connection fails. Persist the attempt before sending, reconcile the printer's job identity, and require operator review of uncertain outcomes. Never blindly replay a print start.
* Each web process consumes the shared event stream for its own sockets. A disconnected or slow client may need to refresh its state. Notification delivery claims events before calling providers. A crash after the claim can lose a notification.
* A migration transaction serializes startup. Schema changes must allow both versions to operate during a rollout. The first transition from Python requires stopping the old scheduler, which has no knowledge of the worker lease.

## Operational consequences

A rolling update needs PostgreSQL, compatible schemas, shared storage, common secrets, and enough connections for overlapping pods. The example uses a surge pod, readiness checks, graceful termination and shared hashed frontend files. User sessions can continue across replicas. Individual camera or WebSocket connections may reconnect when a pod exits.

For restores, stop the worker group and isolate a single web replica. Restored pending prints require manual start. Keep a coordinated pre-upgrade snapshot of database, files and keys for rollback. See [the upgrade guide](../../UPDATING.md) and [the Kubernetes example](../../deploy/kubernetes/README.md).
