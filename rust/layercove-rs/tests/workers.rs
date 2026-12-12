//! Exercise the real lease and command processor across independent app instances.
//! Printers are either unconfigured or point at a loopback Moonraker fixture.
use std::time::Duration;

use axum::{Json, Router, routing::post};
use layercove_rs::{ApiResult, App, Db, id, klipper, network::test_scope, now, workers};
use serde_json::{Value, json};
use tempfile::tempdir;
use tokio::{
    sync::{mpsc, oneshot},
    task::JoinHandle,
    time::timeout,
};
use tokio_util::sync::CancellationToken;

const LIMIT: Duration = Duration::from_secs(12);

fn start(app: &App) -> (CancellationToken, JoinHandle<ApiResult<()>>) {
    let mut worker = app.clone();
    worker.shutdown = app.shutdown.child_token();
    (
        worker.shutdown.clone(),
        tokio::spawn(test_scope(workers::run(worker))),
    )
}

async fn stop((token, task): (CancellationToken, JoinHandle<ApiResult<()>>)) {
    token.cancel();
    timeout(LIMIT, task).await.unwrap().unwrap().unwrap();
}

async fn printer(app: &App) -> i64 {
    let p = app
        .db
        .insert(
            "printers",
            json!({"name":"Local fixture","provider":"moonraker","is_active":false}),
        )
        .await
        .unwrap();
    id(&p).unwrap()
}

async fn command(app: &App, pid: i64, operation: &str) -> ApiResult<Value> {
    timeout(LIMIT, app.command(pid, operation, json!({})))
        .await
        .unwrap()
}

#[tokio::test]
async fn snapshots_are_shared_and_stale_identity_is_not_live() {
    let dir = tempdir().unwrap();
    let url = format!("sqlite://{}/db", dir.path().display());
    let a = App::open(dir.path(), &url).await.unwrap();
    let b = App::open(dir.path(), &url).await.unwrap();
    let pid = printer(&a).await;
    assert_eq!(b.status(pid).await.unwrap()["connected"], false);
    let active = json!({"id":pid,"connected":true,"state":"printing","provider_job_id":"old"});
    let row =
        a.db.insert(
            "printer_snapshots",
            json!({"printer_id":pid,"status":active}),
        )
        .await
        .unwrap();
    assert_eq!(b.status(pid).await.unwrap(), active);
    for when in ["2001-01-01T00:00:00Z", "2099-01-01T00:00:00Z"] {
        a.db.update(
            "printer_snapshots",
            id(&row).unwrap(),
            json!({"updated_at":when}),
        )
        .await
        .unwrap();
        let offline = b.status(pid).await.unwrap();
        assert_eq!(offline["state"], "offline");
        assert_eq!(offline["connected"], false);
        assert!(offline["provider_job_id"].is_null());
    }
}

#[tokio::test]
async fn sqlite_restore_excludes_workers_and_standby_takes_over() {
    let dir = tempdir().unwrap();
    let url = format!("sqlite://{}/db", dir.path().display());
    replicas(&url).await;
}

