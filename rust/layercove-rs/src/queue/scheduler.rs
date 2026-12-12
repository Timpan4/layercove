use super::*;
use std::collections::BTreeSet;
use std::time::Duration;
use tokio::task::JoinSet;

mod power;

const BUSY: &str = "Waiting for the current queued job to finish.";
const NOT_READY: &str = "Waiting for printer readiness. Check printer controls.";
const OFFLINE: &str = "Printer is offline. Waiting for connection.";
const CHECK_REQUIRED: &str = "Filament and nozzle confirmation is required. Open the queued print and check the printer and file.";

/// Run while this process holds the application's worker lease.
///
/// # Errors
/// A failed item stays isolated. Database and provider errors are reported without revealing paths.
pub async fn worker(app: App) -> ApiResult<()> {
    let (power, requests) = tokio::sync::mpsc::channel(8);
    tokio::select! {
        result = schedule(&app, power) => result,
        () = power::run(&app, requests) => Ok(()),
    }
}

async fn schedule(app: &App, power: power::Sender) -> ApiResult<()> {
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut commands = Commands::new();
    let mut dryer = tokio::time::interval(Duration::from_secs(15));
    dryer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            _=app.shutdown.cancelled()=>break,
            result=commands.join_next(), if !commands.is_empty()=>{
                match result{
                    Some(Ok(Err(e)))=>tracing::warn!(status=?e.status,"Queue command outcome unavailable"),
                    Some(Err(_))=>tracing::error!("Queue command task interrupted"),
                    _=>()
                }
            },
            _=timer.tick()=>{
                if let Err(e)=tick(app,&mut commands,&power).await{tracing::warn!(status=?e.status,"Print queue tick failed");}
            }
            _=dryer.tick()=>{
                if let Err(e)=drying::check(app,&mut commands).await{tracing::warn!(status=?e.status,"Drying check failed");}
            }
        }
    }
    commands.shutdown().await;
    Ok(())
}

pub(super) type Commands = JoinSet<ApiResult<()>>;
async fn tick(app: &App, commands: &mut Commands, power: &power::Sender) -> ApiResult<()> {
    let active = app.db.find(QUEUE, json!({"status":"printing"})).await?;
    let mut busy = BTreeSet::new();
    for row in active {
        if app.shutdown.is_cancelled() {
            return Ok(());
        }
        if let Some(pid) = row["printer_id"].as_i64() {
            busy.insert(pid);
            if let Err(e) = lifecycle::observe(app, &row, pid, commands).await {
                tracing::warn!(status=?e.status,printer_id=pid,"Queue reconciliation failed");
            }
        }
    }
    let mut pending = app
        .db
        .find(QUEUE, json!({"status":"pending","manual_start":false}))
        .await?;
    pending.retain(|row| {
        row["scheduled_time"].is_null()
            || timestamp(text(&row["scheduled_time"])).is_some_and(|t| t <= Utc::now())
    });
    if pending.is_empty() {
        return Ok(());
    }
    let shortest = material::enabled(app, "queue_shortest_first").await?;
    pending.sort_by_cached_key(|row| {
        (
            row["printer_id"].as_i64(),
            shortest.then(|| {
                (
                    text(&row["target_model"]).to_owned(),
                    row["been_jumped"] != true,
                    row["print_time_seconds"].as_i64().unwrap_or(i64::MAX),
                )
            }),
            row["position"].as_i64(),
            row["id"].as_i64(),
        )
    });
    let printers = app.db.find("printers", json!({"is_active":true})).await?;
    for row in &pending {
        if app.shutdown.is_cancelled() {
            break;
        }
        match dispatch(app, row, &printers, &busy, shortest, commands, power).await {
            Ok(Some(pid)) => {
                busy.insert(pid);
            }
            Ok(None) => (),
            Err(e) => {
                tracing::warn!(status=?e.status,item=?row["id"],"Could not prepare queued job")
            }
        }
    }
    Ok(())
}

