use super::*;
use std::collections::{BTreeSet, HashMap};

const OPTIONS: &[&str] = &[
    "printer_id",
    "scheduled_time",
    "require_previous_success",
    "auto_off_after",
    "manual_start",
    "bed_levelling",
    "flow_cali",
    "vibration_cali",
    "layer_inspect",
    "timelapse",
    "use_ams",
    "nozzle_offset_cali",
    "preheat_override",
    "preheat_chamber_target_override",
    "gcode_injection",
];
const MAPPINGS: &[&str] = &["ams_mapping", "nozzle_mapping", "filament_overrides"];
const TARGET: &[&str] = &["target_model", "target_location", "plate_id"];
const CREATE: &[&str] = &[
    "archive_id",
    "library_file_id",
    "batch_id",
    "project_id",
    "skip_filament_check",
    "cleanup_library_after_dispatch",
];

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Create,
    Edit,
    Bulk,
}

fn validate(input: &Value, mode: Mode) -> ApiResult<Value> {
    let Some(map) = input.as_object() else {
        return Err(ApiError::invalid("Expected a JSON object"));
    };
    let mut out = json!({});
    for (name, value) in map {
        let key = name.as_str();
        if !(OPTIONS.contains(&key)
            || (mode != Mode::Bulk && (TARGET.contains(&key) || MAPPINGS.contains(&key)))
            || (mode == Mode::Create && CREATE.contains(&key))
            || (mode == Mode::Edit && key == "position"))
        {
            continue;
        }
        let invalid = || ApiError::invalid(format!("Invalid {key}"));
        let v = match key {
            "printer_id"
            | "archive_id"
            | "library_file_id"
            | "batch_id"
            | "project_id"
            | "plate_id"
            | "position"
            | "preheat_chamber_target_override" => {
                let min = if matches!(key, "position" | "preheat_chamber_target_override") {
                    0
                } else {
                    1
                };
                let max = if key == "preheat_chamber_target_override" {
                    60
                } else {
                    i64::from(i32::MAX)
                };
                if !value.is_null() && !value.as_i64().is_some_and(|n| (min..=max).contains(&n)) {
                    return Err(invalid());
                }
                if key == "position" && value.is_null() {
                    return Err(invalid());
                }
                value.clone()
            }
            "scheduled_time" if !value.is_null() => {
                json!(timestamp(text(value)).ok_or_else(invalid)?.to_rfc3339())
            }
            "target_model" | "target_location" if !value.is_null() => {
                let s = value.as_str().ok_or_else(invalid)?.trim();
                let s = if key == "target_model" {
                    source::model(s)
                } else {
                    s
                };
                if s.contains('\0')
                    || s.chars().count() > if key == "target_model" { 50 } else { 100 }
                {
                    return Err(invalid());
                }
                if s.is_empty() { Value::Null } else { json!(s) }
            }
            "preheat_override" => {
                if !matches!(text(value), "inherit" | "on" | "off") {
                    return Err(invalid());
                }
                value.clone()
            }
            "ams_mapping" | "nozzle_mapping" | "filament_overrides" if !value.is_null() => {
                let values = value.as_array().ok_or_else(invalid)?;
                if values.len() > 256
                    || values.iter().any(|v| {
                        if key == "filament_overrides" {
                            !v.is_object()
                                || !v["slot_id"]
                                    .as_u64()
                                    .is_some_and(|n| (1..=256).contains(&n))
                                || ["type", "color", "color_name"].iter().any(|k| {
                                    !v[*k].is_null()
                                        && !v[*k].as_str().is_some_and(|s| s.len() <= 255)
                                })
                                || (!v["force_color_match"].is_null()
                                    && !v["force_color_match"].is_boolean())
                        } else {
                            !v.as_i64().is_some_and(|n| (-1..=255).contains(&n))
                        }
                    })
                {
                    return Err(invalid());
                }
                if values.is_empty() {
                    Value::Null
                } else {
                    json!(value.to_string())
                }
            }
            "target_model" | "target_location" | "scheduled_time" | "ams_mapping"
            | "nozzle_mapping" | "filament_overrides" => Value::Null,
            _ => json!(value.as_bool().ok_or_else(invalid)?),
        };
        out[key] = v;
    }
    if !input["material_confirmation"].is_null()
        && !input["material_confirmation"].as_str().is_some_and(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        })
    {
        return Err(ApiError::invalid("Invalid material confirmation"));
    }
    Ok(out)
}

