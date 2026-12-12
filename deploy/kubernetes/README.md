# Rolling LayerCove upgrades

This example runs two HTTP replicas with `LAYERCOVE_ROLE=all`. One replica holds the PostgreSQL worker lock and runs printer jobs. Both replicas use the same database, keys and files. Only HTTP is exposed through the internal Service. Printer discovery and inbound virtual printer protocols need separate LAN routing.

## Prepare the deployment

1. Replace `replace-with-release` with an immutable release tag or pin the image by digest. Replace `layercove.example.org` in `LAYERCOVE_TRUSTED_HOSTS` with your ingress hostname, or remove it for internal access only. Adjust the cluster DNS suffix as needed. Set `APP_URL` to the public URL for links and authentication callbacks.
2. Choose a storage class that supports ReadWriteMany across nodes. Size the claim for your archives, uploads and backups. UID and GID 1000 must have write access. For existing data, use the populated claim.
3. Provision a PostgreSQL database and a Secret named `layercove-runtime` in the same namespace through your secret manager. All three keys below are required.

| Key | Value |
| --- | --- |
| `DATABASE_URL` | PostgreSQL connection URL for one shared database. Use a direct connection or session pooling for advisory locks. |
| `JWT_SECRET_KEY` | Shared signing key. Keep the existing key when upgrading. |
| `LAYERCOVE_SECRET_ENCRYPTION_KEY` | Shared Fernet key, 32 random bytes encoded as padded URL-safe Base64. Preserve this key to decrypt existing credentials. |

SQLite is for a single instance. Never put its database on a shared filesystem for multiple pods. Budget PostgreSQL connections for the surge pod and draining pods. Use the same keys throughout a rollout. Back up the database, shared files and keys together.

Render locally from the repository root with `kubectl kustomize deploy/kubernetes`. This does not contact a cluster.

## Rollouts

The startup and liveness probes use `/health`. The Service sends traffic only after `/ready` succeeds. The Deployment waits for a new pod to be ready for 10 seconds before removing an old pod. On termination, the pre-stop delay allows endpoint changes to propagate. The remaining grace period lets the Rust process drain requests and stop workers on SIGTERM.

Use backward-compatible database changes while two versions can run together. To run migrations separately, use a one-shot Job with `LAYERCOVE_ROLE=migrate`, the same image, Secret and volume, and no HTTP probes. Wait for success before rolling out the Deployment. For separate HTTP and worker Deployments use `web` and `worker` respectively, and select only web pods in the Service.

The manifest sets `LAYERCOVE_SHARE_ASSETS=true`. Before accepting traffic each web pod publishes its hashed JS, CSS and other Vite assets under `/data/.layercove-assets`. Old and new pods can then serve each other's lazy imports, even after the original pod exits. The HTML, service worker and manifest stay local to each image. Keep the volume private to LayerCove and allow atomic create and rename operations. The asset directory is a cache, excluded from backups. Keep older builds until their browser sessions and rollback window have expired. Prune obsolete assets only when you can identify the builds still in use.

For the initial [Python cutover](../../UPDATING.md#first-upgrade-to-the-rust-service), stop the old scheduler first. The legacy application does not honor the PostgreSQL worker lock. For backup restoration, isolate a single web-only pod and stop all worker and combined pods before restoring. Reconcile physical printer state before resuming dispatch.
