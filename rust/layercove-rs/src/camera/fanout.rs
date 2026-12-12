//! One upstream per source. Local viewers drive a shared future and receive
//! the latest frame via watch, so slow readers never accumulate a queue.
//! A file lease elects the upstream across replicas. Followers and snapshots
//! read a single atomically replaced JPEG from the shared data volume.
use super::*;
use bytes::{Bytes, BytesMut};
use capture::Source;
use futures_util::{
    StreamExt,
    future::{BoxFuture, FutureExt, Shared},
};
use std::{
    collections::HashMap,
    fs::File,
    io::ErrorKind,
    path::Path as FsPath,
    sync::{Arc, LazyLock, Mutex, Weak},
    time::SystemTime,
};
use tokio::{sync::watch, time::sleep};

struct Hub {
    producer: Shared<BoxFuture<'static, ()>>,
    latest: watch::Receiver<Option<Bytes>>,
    dir: PathBuf,
    _viewers: File,
}
type Hubs = HashMap<PathBuf, Weak<Hub>>;
static HUBS: LazyLock<Mutex<Hubs>> = LazyLock::new(Mutex::default);

impl Drop for Hub {
    fn drop(&mut self) {
        if let Ok(mut hubs) = HUBS.lock()
            && hubs
                .get(&self.dir)
                .is_some_and(|hub| std::ptr::eq(hub.as_ptr(), self))
        {
            hubs.remove(&self.dir);
        }
    }
}

fn root(app: &App, pid: i64) -> PathBuf {
    app.data_dir.join("camera_streams").join(pid.to_string())
}
fn directory(app: &App, src: &Source) -> PathBuf {
    root(app, src.pid).join(&src.key)
}
async fn lock_file(dir: &FsPath, name: &str) -> ApiResult<File> {
    Ok(fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(name))
        .await?
        .into_std()
        .await)
}
fn claim(file: &File) -> ApiResult<bool> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(std::fs::TryLockError::WouldBlock) => Ok(false),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}
async fn active(dir: &FsPath) -> ApiResult<bool> {
    let viewers = lock_file(dir, "viewers").await?;
    Ok(!claim(&viewers)?)
}