fn merge(row: &Value, changes: &Value) -> Value {
    let mut merged = row.clone();
    if let Some(fields) = changes.as_object() {
        for (k, v) in fields {
            merged[k] = v.clone();
        }
    }
    merged
}

fn target_matches(row: &Value, p: &Value) -> bool {
    p["is_active"] == true
        && (row["target_location"].is_null() || row["target_location"] == p["location"])
        && source::model(text(&p["model"])).eq_ignore_ascii_case(text(&row["target_model"]))
}
async fn validate_target(
    tx: &mut Tx,
    actor: &Actor,
    row: &Value,
    src: &Value,
) -> ApiResult<Option<Value>> {
    if let Some(pid) = row["printer_id"].as_i64() {
        actor.printer(pid)?;
        if !row["target_model"].is_null() {
            return Err(ApiError::bad(
                "Cannot specify both printer_id and target_model",
            ));
        }
        let p = tx
            .one("printers", json!({"id":pid}))
            .await?
            .ok_or_else(|| ApiError::bad("Printer not found"))?;
        source::compatible(src, &p)?;
        return Ok(Some(p));
    }
    scope(actor, row)?;
    if let Some(model) = row["target_model"].as_str() {
        let printers = tx.find("printers", json!({"is_active":true})).await?;
        let targets: Vec<_> = printers.iter().filter(|p| target_matches(row, p)).collect();
        if targets.is_empty() {
            return Err(ApiError::bad(format!(
                "No active printers for model: {model}"
            )));
        }
        for p in targets {
            source::compatible(src, p)?;
        }
    }
    Ok(None)
}
fn authorize_source(actor: &Actor, row: &Value, src: &Value) -> ApiResult<()> {
    if !row["archive_id"].is_null() {
        scope(actor, src)?;
        if !src["deleted_at"].is_null()
            || (!actor.owns(owner(src)) && !actor.has("archives:read_all"))
        {
            return Err(ApiError::not_found("Archive not found"));
        }
        actor.access("archives:reprint", owner(src))?;
    } else {
        if !src["deleted_at"].is_null() {
            return Err(ApiError::bad("Library file not found"));
        }
        if !actor.owns(owner(src)) && !actor.has("library:read_all") {
            return Err(ApiError::not_found("Library file not found"));
        }
        if row["cleanup_library_after_dispatch"] == true {
            actor.access("library:delete", owner(src))?;
        }
        source::filename(src)?;
    }
    Ok(())
}

async fn checked(
    app: &App,
    row: &Value,
    printer: &Value,
    src: &Value,
    slice: &source::Slice,
    provided: &Value,
) -> ApiResult<Value> {
    let mut options = row.clone();
    decode_arrays(&mut options);
    let status = app.status(id(printer)?).await?;
    let result = material::check(&options, printer, &status, src, slice).await?;
    if !provided.is_null() {
        if !array(&result["blocking"]).is_empty() {
            return Err(ApiError::conflict(
                array(&result["blocking"])
                    .iter()
                    .map(text)
                    .collect::<Vec<_>>()
                    .join(" "),
            ));
        }
        if *provided != result["confirmation_key"] {
            return Err(ApiError::conflict(
                "Printer or file requirements changed. Check and confirm them again.",
            ));
        }
    }
    Ok(result)
}
async fn confirm(tx: &mut Tx, item_id: i64, key: &Value) -> ApiResult<()> {
    tx.delete_where(CONFIRMATIONS, json!({"queue_item_id":item_id}))
        .await?;
    if !key.is_null() {
        tx.insert(
            CONFIRMATIONS,
            json!({"queue_item_id":item_id,"confirmation_key":key}),
        )
        .await?;
    }
    Ok(())
}

fn required_types(row: &Value, slice: &source::Slice) -> Value {
    if row["target_model"].is_null() {
        return Value::Null;
    }
    let overrides: Value =
        serde_json::from_str(text(&row["filament_overrides"])).unwrap_or_default();
    let kinds: BTreeSet<_> = slice
        .filaments
        .iter()
        .chain(array(&overrides))
        .filter_map(|f| f["type"].as_str())
        .filter(|s| !s.is_empty())
        .collect();
    if kinds.is_empty() {
        Value::Null
    } else {
        json!(json!(kinds).to_string())
    }
}

pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    Ok(Json(enqueue(&app, &actor, input).await?))
}
pub(super) async fn material_check(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    Ok(Json(prepare(&app, &actor, input, true, None).await?))
}