pub(super) fn ready(printer: &Value, status: &Value) -> bool {
    if !material::fresh(status) || printer["is_active"] != true {
        return false;
    }
    match text(&printer["provider"]) {
        "moonraker" => matches!(
            text(&status["state"]),
            "idle" | "completed" | "cancelled" | "IDLE" | "FINISH" | "CANCELLED"
        ),
        "bambu" => matches!(text(&status["state"]), "IDLE" | "FINISH" | "FAILED"),
        _ => false,
    }
}
fn target(item: &Value, p: &Value) -> bool {
    if !item["printer_id"].is_null() {
        return item["printer_id"] == p["id"];
    }
    item["target_model"]
        .as_str()
        .is_some_and(|m| source::model(m).eq_ignore_ascii_case(source::model(text(&p["model"]))))
        && (item["target_location"].is_null() || item["target_location"] == p["location"])
}

async fn wait(app: &App, row: &Value, reason: &str) -> ApiResult<()> {
    if row["waiting_reason"] != reason {
        app.db.update_where(QUEUE,json!({"id":row["id"],"status":"pending","manual_start":false,"printer_id":row["printer_id"],"waiting_reason":row["waiting_reason"]}),json!({"waiting_reason":reason})).await?;
    }
    Ok(())
}
async fn change_pending(app: &App, row: &Value, patch: Value) -> ApiResult<()> {
    let mut tx = app.db.begin().await?;
    if tx.get(QUEUE, id(row)?).await? == *row {
        tx.update(QUEUE, id(row)?, patch).await?;
        tx.commit().await?;
    }
    Ok(())
}
async fn previous_failed(tx: &mut Tx, pid: i64) -> ApiResult<bool> {
    let rows = tx
        .find(QUEUE, json!({"printer_id":pid,"gate_acknowledged":false}))
        .await?;
    let last = rows
        .iter()
        .filter(|row| {
            matches!(text(&row["status"]), "failed" | "completed" | "aborted")
                || (row["status"] == "cancelled" && !row["started_at"].is_null())
        })
        .max_by_key(|row| (timestamp(text(&row["completed_at"])), row["id"].as_i64()));
    Ok(last.is_some_and(|row| matches!(text(&row["status"]), "failed" | "aborted")))
}
async fn jump(tx: &mut Tx, row: &Value) -> ApiResult<()> {
    let Some(seconds) = row["print_time_seconds"].as_i64() else {
        return Ok(());
    };
    let earlier = tx
        .find(
            QUEUE,
            json!({"status":"pending","printer_id":row["printer_id"],"been_jumped":false}),
        )
        .await?;
    for other in earlier {
        if other["position"].as_i64() < row["position"].as_i64()
            && (row["printer_id"].is_number() || other["target_model"] == row["target_model"])
            && other["print_time_seconds"]
                .as_i64()
                .is_none_or(|t| t > seconds)
        {
            tx.update(QUEUE, id(&other)?, json!({"been_jumped":true}))
                .await?;
        }
    }
    Ok(())
}