#[tokio::test]
async fn cancelled_waiter_withdraws_an_unclaimed_control_before_takeover() {
    let dir = tempdir().unwrap();
    let app = App::open(dir.path(), "sqlite::memory:").await.unwrap();
    let pid = printer(&app).await;
    let mut caller = app.clone();
    caller.shutdown = app.shutdown.child_token();
    let cancel = caller.shutdown.clone();
    let pending = tokio::spawn(async move { command(&caller, pid, "connect").await });
    let queued = timeout(LIMIT, async {
        loop {
            if let Some(row) = app
                .db
                .one("device_commands", json!({"status":"pending"}))
                .await
                .unwrap()
            {
                return row;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    cancel.cancel();
    assert_eq!(pending.await.unwrap().unwrap_err().status, 503);
    let worker = start(&app);
    assert_eq!(
        command(&app, pid, "print/pause")
            .await
            .unwrap_err()
            .into_detail()["code"],
        "invalid_configuration"
    );
    stop(worker).await;
    assert_eq!(
        app.db
            .get("device_commands", id(&queued).unwrap())
            .await
            .unwrap()["status"],
        "failed"
    );
    assert_eq!(
        app.db.get("printers", pid).await.unwrap()["is_active"],
        false
    );
}

#[tokio::test]
#[ignore = "requires an empty, disposable LAYERCOVE_TEST_POSTGRES database"]
async fn postgres_restore_excludes_workers_and_standby_takes_over() {
    let url = std::env::var("LAYERCOVE_TEST_POSTGRES").unwrap();
    assert!(url.starts_with("postgres"));
    replicas(&url).await;
    interrupted_request(&url).await;
}

async fn replicas(url: &str) {
    let dir = tempdir().unwrap();
    let a = App::open(dir.path(), url).await.unwrap();
    let b = App::open(dir.path(), url).await.unwrap();
    let pid = printer(&a).await;
    let exclusive = b.restore_guard().await.unwrap();
    assert_eq!(a.restore_guard().await.err().unwrap().status, 409);
    let expired = a.db.insert("device_commands",json!({"printer_id":pid,"operation":"connect","payload":{},"created_at":"2000-01-01T00:00:00Z"})).await.unwrap();
    let first = start(&a);
    drop(exclusive);
    // This later command makes the preceding expired command observable, even
    // if a worker fails to start or fails to read its durable backlog.
    let error = command(&b, pid, "print/pause").await.unwrap_err();
    assert_eq!(error.into_detail()["code"], "invalid_configuration");
    assert_eq!(
        a.db.get("device_commands", id(&expired).unwrap())
            .await
            .unwrap()["status"],
        "failed"
    );
    assert_eq!(b.db.get("printers", pid).await.unwrap()["is_active"], false);
    assert_eq!(b.restore_guard().await.err().unwrap().status, 409);
    let standby = start(&b);
    assert_eq!(
        command(&b, pid, "connect").await.unwrap()["connected"],
        true
    );
    stop(first).await;
    assert_eq!(
        command(&a, pid, "disconnect").await.unwrap()["connected"],
        false
    );
    assert_eq!(a.db.get("printers", pid).await.unwrap()["is_active"], false);
    stop(standby).await;
    let _restored = a.restore_guard().await.unwrap();
    a.db.delete("printers", pid).await.unwrap();
}

#[tokio::test]
async fn death_after_a_physical_request_does_not_repeat_it() {
    let dir = tempdir().unwrap();
    let url = format!("sqlite://{}/db", dir.path().display());
    interrupted_request(&url).await;
}

async fn interrupted_request(url: &str) {
    let dir = tempdir().unwrap();
    let name = format!("worker-test-{}", uuid::Uuid::new_v4());
    let mut leader_url = url::Url::parse(url).unwrap();
    if url.starts_with("postgres") {
        leader_url
            .query_pairs_mut()
            .append_pair("application_name", &name);
    }
    let a = App::open(dir.path(), leader_url.as_str()).await.unwrap();
    let b = App::open(dir.path(), url).await.unwrap();
    let pid = printer(&a).await;
    let (sent, mut seen) = mpsc::unbounded_channel();
    let router = Router::new().route(
        "/printer/emergency_stop",
        post(move || {
            let sent = sent.clone();
            async move {
                let (reply, wait) = oneshot::channel();
                sent.send(reply).unwrap();
                let _ = wait.await;
                Json(json!({"result":"ok"}))
            }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    a.db.insert(
        "moonraker_printer_configs",
        json!({"printer_id":pid,"base_url":base}),
    )
    .await
    .unwrap();
    let fake = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });

    let first = start(&a);
    let caller = b.clone();
    let pending = tokio::spawn(async move {
        caller
            .command(pid, "emergency-stop", json!({"confirmed":true}))
            .await
    });
    let reply = timeout(LIMIT, seen.recv()).await.unwrap().unwrap();
    let standby = start(&b);
    // While this printer is awaiting a reply, the other printer can progress.
    let blocked =
        b.db.insert(
            "device_commands",
            json!({"printer_id":pid,"operation":"disconnect","payload":{}}),
        )
        .await
        .unwrap();
    let other = printer(&a).await;
    assert_eq!(
        command(&b, other, "connect").await.unwrap()["connected"],
        true
    );
    assert_eq!(
        a.db.get("device_commands", id(&blocked).unwrap())
            .await
            .unwrap()["status"],
        "pending"
    );
    let former = match &b.db {
        Db::Sqlite(_) => {
            first.1.abort();
            assert!(first.1.await.unwrap_err().is_cancelled());
            None
        }
        Db::Postgres(pool) => {
            // Kill only our test's uniquely named lock session. Leave the old
            // supervisor running to exercise its heartbeat and loss handling.
            let terminated: Vec<bool> = sqlx::query_scalar(
                "SELECT pg_terminate_backend(a.pid) FROM pg_stat_activity a
                 JOIN pg_locks l ON a.pid = l.pid
                 WHERE a.application_name = $1 AND l.locktype = 'advisory'
                 AND l.classid = 1281573718 AND l.objid = 2 AND l.objsubid = 2 AND l.granted",
            )
            .bind(name)
            .fetch_all(pool)
            .await
            .unwrap();
            assert_eq!(terminated, [true]);
            Some(first)
        }
    };
    let err = timeout(LIMIT, pending).await.unwrap().unwrap().unwrap_err();
    assert!(err.detail.contains("uncertain"));
    if let Some(first) = former {
        stop(first).await;
    }
    let _ = reply.send(());
    assert_eq!(
        command(&a, pid, "disconnect").await.unwrap()["connected"],
        false
    );
    stop(standby).await;
    assert_eq!(
        a.db.get("device_commands", id(&blocked).unwrap())
            .await
            .unwrap()["status"],
        "completed"
    );
    assert!(matches!(
        seen.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    fake.abort();
    assert!(fake.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn queued_stop_requires_the_same_live_job_and_queue_claim_at_the_provider() {
    let dir = tempdir().unwrap();
    let app = App::open(dir.path(), "sqlite::memory:").await.unwrap();
    let pid = printer(&app).await;
    let printer = app
        .db
        .update("printers", pid, json!({"is_active":true}))
        .await
        .unwrap();
    let (sent, mut seen) = mpsc::unbounded_channel();
    let router = Router::new().route(
        "/printer/print/cancel",
        post(move || {
            sent.send(()).unwrap();
            async { Json(json!({"result":"ok"})) }
        }),
    );
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", socket.local_addr().unwrap());
    let fake = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
    app.db
        .insert(
            "moonraker_printer_configs",
            json!({"printer_id":pid,"base_url":base}),
        )
        .await
        .unwrap();
    let job = app.db.insert("print_queue",json!({"printer_id":pid,"status":"printing","provider_job_id":"42",
        "provider_correlation_id":"trusted","cancel_requested_at":now(),"cancel_dispatched_at":now()})).await.unwrap();
    let request = json!({"queue_item_id":job["id"],"provider_correlation_id":"trusted","provider_job_id":"42"});
    let live = json!({"connected":true,"state":"printing","provider_job_id":"42","provider_correlation_id":"trusted"});
    let stop = async |payload: &Value| {
        test_scope(klipper::execute(&app, &printer, "print/stop", payload)).await
    };
    for (field, wrong) in [
        ("provider_job_id", json!("43")),
        ("provider_correlation_id", json!("other")),
        ("provider_correlation_id", Value::Null),
        ("reconciling_after_restore", json!(true)),
    ] {
        let mut status = live.clone();
        status[field] = wrong;
        app.db
            .upsert(
                "printer_snapshots",
                json!({"printer_id":pid}),
                json!({"status":status}),
            )
            .await
            .unwrap();
        assert_eq!(stop(&request).await.unwrap_err().status, 409);
    }
    app.db
        .upsert(
            "printer_snapshots",
            json!({"printer_id":pid}),
            json!({"status":live}),
        )
        .await
        .unwrap();
    let mut missing = request.clone();
    missing["provider_correlation_id"] = Value::Null;
    assert_eq!(stop(&missing).await.unwrap_err().status, 409);
    assert_eq!(stop(&request).await.unwrap()["success"], true);
    app.db
        .update(
            "print_queue",
            id(&job).unwrap(),
            json!({"status":"completed"}),
        )
        .await
        .unwrap();
    assert_eq!(stop(&request).await.unwrap_err().status, 409);
    assert_eq!(seen.try_recv(), Ok(()));
    assert!(matches!(
        seen.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
    fake.abort();
    assert!(fake.await.unwrap_err().is_cancelled());
}