/// Add a job or quantity batch. The returned object describes its first item.
///
/// # Errors
/// Returns permission, source, target, material validation or storage failures.
pub async fn enqueue(app: &App, actor: &Actor, input: Value) -> ApiResult<Value> {
    prepare(app, actor, input, false, None).await
}

/// Couple the queue insertion, session version and explicit plate acknowledgement.
///
/// # Errors
/// Rejects stale session data, missing permissions, occupied printers and unsafe material choices.
pub async fn enqueue_calibration(
    app: &App,
    actor: &Actor,
    input: Value,
    session_id: i64,
    version: i64,
    step: &str,
) -> ApiResult<Value> {
    actor.require("printers:clear_plate")?;
    if input["plate_clear"] != true {
        return Err(ApiError::invalid("Confirm the build plate is clear"));
    }
    let mut job = fields(
        &input,
        &["printer_id", "library_file_id", "use_ams", "ams_mapping"],
    );
    job["flow_cali"] = json!(false);
    job["vibration_cali"] = json!(false);
    let check = prepare(app, actor, job.clone(), true, None).await?;
    if !array(&check["blocking"]).is_empty() {
        return Err(ApiError::conflict(
            array(&check["blocking"])
                .iter()
                .map(text)
                .collect::<Vec<_>>()
                .join(" "),
        ));
    }
    job["material_confirmation"] = check["confirmation_key"].clone();
    prepare(app, actor, job, false, Some((session_id, version, step))).await
}