async fn dispatch(
    app: &App,
    row: &Value,
    printers: &[Value],
    busy: &BTreeSet<i64>,
    shortest: bool,
    commands: &mut Commands,
    power: &power::Sender,
) -> ApiResult<Option<i64>> {
    if row["printer_id"].is_null() && row["target_model"].is_null() {
        return Ok(None);
    }
    let mut options = row.clone();
    decode_arrays(&mut options);
    let mut candidate = None;
    let mut best = 0;
    let mut reason = "No active matching printers configured".to_string();
    let mut missing = None;
    let plate_required = material::enabled(app, "require_plate_clear").await?;
    for printer in printers.iter().filter(|p| target(row, p)) {
        let pid = id(printer)?;
        if busy.contains(&pid) {
            reason = BUSY.into();
            continue;
        }
        let status = app.status(pid).await?;
        if !material::fresh(&status) {
            reason = OFFLINE.into();
            if row["printer_id"] == pid
                && status["connected"] == false
                && status["reconciling_after_restore"] != true
                && !(plate_required && printer["awaiting_plate_clear"] == true)
            {
                wait(app, row, OFFLINE).await?;
                if power::request(app, power, row, pid).await? {
                    return Ok(Some(pid));
                }
                return Ok(None);
            }
            continue;
        }
        if plate_required && printer["awaiting_plate_clear"] == true {
            reason = "Waiting for build plate clearance.".into();
            continue;
        }
        if !ready(printer, &status) {
            reason = NOT_READY.into();
            continue;
        }
        if array(&status["ams"])
            .iter()
            .any(|a| a["dry_time"].as_i64().is_some_and(|n| n > 0))
            && (status["supports_drying_while_printing"] != true
                || material::enabled(app, "queue_drying_block").await?)
        {
            if !material::enabled(app, "queue_drying_block").await? {
                for unit in array(&status["ams"]) {
                    drying::stop(app, pid, unit, commands).await?;
                }
            }
            reason = "Waiting for filament drying to finish.".into();
            continue;
        }
        match material::score(&options, printer, &status) {
            Ok(score) if candidate.is_none() || score > best => {
                candidate = Some((printer, status));
                best = score;
            }
            Err(msg) => missing = Some(msg),
            _ => (),
        }
    }
    let Some((printer, status)) = candidate else {
        wait(app, row, missing.as_deref().unwrap_or(&reason)).await?;
        return Ok(None);
    };
    let pid = id(printer)?;
    let item_id = id(row)?;
    if row["require_previous_success"] == true {
        let mut tx = app.db.begin().await?;
        if previous_failed(&mut tx, pid).await? {
            if tx.get(QUEUE, item_id).await? == *row {
                tx.update(QUEUE,item_id,json!({"printer_id":pid,"status":"skipped","error_message":PREVIOUS_FAILURE,"completed_at":now()})).await?;
                tx.commit().await?;
            }
            return Ok(None);
        }
    }
    let (table, key) = source::key(row)?;
    let src = app.db.get(table, key).await?;
    if !src["deleted_at"].is_null()
        || source::compatible(&src, printer).is_err()
        || source::filename(&src).is_err()
    {
        change_pending(app,row,json!({"status":"failed","error_message":"Source file is unavailable or incompatible with the printer.","completed_at":now()})).await?;
        return Ok(None);
    }
    let slice = source::inspect(app, &src, &row["plate_id"]).await?;
    let explicit_mapping = !options["ams_mapping"].is_null();
    if printer["provider"] == "bambu"
        && (!slice.filaments.is_empty() || !options["filament_overrides"].is_null())
    {
        let stock = material::stock(app, pid, &status).await?;
        material::map_slots(
            &mut options,
            &status,
            &slice,
            &stock,
            material::enabled(app, "prefer_lowest_filament").await?,
        );
        if options["skip_filament_check"] != true
            && !material::enabled(app, "disable_filament_warnings").await?
            && !material::deficits(&options, &slice, &status, &stock).is_empty()
        {
            change_pending(app,row,json!({"manual_start":true,"filament_short":true,"printer_id":pid,"target_model":null,"ams_mapping":encoded(&options["ams_mapping"]),"waiting_reason":"filament_short"})).await?;
            return Ok(None);
        }
    }
    let check = material::check(&options, printer, &status, &src, &slice).await?;
    let confirmation = app
        .db
        .one(CONFIRMATIONS, json!({"queue_item_id":item_id}))
        .await?
        .unwrap_or_default();
    let mut reason = array(&check["blocking"])
        .iter()
        .map(text)
        .collect::<Vec<_>>()
        .join(" ");
    if reason.is_empty()
        && !check["confirmation_key"].is_null()
        && check["confirmation_key"] != confirmation["confirmation_key"]
    {
        // A newly inferred mapping changes the feed. A previous confirmation
        // is only valid for the feed the operator actually reviewed.
        reason = CHECK_REQUIRED.into();
    }
    if !reason.is_empty() {
        let mut patch = json!({"manual_start":true,"waiting_reason":reason,"error_message":reason});
        if !explicit_mapping {
            patch["ams_mapping"] = encoded(&options["ams_mapping"]);
        }
        if row["printer_id"].is_null() {
            patch["printer_id"] = json!(pid);
            patch["target_model"] = Value::Null;
        }
        change_pending(app, row, patch).await?;
        return Ok(None);
    }
    let copy = if table == LIBRARY {
        match stage_archive(app, &src, &slice).await {
            Ok(copy) => Some(copy),
            Err(error) => {
                tracing::warn!(item_id,status=?error.status,"Unable to archive queued library file");
                change_pending(app,row,json!({"status":"failed","error_message":"Failed to create archive from library file","completed_at":now()})).await?;
                return Ok(None);
            }
        }
    } else {
        None
    };
    // Refresh all mutable gates after file and external inventory I/O. Serialize
    // the final claim with editing, other replicas, cancellation and completion.
    let latest = app.status(pid).await?;
    if !ready(printer, &latest)
        || [
            "ams",
            "vt_tray",
            "nozzles",
            "nozzle_rack",
            "ams_extruder_map",
            "ams_filament_backup",
        ]
        .iter()
        .any(|k| status[*k] != latest[*k])
    {
        return Ok(None);
    }
    let mut tx = app.db.begin().await?;
    let current = tx.get("printers", pid).await?;
    if tx.get(QUEUE, item_id).await? != *row
        || tx.get(table, key).await? != src
        || !target(row, &current)
        || current["provider"] != printer["provider"]
        || !ready(&current, &latest)
        || tx
            .one(QUEUE, json!({"printer_id":pid,"status":"printing"}))
            .await?
            .is_some()
        || tx
            .one(CONFIRMATIONS, json!({"queue_item_id":item_id}))
            .await?
            .unwrap_or_default()
            != confirmation
        || (row["require_previous_success"] == true && previous_failed(&mut tx, pid).await?)
    {
        return Ok(None);
    }
    if current["awaiting_plate_clear"] == true {
        if plate_gate(&mut tx).await? {
            return Ok(None);
        }
        tx.update("printers", pid, json!({"awaiting_plate_clear":false}))
            .await?;
    }
    let correlation = uuid::Uuid::new_v4().to_string();
    let started = Utc::now();
    let deadline = started + chrono::Duration::seconds(270);
    let mut claim = json!({"printer_id":pid,"provider_correlation_id":correlation,"provider_job_id":null,
        "started_at":started,"status":"printing","start_reconcile_after":deadline,"error_message":null,
        "waiting_reason":null,"filament_short":false,"ams_mapping":encoded(&options["ams_mapping"])});
    let mut archive = if let Some((_, data)) = &copy {
        let mut archive = data.clone();
        archive["project_id"] = row["project_id"].clone();
        archive["printer_id"] = json!(pid);
        archive["created_by_id"] = json!(attribution(row));
        archive["status"] = json!("printing");
        archive["started_at"] = json!(started);
        tx.insert(ARCHIVES, archive).await?
    } else {
        src.clone()
    };
    let archive_id = id(&archive)?;
    claim["archive_id"] = json!(archive_id);
    let mut extra = archive["extra_data"].take();
    if !extra.is_object() {
        extra = json!({});
    }
    extra["ams_mapping"] = options["ams_mapping"].clone();
    if !slice.filaments.is_empty() {
        extra["filament_slots"]=Value::Array(slice.filaments.iter().map(|f|json!({"slot_id":f["slot_id"],"used_g":f["used_grams"],"type":f["type"],"color":f["color"]})).collect());
    }
    tx.update(ARCHIVES,archive_id,json!({"extra_data":extra,"printer_id":pid,"status":"printing","started_at":started,"completed_at":null,"reprinted_by_id":attribution(row)})).await?;
    if table == LIBRARY
        && row["cleanup_library_after_dispatch"] == true
        && src["is_external"] != true
    {
        claim["library_file_id"] = Value::Null;
    }
    let claimed = tx.update(QUEUE, item_id, claim).await?;
    let mut cleanup = Vec::new();
    if table == LIBRARY
        && claimed["library_file_id"].is_null()
        && tx
            .one(QUEUE, json!({"library_file_id":key}))
            .await?
            .is_none()
    {
        tx.delete(LIBRARY, key).await?;
        for (field, folder) in [
            ("file_path", "archive/library/files"),
            ("thumbnail_path", "archive/library/thumbnails"),
        ] {
            let Some(name) = src[field].as_str() else {
                continue;
            };
            let Ok(path) = app.file(name) else { continue };
            if archive[field].is_null()
                || path.parent() != Some(app.data_dir.join(folder).as_path())
            {
                continue;
            }
            let Ok(relative) = path.strip_prefix(&app.data_dir) else {
                continue;
            };
            if tx.one(LIBRARY, json!({field:path})).await?.is_none()
                && tx.one(LIBRARY, json!({field:relative})).await?.is_none()
            {
                cleanup.push(path);
            }
        }
    }
    if shortest {
        jump(&mut tx, row).await?;
    }
    let primary = power::take_wake(&mut tx, pid, item_id).await?;
    if app.shutdown.is_cancelled() {
        return Ok(None);
    }
    if let Some((dir, _)) = copy {
        let _ = dir.keep();
    }
    tx.commit().await?;
    for path in cleanup {
        if let Err(e) = tokio::fs::remove_file(path).await
            && e.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(item_id, "Unable to remove transient library file");
        }
    }
    let payload = json!({"file_path":archive["file_path"],"filename":archive["filename"],"start":true,"options":claimed});
    let app = app.clone();
    let power = power.clone();
    commands.spawn(async move {
        if let Some(primary) = primary {
            power::extras(&power, primary, &payload["options"]).await?;
        }
        lifecycle::send(&app, pid, &payload).await
    });
    Ok(Some(pid))
}
fn encoded(mapping: &Value) -> Value {
    if mapping.is_array() {
        json!(mapping.to_string())
    } else {
        Value::Null
    }
}
pub(super) async fn plate_gate(tx: &mut Tx) -> ApiResult<bool> {
    Ok(tx
        .setting("require_plate_clear")
        .await?
        .is_some_and(|v| v.eq_ignore_ascii_case("true") || v == "1"))
}