async fn age(path: PathBuf) -> ApiResult<Option<Duration>> {
    match fs::metadata(path).await {
        Ok(meta) => Ok(Some(
            SystemTime::now()
                .duration_since(meta.modified()?)
                .unwrap_or_default(),
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

async fn hub(app: App, source: Source, fps: i32) -> ApiResult<Arc<Hub>> {
    let dir = directory(&app, &source);
    fs::create_dir_all(&dir).await?;
    let viewers = lock_file(&dir, "viewers").await?;
    // A concurrent status/stop probe can briefly hold the exclusive lock.
    while let Err(e) = viewers.try_lock_shared() {
        match e {
            std::fs::TryLockError::WouldBlock => sleep(Duration::from_millis(5)).await,
            std::fs::TryLockError::Error(e) => return Err(e.into()),
        }
    }
    let mut hubs = HUBS
        .lock()
        .map_err(|_| ApiError::internal("Camera registry unavailable"))?;
    if let Some(hub) = hubs.get(&dir).and_then(Weak::upgrade) {
        return Ok(hub);
    }
    let (tx, latest) = watch::channel(None);
    let path = dir.clone();
    let producer = async move {
        tokio::select! {
            _ = app.shutdown.cancelled() => {},
            res = publish(&path, &source, fps, tx) => {
                if res.is_err() {
                    tracing::warn!(printer_id=source.pid, "Camera stream ended without a usable upstream");
                }
            },
        }
    }.boxed().shared();
    let hub = Arc::new(Hub {
        producer,
        latest,
        dir: dir.clone(),
        _viewers: viewers,
    });
    hubs.insert(dir, Arc::downgrade(&hub));
    Ok(hub)
}

async fn publish(
    dir: &FsPath,
    source: &Source,
    fps: i32,
    tx: watch::Sender<Option<Bytes>>,
) -> ApiResult<()> {
    let owner = lock_file(dir, "producer").await?;
    let path = dir.join("frame.jpg");
    let period = Duration::from_secs_f64(1.0 / f64::from(fps));
    let mut previous = None;
    while !claim(&owner)? {
        if let Ok(meta) = fs::metadata(&path).await {
            let stamp = meta.modified()?;
            if previous != Some(stamp)
                && stamp.elapsed().unwrap_or_default() < Duration::from_secs(30)
                && let Ok(frame) = fs::read(&path).await
            {
                tx.send_replace(Some(frame.into()));
                previous = Some(stamp);
            }
        }
        sleep(period).await;
    }
    remove_frame(&path).await?;
    // Remove the cached JPEG on EOF, cancellation and last-viewer drop,
    // before relinquishing the producer lease.
    let path = tempfile::TempPath::try_from_path(path)?;
    let tmp = tempfile::TempPath::try_from_path(dir.join(format!("{}.tmp", Uuid::new_v4())))?;
    fs::write(dir.join("started"), []).await?;
    let mut attempts = 0;
    let mut last = None;
    loop {
        let mut frames = Box::pin(capture::frames(source, fps));
        while let Ok(Some(Ok(frame))) = timeout(capture::TIMEOUT, frames.next()).await {
            if last.is_some_and(|t: Instant| t.elapsed() < period.mul_f64(0.9)) {
                continue;
            }
            // Only the elected owner writes here. Readers can never observe a partial JPEG.
            fs::write(&tmp, &frame).await?;
            fs::rename(&tmp, &path).await?;
            last = Some(Instant::now());
            attempts = 0;
            tx.send_replace(Some(frame.into()));
            tokio::task::yield_now().await;
        }
        drop(frames);
        attempts += 1;
        if attempts > if source.is_builtin() { 30 } else { 3 } {
            return Err(no_frame());
        }
        sleep(Duration::from_millis(if source.is_builtin() {
            200
        } else {
            1000
        }))
        .await;
    }
}

async fn remove_frame(path: &FsPath) -> ApiResult<()> {
    match fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub(super) async fn stream(app: App, source: Source, fps: i32) -> ApiResult<Response> {
    let shutdown = app.shutdown.clone();
    let hub = hub(app, source, fps).await?;
    let mut receiver = hub.latest.clone();
    let mut producer = hub.producer.clone();
    receiver.mark_changed();
    let body = async_stream::stream! {
        let _keep_alive=hub;
        let mut last=None;
        let period=Duration::from_secs_f64(1./f64::from(fps));
        loop {
            tokio::select! {
                biased;
                _=shutdown.cancelled()=>break,
                _=&mut producer=>break,
                changed=receiver.changed()=>if changed.is_err(){break},
            }
            let frame=receiver.borrow_and_update().clone();
            let Some(frame)=frame else{continue};
            if last.is_some_and(|t:Instant|t.elapsed()<period.mul_f64(0.9)){continue}
            last=Some(Instant::now());
            let mut chunk=BytesMut::with_capacity(frame.len()+96);
            chunk.extend_from_slice(format!("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n",frame.len()).as_bytes());
            chunk.extend_from_slice(&frame);
            chunk.extend_from_slice(b"\r\n");
            yield Ok::<_,std::convert::Infallible>(chunk.freeze());
        }
    };
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "multipart/x-mixed-replace; boundary=frame",
            ),
            (header::CACHE_CONTROL, CACHE),
            (header::PRAGMA, "no-cache"),
            (header::EXPIRES, "0"),
        ],
        Body::from_stream(body),
    )
        .into_response())
}

pub(super) async fn live_frame_age(app: &App, source: &Source) -> ApiResult<Option<Duration>> {
    let dir = directory(app, source);
    if !fs::try_exists(&dir).await? || !active(&dir).await? {
        return Ok(None);
    }
    age(dir.join("frame.jpg")).await
}

pub(super) async fn snapshot(app: &App, source: &Source) -> ApiResult<Vec<u8>> {
    let capture = async {
        if source.has_still() {
            return capture::first(source).await;
        }
        let dir = directory(app, source);
        fs::create_dir_all(&dir).await?;
        let owner = lock_file(&dir, "producer").await?;
        loop {
            if claim(&owner)? {
                return capture::first(source).await;
            }
            if active(&dir).await?
                && age(dir.join("frame.jpg"))
                    .await?
                    .is_some_and(|age| age < Duration::from_secs(30))
                && let Ok(frame) = fs::read(dir.join("frame.jpg")).await
            {
                return Ok(frame);
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::select! {
        _=app.shutdown.cancelled()=>Err(no_frame()),
        result=timeout(capture::TIMEOUT,capture)=>result.map_err(|_|no_frame())?,
    }
}

async fn sources(app: &App, pid: i64) -> ApiResult<Vec<PathBuf>> {
    let mut dirs = match fs::read_dir(root(app, pid)).await {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut sources = Vec::new();
    while let Some(entry) = dirs.next_entry().await? {
        if entry.file_type().await?.is_dir() {
            sources.push(entry.path());
        }
    }
    Ok(sources)
}

pub(super) async fn status(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> JsonResult {
    view(&actor, pid)?;
    let mut running = false;
    let mut uptime = None;
    let mut since = None;
    for dir in sources(&app, pid).await? {
        if active(&dir).await? {
            running = true;
            if let Some(age) = age(dir.join("started")).await? {
                uptime = Some(uptime.map_or(age, |other: Duration| other.max(age)));
            }
            if let Some(age) = age(dir.join("frame.jpg")).await? {
                since = Some(since.map_or(age, |other: Duration| other.min(age)));
            }
        }
    }
    Ok(Json(
        json!({"active":running,"has_frames":since.is_some(),"seconds_since_frame":since.map(|d|d.as_secs_f64()),"stream_uptime":uptime.map(|d|d.as_secs_f64()),"stalled":running&&uptime.is_some_and(|d|d.as_secs()>5)&&since.is_none_or(|d|d.as_secs()>10)}),
    ))
}

pub(super) async fn stop(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> JsonResult {
    view(&actor, pid)?;
    // The final subscriber dropping releases its producer automatically. A
    // sendBeacon from any one tile must never stop another viewer's feed.
    for dir in sources(&app, pid).await? {
        let viewers = lock_file(&dir, "viewers").await?;
        if !claim(&viewers)? {
            return Ok(Json(json!({"stopped":0,"skipped":true})));
        }
        remove_frame(&dir.join("frame.jpg")).await?;
    }
    Ok(Json(json!({"stopped":0})))
}