async fn prepare(
    app: &App,
    actor: &Actor,
    input: Value,
    check_only: bool,
    calibration: Option<(i64, i64, &str)>,
) -> ApiResult<Value> {
    actor.require("queue:create")?;
    let mut values = validate(&input, Mode::Create)?;
    if !values["library_file_id"].is_null() && !values["archive_id"].is_null() {
        return Err(ApiError::bad("Choose one print source"));
    }
    let (table, key) = source::key(&values)?;
    let src = app.db.one(table, json!({"id":key})).await?.ok_or_else(|| {
        ApiError::bad(if table == LIBRARY {
            "Library file not found"
        } else {
            "Archive not found"
        })
    })?;
    authorize_source(actor, &values, &src)?;
    let quantity = input
        .get("quantity")
        .unwrap_or(&json!(1))
        .as_i64()
        .filter(|n| *n <= 1000)
        .ok_or_else(|| ApiError::invalid("Invalid quantity"))?
        .max(1);
    let insert_at_top = match input.get("insert_at_top") {
        Some(v) => v
            .as_bool()
            .ok_or_else(|| ApiError::invalid("Invalid insert_at_top"))?,
        None => false,
    };
    let position = if input["insert_position"].is_null() {
        None
    } else {
        Some(
            input["insert_position"]
                .as_i64()
                .ok_or_else(|| ApiError::invalid("Invalid insert position"))?,
        )
    };
    let provided = &input["material_confirmation"];
    let needs_check = check_only || !provided.is_null();
    let slice = if needs_check || !values["plate_id"].is_null() || !values["target_model"].is_null()
    {
        source::inspect(app, &src, &values["plate_id"]).await?
    } else {
        source::Slice::default()
    };
    let selected = if needs_check {
        let Some(pid) = values["printer_id"].as_i64() else {
            return Err(ApiError::bad(
                "Select a printer and source before confirming material.",
            ));
        };
        actor.printer(pid)?;
        let p = app
            .db
            .one("printers", json!({"id":pid}))
            .await?
            .ok_or_else(|| ApiError::bad("Printer not found"))?;
        source::compatible(&src, &p)?;
        let result = checked(
            app,
            &values,
            &p,
            &src,
            &slice,
            if check_only { &Value::Null } else { provided },
        )
        .await?;
        if check_only {
            if !values["target_model"].is_null() {
                return Err(ApiError::bad(
                    "Cannot specify both printer_id and target_model",
                ));
            }
            return Ok(result);
        }
        Some(p)
    } else {
        None
    };
    let mut tx = app.db.begin().await?;
    let current = tx.get(table, key).await?;
    authorize_source(actor, &values, &current)?;
    if current != src {
        return Err(ApiError::conflict(
            "Print source changed. Check the file again.",
        ));
    }
    let printer = validate_target(&mut tx, actor, &values, &current).await?;
    if selected.as_ref().is_some_and(|p| {
        printer
            .as_ref()
            .is_none_or(|current| current["provider"] != p["provider"])
    }) {
        return Err(ApiError::conflict(
            "Printer changed. Check the material again.",
        ));
    }
    if let Some(pid) = values["project_id"].as_i64() {
        tx.get("projects", pid).await?;
    }
    if let Some(batch_id) = values["batch_id"].as_i64() {
        let batch = tx.get(BATCHES, batch_id).await?;
        batches::members(&mut tx, actor, batch_id).await?;
        if !actor.owns(owner(&batch)) && !actor.has("queue:update_all") {
            return Err(ApiError::not_found("Batch not found"));
        }
        if batch["status"] != "active" {
            return Err(ApiError::bad("Cannot add items to a non-active batch"));
        }
    } else if quantity > 1 {
        let name = source::name(&src)
            .replace(".gcode.3mf", "")
            .replace(".3mf", "")
            .chars()
            .take(245)
            .collect::<String>();
        let batch=tx.insert(BATCHES,json!({"name":format!("{name} ×{quantity}"),"archive_id":values["archive_id"],"library_file_id":values["library_file_id"],"quantity":quantity,"status":"active","created_by_id":actor.user_id})).await?;
        values["batch_id"] = batch["id"].clone();
    }
    let pending = tx
        .find(
            QUEUE,
            json!({"printer_id":values["printer_id"],"status":"pending"}),
        )
        .await?;
    if calibration.is_some()
        && (!pending.is_empty()
            || tx
                .one(
                    QUEUE,
                    json!({"printer_id":values["printer_id"],"status":"printing"}),
                )
                .await?
                .is_some())
    {
        return Err(ApiError::conflict(
            "Finish this printer's queue before starting calibration",
        ));
    }
    let last = pending
        .iter()
        .filter_map(|r| r["position"].as_i64())
        .max()
        .unwrap_or_default()
        .max(0);
    if last > i64::from(i32::MAX) - quantity {
        return Err(ApiError::conflict("Queue position limit exceeded"));
    }
    let start = position
        .unwrap_or(if insert_at_top { 1 } else { last + 1 })
        .clamp(1, last + 1);
    for row in pending {
        if let Some(pos) = row["position"].as_i64().filter(|n| *n >= start) {
            tx.update(QUEUE, id(&row)?, json!({"position":pos+quantity}))
                .await?;
        }
    }
    values["status"] = json!("pending");
    values["created_by_id"] = json!(actor.user_id);
    values["print_time_seconds"] = slice.seconds.map_or_else(
        || source::metadata(&src)["print_time_seconds"].clone(),
        |t| json!(t),
    );
    values["required_filament_types"] = required_types(&values, &slice);
    let mut first = None;
    for offset in 0..quantity {
        values["position"] = json!(start + offset);
        let row = tx.insert(QUEUE, values.clone()).await?;
        if !provided.is_null() {
            confirm(&mut tx, id(&row)?, provided).await?;
        }
        first.get_or_insert(row);
    }
    let row = first.ok_or_else(|| ApiError::internal("No items were added"))?;
    if let Some((session_id, version, step)) = calibration {
        let session = tx.get("calibration_sessions", session_id).await?;
        if session["version"] != version
            || session["printer_id"] != values["printer_id"]
            || !session["saved_profile_id"].is_null()
        {
            return Err(ApiError::conflict(
                "Session changed, reload before printing",
            ));
        }
        let next = version
            .checked_add(1)
            .ok_or_else(|| ApiError::conflict("Invalid session version"))?;
        let mut prints = session["prints"].clone();
        if !prints.is_object() {
            return Err(ApiError::conflict("Invalid session prints"));
        }
        prints[step] = row["id"].clone();
        let updated = tx
            .update(
                "calibration_sessions",
                session_id,
                json!({"prints":prints,"version":next}),
            )
            .await?;
        let pid = values["printer_id"]
            .as_i64()
            .ok_or_else(|| ApiError::invalid("Missing calibration printer"))?;
        tx.update("printers", pid, json!({"awaiting_plate_clear":false}))
            .await?;
        tx.commit().await?;
        return Ok(updated);
    }
    tx.commit().await?;
    // The job already exists. Enrichment failures must not invite a second submission.
    match present(app, row.clone(), &mut Relations::default()).await {
        Ok(response) => Ok(response),
        Err(error) => {
            tracing::warn!(item=?row["id"], status=?error.status, "Queue response enrichment failed");
            let mut row = row;
            decode_arrays(&mut row);
            let mut result = summary(&row);
            result["material_confirmation"] = provided.clone();
            Ok(result)
        }
    }
}