async fn stage_archive(
    app: &App,
    src: &Value,
    slice: &source::Slice,
) -> ApiResult<(tempfile::TempDir, Value)> {
    let root = app.data_dir.join("archive");
    tokio::fs::create_dir_all(&root).await?;
    if !tokio::fs::symlink_metadata(&root).await?.is_dir() {
        return Err(ApiError::bad("Invalid archive location"));
    }
    let dir = tempfile::Builder::new()
        .prefix("queue-")
        .tempdir_in(&root)?;
    let name = source::filename(src)?;
    let destination = dir.path().join(name);
    let file = slice
        .path
        .as_ref()
        .ok_or_else(|| ApiError::bad("Missing file"))?;
    let bytes = tokio::fs::copy(file, &destination).await?;
    let relative = |path: &std::path::Path| {
        path.strip_prefix(&app.data_dir)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(|_| ApiError::bad("Invalid archive path"))
    };
    let mut row = fields(source::metadata(src), source::DETAILS);
    row["bed_temperature"] = source::metadata(src)["bed_temperature"].clone();
    slice.detail(&mut row);
    row["filename"] = json!(name);
    row["file_path"] = json!(relative(&destination)?);
    row["file_size"] = json!(bytes);
    row["content_hash"] = src["file_hash"].clone();
    row["print_name"] = json!(source::name(src));
    row["extra_data"] = src["file_metadata"].clone();
    if let Some(thumb) = src["thumbnail_path"].as_str()
        && let Ok(path) = app.file(thumb)
    {
        let copied = dir.path().join("thumbnail.png");
        if copied != destination && tokio::fs::copy(path, &copied).await.is_ok() {
            row["thumbnail_path"] = json!(relative(&copied)?);
        }
    }
    Ok((dir, row))
}