// Keep related rows in a request-local cache for quantity batches.
#[derive(Default)]
struct Relations {
    rows: HashMap<(&'static str, i64), Value>,
    /// Every confirmation of the presented items, once preloaded.
    confirmations: Option<HashMap<i64, Value>>,
    plates: HashMap<(String, i64), source::Slice>,
}
impl Relations {
    /// Read everything a list refers to with one query per table.
    async fn preload(app: &App, items: &[Value]) -> ApiResult<Self> {
        let mut known = Self::default();
        let mut tx = app.db.read().await?;
        for (table, key) in [(ARCHIVES, "archive_id"), (LIBRARY, "library_file_id")] {
            let ids: BTreeSet<_> = items.iter().filter_map(|r| r[key].as_i64()).collect();
            let mut query = tx.select(table, &json!({}))?;
            query.in_ids("id", &ids.iter().copied().collect::<Vec<_>>())?;
            for row in query.rows(&mut tx).await? {
                known.rows.insert((table, id(&row)?), row);
            }
            for missing in ids {
                known.rows.entry((table, missing)).or_default();
            }
        }
        let ids = items.iter().map(id).collect::<ApiResult<Vec<_>>>()?;
        let mut query = tx.select(CONFIRMATIONS, &json!({}))?;
        query.in_ids("queue_item_id", &ids)?;
        let mut confirmations = HashMap::new();
        for mut row in query.rows(&mut tx).await? {
            if let Some(item) = row["queue_item_id"].as_i64() {
                confirmations.insert(item, row["confirmation_key"].take());
            }
        }
        known.confirmations = Some(confirmations);
        Ok(known)
    }
    async fn lookup(&mut self, app: &App, table: &'static str, key: &Value) -> ApiResult<&Value> {
        let Some(n) = key.as_i64() else {
            return Ok(&Value::Null);
        };
        let entry = self.rows.entry((table, n));
        Ok(match entry {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => e.insert(
                app.db
                    .one(table, json!({"id":n}))
                    .await?
                    .unwrap_or_default(),
            ),
        })
    }
}

fn summary(row: &Value) -> Value {
    let mut result = fields(
        row,
        &[
            "id",
            "position",
            "status",
            "waiting_reason",
            "filament_short",
            "been_jumped",
            "created_by_id",
            "started_by_id",
            "created_at",
            "started_at",
            "completed_at",
            "error_message",
            "required_filament_types",
        ],
    );
    for key in OPTIONS.iter().chain(CREATE).chain(MAPPINGS).chain(TARGET) {
        result[*key] = row[*key].clone();
    }
    result
}

async fn present(app: &App, mut row: Value, relations: &mut Relations) -> ApiResult<Value> {
    decode_arrays(&mut row);
    let mut result = summary(&row);
    result["material_confirmation"] = match &mut relations.confirmations {
        Some(known) => known.remove(&id(&row)?).unwrap_or_default(),
        None => app
            .db
            .one(CONFIRMATIONS, json!({"queue_item_id":row["id"]}))
            .await?
            .unwrap_or_default()["confirmation_key"]
            .take(),
    };
    result["dispatch_progress"] = Value::Null;
    if row["status"] == "printing" && !row["start_reconcile_after"].is_null() {
        let start = if row["started_at"].is_null() {
            &row["created_at"]
        } else {
            &row["started_at"]
        };
        result["dispatch_progress"] =
            json!({"stage":"awaiting_printer","started_at":start,"stage_started_at":start});
    }
    for (field, table, key, col) in [
        ("created_by_username", "users", "created_by_id", "username"),
        ("started_by_username", "users", "started_by_id", "username"),
        ("batch_name", BATCHES, "batch_id", "name"),
        ("printer_name", "printers", "printer_id", "name"),
    ] {
        result[field] = relations.lookup(app, table, &row[key]).await?[col].clone();
    }
    result["archive_deleted"] = json!(false);
    for field in source::DETAILS {
        result[*field] = Value::Null;
    }
    for (table, key, name, thumb) in [
        (ARCHIVES, "archive_id", "archive_name", "archive_thumbnail"),
        (
            LIBRARY,
            "library_file_id",
            "library_file_name",
            "library_file_thumbnail",
        ),
    ] {
        let src = relations.lookup(app, table, &row[key]).await?;
        result[name] = Value::Null;
        result[thumb] = Value::Null;
        if src.is_null() {
            continue;
        }
        if !src["deleted_at"].is_null() {
            if table == ARCHIVES {
                result["archive_deleted"] = json!(true);
            }
            continue;
        }
        result[name] = json!(source::name(src));
        result[thumb] = src["thumbnail_path"].clone();
        if table == LIBRARY && !row["archive_id"].is_null() {
            continue;
        }
        for k in source::DETAILS {
            result[*k] = source::metadata(src)[*k].clone();
        }
        if let Some(plate) = row["plate_id"].as_i64() {
            let file = fields(src, &["file_path", "folder_id", "is_external"]);
            let key = (text(&file["file_path"]).to_owned(), plate);
            let info = match relations.plates.entry(key) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let mut info = source::inspect(app, &file, &row["plate_id"]).await?;
                    // A list response only needs the metadata, not one snapshot per plate.
                    info.bind_path(None);
                    e.insert(info)
                }
            };
            info.detail(&mut result);
        }
    }
    Ok(result)
}
#[derive(Deserialize)]
pub(super) struct Filter {
    printer_id: Option<i64>,
    status: Option<String>,
    target_model: Option<String>,
}
pub(super) async fn list(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(filter): Query<Filter>,
) -> Response {
    require_any(&actor, "queue:read")?;
    let mut model = filter.target_model.filter(|s| !s.is_empty());
    if let Some(pid) = filter.printer_id.filter(|n| *n != -1) {
        actor.printer(pid)?;
        if model.is_none() {
            model = app
                .db
                .one("printers", json!({"id":pid}))
                .await?
                .and_then(|p| p["model"].as_str().map(String::from));
        }
    }
    let mut filters = json!({});
    if let Some(status) = filter.status.filter(|s| !s.is_empty()) {
        filters["status"] = json!(status);
    }
    if !actor.has("queue:read_all") {
        filters["created_by_id"] = json!(actor.user_id);
    }
    let mut rows = app.db.find(QUEUE, filters).await?;
    rows.retain(|r| {
        let matches_model = model
            .as_deref()
            .is_some_and(|m| source::model(m).eq_ignore_ascii_case(text(&r["target_model"])));
        actor.can_access("queue:read", owner(r))
            && scope(&actor, r).is_ok()
            && match filter.printer_id {
                Some(-1) => r["printer_id"].is_null(),
                Some(pid) => r["printer_id"] == pid || (r["printer_id"].is_null() && matches_model),
                None => model.is_none() || matches_model,
            }
    });
    rows.sort_by_key(|r| {
        (
            r["printer_id"].as_i64(),
            r["position"].as_i64(),
            r["id"].as_i64(),
        )
    });
    let mut result = Vec::with_capacity(rows.len());
    let mut relations = Relations::preload(&app, &rows).await?;
    for row in rows {
        result.push(present(&app, row, &mut relations).await?);
    }
    Ok(Json(Value::Array(result)))
}
pub(super) async fn show(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item_id): Path<i64>,
) -> Response {
    require_any(&actor, "queue:read")?;
    let row = app.db.get(QUEUE, item_id).await?;
    scope(&actor, &row)?;
    if !actor.can_access("queue:read", owner(&row)) {
        return Err(ApiError::not_found("Queue item not found"));
    }
    Ok(Json(present(&app, row, &mut Relations::default()).await?))
}
fn pending(actor: &Actor, row: &Value, starting: bool) -> ApiResult<()> {
    scope(actor, row)?;
    if !starting || owner(row).is_some() {
        actor.access("queue:update", owner(row))?;
    }
    if row["status"] != "pending" {
        return Err(ApiError::bad("Can only update pending items"));
    }
    Ok(())
}
async fn unchanged(tx: &mut Tx, row: &Value) -> ApiResult<()> {
    if tx.get(QUEUE, id(row)?).await? != *row {
        return Err(ApiError::conflict("Queue item changed, please try again"));
    }
    Ok(())
}

pub(super) async fn update(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item_id): Path<i64>,
    Json(input): Json<Value>,
) -> Response {
    require_any(&actor, "queue:update")?;
    let item = app.db.get(QUEUE, item_id).await?;
    pending(&actor, &item, false)?;
    let mut changes = validate(&input, Mode::Edit)?;
    let merged = merge(&item, &changes);
    let confirmation = input.get("material_confirmation");
    let source_changed = [
        "printer_id",
        "target_model",
        "target_location",
        "plate_id",
        "filament_overrides",
        "ams_mapping",
        "nozzle_mapping",
        "use_ams",
    ]
    .iter()
    .any(|k| item[*k] != merged[*k]);
    let mut original = None;
    if source_changed || confirmation.is_some_and(|c| !c.is_null()) {
        let (table, key) = source::key(&merged)?;
        let src = app.db.get(table, key).await?;
        let slice = source::inspect(&app, &src, &merged["plate_id"]).await?;
        if let Some(c) = confirmation.filter(|c| !c.is_null()) {
            let pid = merged["printer_id"]
                .as_i64()
                .ok_or_else(|| ApiError::bad("Select a printer before confirming material."))?;
            actor.printer(pid)?;
            let p = app.db.get("printers", pid).await?;
            checked(&app, &merged, &p, &src, &slice, c).await?;
        }
        if source_changed {
            changes["required_filament_types"] = required_types(&merged, &slice);
            changes["print_time_seconds"] = slice.seconds.map_or_else(
                || source::metadata(&src)["print_time_seconds"].clone(),
                |s| json!(s),
            );
        }
        original = Some((table, key, src));
    }
    let mut tx = app.db.begin().await?;
    unchanged(&mut tx, &item).await?;
    if let Some((table, key, src)) = original {
        if tx.get(table, key).await? != src {
            return Err(ApiError::conflict("Print source changed"));
        }
        validate_target(&mut tx, &actor, &merged, &src).await?;
    }
    if source_changed || confirmation.is_some() {
        confirm(&mut tx, item_id, confirmation.unwrap_or(&Value::Null)).await?;
    }
    let row = if changes == json!({}) {
        item
    } else {
        tx.update(QUEUE, item_id, changes).await?
    };
    tx.commit().await?;
    Ok(Json(present(&app, row, &mut Relations::default()).await?))
}

pub(super) async fn bulk(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(input): Json<Value>,
) -> Response {
    require_any(&actor, "queue:update")?;
    let ids = batches::item_ids(&input)?;
    if ids.is_empty() {
        return Err(ApiError::bad("No item IDs provided"));
    }
    let changes = validate(&input, Mode::Bulk)?;
    if changes == json!({}) {
        return Err(ApiError::bad("No fields to update"));
    }
    let mut tx = app.db.begin().await?;
    if let Some(pid) = changes["printer_id"].as_i64() {
        actor.printer(pid)?;
        if tx.one("printers", json!({"id":pid})).await?.is_none() {
            return Err(ApiError::bad("Printer not found"));
        }
    }
    let (mut updated, mut skipped) = (0, 0);
    for item_id in ids {
        let Some(row) = tx.one(QUEUE, json!({"id":item_id})).await? else {
            continue;
        };
        scope(&actor, &row)?;
        if row["status"] != "pending" || !actor.can_access("queue:update", owner(&row)) {
            skipped += 1;
            continue;
        }
        let mut patch = changes.clone();
        if !patch["printer_id"].is_null() {
            patch["target_model"] = Value::Null;
            patch["target_location"] = Value::Null;
            patch["required_filament_types"] = Value::Null;
        }
        let merged = merge(&row, &patch);
        if row["printer_id"] != merged["printer_id"] {
            let (table, n) = source::key(&row)?;
            let src = tx.get(table, n).await?;
            validate_target(&mut tx, &actor, &merged, &src).await?;
        }
        if row["printer_id"] != merged["printer_id"] || row["use_ams"] != merged["use_ams"] {
            confirm(&mut tx, item_id, &Value::Null).await?;
        }
        tx.update(QUEUE, item_id, patch).await?;
        updated += 1;
    }
    tx.commit().await?;
    let mut message = format!("Updated {updated} items");
    if skipped > 0 {
        message.push_str(&format!(", skipped {skipped} non-pending/not-owned"));
    }
    Ok(Json(
        json!({"updated_count":updated,"skipped_count":skipped,"message":message}),
    ))
}

#[derive(Deserialize)]
pub(super) struct Order {
    items: Vec<Position>,
}
#[derive(Deserialize)]
struct Position {
    id: i64,
    position: i32,
}
pub(super) async fn reorder(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(order): Json<Order>,
) -> Response {
    actor.require("queue:update_all")?;
    let mut positions = BTreeSet::new();
    if order.items.iter().any(|p| !positions.insert(p.position)) {
        return Err(ApiError::invalid("Duplicate positions in reorder request"));
    }
    let mut tx = app.db.begin().await?;
    for p in &order.items {
        if let Some(item) = tx.one(QUEUE, json!({"id":p.id})).await? {
            scope(&actor, &item)?;
            if item["status"] == "pending" {
                tx.update(QUEUE, p.id, json!({"position":p.position}))
                    .await?;
            }
        }
    }
    tx.commit().await?;
    Ok(Json(
        json!({"message":format!("Reordered {} items",order.items.len())}),
    ))
}

pub(super) async fn resume(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Response {
    actor.require("queue:update_all")?;
    actor.printer(pid)?;
    let mut tx = app.db.begin().await?;
    tx.get("printers", pid).await?;
    let mut acknowledged = 0;
    for status in ["failed", "aborted"] {
        acknowledged += tx
            .update_where(
                QUEUE,
                json!({"printer_id":pid,"status":status,"gate_acknowledged":false}),
                json!({"gate_acknowledged":true}),
            )
            .await?;
    }
    let restored = tx
        .update_where(
            QUEUE,
            json!({"printer_id":pid,"status":"skipped","error_message":PREVIOUS_FAILURE}),
            json!({"status":"pending","error_message":null,"completed_at":null}),
        )
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"acknowledged":acknowledged,"restored":restored}),
    ))
}

pub(super) async fn delete(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item_id): Path<i64>,
) -> Response {
    require_any(&actor, "queue:delete")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(QUEUE, item_id).await?;
    scope(&actor, &row)?;
    actor.access("queue:delete", owner(&row))?;
    if row["status"] == "printing" {
        return Err(ApiError::bad(
            "Cannot delete item that is currently printing",
        ));
    }
    tx.delete(QUEUE, item_id).await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"Queue item deleted"})))
}

pub(super) async fn cancel(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item_id): Path<i64>,
) -> Response {
    require_any(&actor, "queue:update")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(QUEUE, item_id).await?;
    pending(&actor, &row, false)?;
    tx.update(
        QUEUE,
        item_id,
        json!({"status":"cancelled","completed_at":now()}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"message":"Queue item cancelled"})))
}

pub(super) async fn stop(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item_id): Path<i64>,
) -> Response {
    require_any(&actor, "queue:update")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(QUEUE, item_id).await?;
    scope(&actor, &row)?;
    actor.access("queue:update", owner(&row))?;
    if row["status"] != "printing" {
        return Err(ApiError::bad("Can only stop items that are printing"));
    }
    // Only the worker may deliver this intent. It first matches the live provider job.
    if row["cancel_requested_at"].is_null() {
        tx.update(QUEUE, item_id, json!({"cancel_requested_at":now()}))
            .await?;
    }
    tx.commit().await?;
    Ok(Json(json!({"message":"Print stop requested"})))
}

#[derive(Deserialize)]
pub(super) struct Start {
    #[serde(default)]
    skip_filament_check: bool,
}
pub(super) async fn start(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(item_id): Path<i64>,
    Query(start): Query<Start>,
) -> Response {
    require_any(&actor, "queue:update")?;
    let item = app.db.get(QUEUE, item_id).await?;
    pending(&actor, &item, true)?;
    let mut changes = json!({"manual_start":false,"filament_short":false});
    if start.skip_filament_check {
        changes["skip_filament_check"] = json!(true);
    } else if let Some(pid) = item["printer_id"].as_i64()
        && !item["ams_mapping"].is_null()
        && !material::enabled(&app, "disable_filament_warnings").await?
    {
        let (table, key) = source::key(&item)?;
        let src = app.db.get(table, key).await?;
        let slice = source::inspect(&app, &src, &item["plate_id"]).await?;
        let status = app.status(pid).await?;
        let stock = material::stock(&app, pid, &status).await?;
        let mut options = item.clone();
        decode_arrays(&mut options);
        let deficit = material::deficits(&options, &slice, &status, &stock);
        if !deficit.is_empty() {
            return Err(ApiError::structured(
                409,
                json!({"code":"insufficient_filament","deficit":deficit}),
            ));
        }
    }
    if owner(&item).is_none() && actor.user_id.is_some() {
        changes["started_by_id"] = json!(actor.user_id);
    }
    let mut tx = app.db.begin().await?;
    unchanged(&mut tx, &item).await?;
    let row = tx.update(QUEUE, item_id, changes).await?;
    tx.commit().await?;
    Ok(Json(present(&app, row, &mut Relations::default()).await?))
}
