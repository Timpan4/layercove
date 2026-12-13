use super::*;

const ACCOUNT: &str = "slicer_profile_accounts";
const PROFILE: &str = "slicer_profiles";
const REV: &str = "slicer_profile_revisions";
const ACTIVE: &str = "slicer_profile_activations";

async fn bundled(app: &App) -> ApiResult<Vec<Value>> {
    let mut profiles = sidecar::discovery(app, &orca_url(app).await?, "profiles/bundled")
        .await
        .map_err(|_| ApiError::unavailable("Cannot load bundled filament profiles"))?;
    let Value::Array(mut list) = profiles["filament"].take() else {
        return Err(ApiError::unavailable("Bundled filaments unavailable"));
    };
    list.retain(|entry| entry["content"].is_object() && entry["name"].is_string());
    Ok(list)
}
fn generic_name(n: &str) -> bool {
    n.strip_prefix("Generic ")
        .and_then(|s| s.strip_suffix(" @System"))
        .is_some_and(|s| !s.trim().is_empty())
}
pub(super) async fn generic(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
) -> Reply {
    actor.require("printers:read")?;
    let mut names = std::collections::BTreeSet::new();
    for entry in bundled(&app).await? {
        if let Some(name) = entry["name"].as_str().filter(|s| generic_name(s)) {
            names.insert(name.to_owned());
        }
    }
    Ok(Json(json!(names)))
}
async fn active(tx: &mut Tx, actor: &Actor, pid: i64) -> ApiResult<(Value, Value, Value)> {
    let unavailable = || ApiError::conflict("Select an available active filament revision");
    let profile = tx
        .one(
            PROFILE,
            json!({"id":pid,"profile_type":"filament","tombstoned_at":null}),
        )
        .await?
        .ok_or_else(unavailable)?;
    let acc = tx.get(ACCOUNT, positive(&profile["account_id"])?).await?;
    if acc["sync_frozen"] == true
        || acc["sharing_state"] != "shared" && acc["user_id"] != json!(actor.user_id)
    {
        return Err(unavailable());
    }
    let link = tx
        .one(ACTIVE, json!({"profile_id":pid}))
        .await?
        .ok_or_else(unavailable)?;
    let rev = tx
        .one(
            REV,
            json!({"id":link["revision_id"],"profile_id":pid,"review_state":"approved"}),
        )
        .await?
        .ok_or_else(unavailable)?;
    Ok((profile, acc, rev))
}

async fn limits(app: &App, content: &Value, pid: i64) -> ApiResult<Value> {
    let schema = sidecar::load_schema(app, &orca_url(app).await?, "filament")
        .await
        .map_err(|_| {
            ApiError::unavailable(
                "The configured sidecar must provide the pinned filament settings schema",
            )
        })?;
    let option = |name: &str| array(&schema["options"]).iter().find(|o| o["key"] == name);
    let mut result = json!({});
    for (step, field) in STEPS.iter().zip(SETTINGS) {
        let opt = option(field)
            .ok_or_else(|| ApiError::unavailable("Missing filament calibration settings"))?;
        result[step] = json!({"min":opt["min"],"max":opt["max"],"item_type":opt["item_type"],"units":opt["units"],"default":opt["default"]});
    }
    let temperature = &mut result["temperature"];
    let n = nozzle(&app.status(pid).await?, &json!(0));
    let max = number(&temperature["max"])
        .unwrap_or(500.)
        .min(500.)
        .min(number(&n["max_temperature"]).unwrap_or(500.));
    temperature["max"] = json!(max);
    let key = "nozzle_temperature_range_high";
    let recommended = if !content[key].is_null() {
        number(&content[key])
    } else if let Some(parent) = content["inherits"].as_str().filter(|n| !n.is_empty()) {
        bundled(app).await.ok().and_then(|items| {
            items
                .iter()
                .find(|v| v["name"] == parent)
                .and_then(|v| number(&v["content"][key]))
        })
    } else {
        option(key).and_then(|o| number(&o["default"]))
    };
    temperature["recommended_max"] = json!(recommended.filter(|n| *n > 0.));
    Ok(result)
}

// Only approve the revision created by this request. A pending review from
// sync belongs to its original review batch, including identical content.
async fn activate(
    tx: &mut Tx,
    actor: &Actor,
    profile: &Value,
    content: &Value,
    meta: Value,
    standard: bool,
) -> ApiResult<Value> {
    let mut hash_input = json!({"content":content,"metadata":meta});
    if standard {
        hash_input["display_name"] = profile["display_name"].clone();
    }
    let hash = digest(&hash_input);
    let pid = id(profile)?;
    let rev = if let Some(row) = tx
        .one(REV, json!({"profile_id":pid,"content_hash":hash}))
        .await?
    {
        if row["review_state"] != "approved" {
            return Err(ApiError::conflict(
                "This filament is rejected or waiting for review in the Shared catalog",
            ));
        }
        row
    } else {
        let batch=tx.insert("slicer_profile_review_batches",json!({"account_id":profile["account_id"],"status":"approved","summary":{"profiles":1,"revisions":1},"reviewed_at":now(),"reviewed_by_user_id":actor.user_id})).await?;
        tx.insert(REV,json!({"profile_id":pid,"review_batch_id":batch["id"],"content_hash":hash,"content":content,"review_state":"approved",
            "created_by_user_id":actor.user_id,"resolved_metadata":{"display_name":profile["display_name"],"metadata":meta}})).await?
    };
    let rid = id(&rev)?;
    tx.upsert(
        "slicer_profile_source_revisions",
        json!({"profile_id":pid}),
        json!({"revision_id":rid}),
    )
    .await?;
    tx.upsert(
        ACTIVE,
        json!({"profile_id":pid}),
        json!({"revision_id":rid,"activated_by_user_id":actor.user_id,"activated_at":now()}),
    )
    .await?;
    tx.insert("slicer_profile_activation_events",json!({"profile_id":pid,"revision_id":rid,"action":"activate","activated_by_user_id":actor.user_id})).await?;
    Ok(rev)
}

async fn generic_revision(tx: &mut Tx, actor: &Actor, entry: &Value) -> ApiResult<Value> {
    let invalid = || ApiError::new(502, "Invalid bundled profile");
    let remote = entry["stable_id"]
        .as_str()
        .or(entry["content_hash"].as_str())
        .filter(|s| !s.is_empty() && s.chars().count() <= 512)
        .ok_or_else(invalid)?;
    let content = &entry["content"];
    if !entry["content_hash"].is_null() && entry["content_hash"] != digest(content) {
        return Err(invalid());
    }
    let account=match tx.one(ACCOUNT,json!({"source":"standard","remote_account_id":"bundled"})).await?{
        Some(acc)=>acc,
        None=>tx.insert(ACCOUNT,json!({"source":"standard","remote_account_id":"bundled","sharing_state":"shared","consent_at":now(),"display_name":"Standard"})).await?,
    };
    if account["sync_frozen"] == true {
        return Err(ApiError::conflict("The standard profile catalog is frozen"));
    }
    let mut data =
        json!({"account_id":account["id"],"remote_profile_id":remote,"profile_type":"filament"});
    let profile = match tx.one(PROFILE, data.clone()).await? {
        Some(p) => {
            if !p["tombstoned_at"].is_null() {
                return Err(ApiError::conflict("This filament has been retired"));
            }
            if tx
                .one(ACTIVE, json!({"profile_id":p["id"]}))
                .await?
                .is_some()
            {
                return Ok(active(tx, actor, id(&p)?).await?.2);
            }
            let reviews = tx.find(REV, json!({"profile_id":p["id"]})).await?;
            if reviews
                .iter()
                .any(|r| r["content"] == *content && r["review_state"] != "approved")
            {
                return Err(ApiError::conflict(
                    "This filament is rejected or waiting for review in the Shared catalog",
                ));
            }
            p
        }
        None => {
            data["display_name"] = entry["name"].clone();
            tx.insert(PROFILE, data).await?
        }
    };
    activate(
        tx,
        actor,
        &profile,
        content,
        json!({"compatible_printers":content["compatible_printers"]}),
        true,
    )
    .await
}
pub(super) async fn create(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Json(body): Json<Value>,
) -> Created {
    authorize(&actor, true)?;
    validate_body(
        &body,
        &[
            "printer_id",
            "filament_profile_id",
            "filament_revision_id",
            "generic_filament",
            "nozzle_diameter",
            "tool_index",
        ],
    )?;
    let pid = positive(&body["printer_id"])?;
    actor.printer(pid)?;
    app.db.get("printers", pid).await?;
    let diameter = number(&body["nozzle_diameter"])
        .filter(|n| *n > 0. && *n < 100. && (*n * 100. - (*n * 100.).round()).abs() < 1e-8)
        .ok_or_else(|| invalid("Invalid nozzle diameter"))?;
    if body.get("tool_index").is_some_and(|v| *v != 0) || body["nozzle_diameter"].is_array() {
        return Err(invalid("Calibration requires a single extruder"));
    }
    let generic = body["generic_filament"].as_str();
    if generic.is_some() == body["filament_profile_id"].is_i64()
        || body["filament_profile_id"].is_null() != body["filament_revision_id"].is_null()
    {
        return Err(invalid(
            "Choose either a filament profile and revision or a generic filament",
        ));
    }
    let (entry, existing) = if let Some(name) = generic {
        let entry = bundled(&app)
            .await?
            .into_iter()
            .find(|e| generic_name(name) && e["name"] == name)
            .ok_or_else(|| ApiError::not_found("Generic filament profile not found"))?;
        let remote = entry["stable_id"]
            .as_str()
            .or(entry["content_hash"].as_str());
        let mut tx = app.db.begin().await?;
        let mut existing = None;
        if let Some(acc)=tx.one(ACCOUNT,json!({"source":"standard","remote_account_id":"bundled"})).await?&&let Some(p)=tx.one(PROFILE,json!({"account_id":acc["id"],"remote_profile_id":remote,"profile_type":"filament"})).await?&&tx.one(ACTIVE,json!({"profile_id":p["id"]})).await?.is_some(){
            existing=Some(active(&mut tx,&actor,id(&p)?).await?.2);
        }
        tx.commit().await?;
        (Some(entry), existing)
    } else {
        let profile_id = positive(&body["filament_profile_id"])?;
        let mut tx = app.db.begin().await?;
        let rev = active(&mut tx, &actor, profile_id).await?.2;
        tx.commit().await?;
        if rev["id"] != body["filament_revision_id"] {
            return Err(ApiError::conflict(
                "Select an available active filament revision",
            ));
        }
        (None, Some(rev))
    };
    let base = existing
        .as_ref()
        .or(entry.as_ref())
        .ok_or_else(|| invalid("Invalid filament"))?;
    let bounds = limits(&app, &base["content"], pid).await?;
    let mut tx = app.db.begin().await?;
    let rev = if let Some(entry) = &entry {
        generic_revision(&mut tx, &actor, entry).await?
    } else {
        active(&mut tx, &actor, positive(&body["filament_profile_id"])?)
            .await?
            .2
    };
    if rev["content"] != base["content"] || existing.as_ref().is_some_and(|r| r["id"] != rev["id"])
    {
        return Err(ApiError::conflict(FILAMENT_CHANGED));
    }
    let s=tx.insert(SESSIONS,json!({"owner_id":actor.user_id,"printer_id":pid,"filament_profile_id":rev["profile_id"],"filament_revision_id":rev["id"],
        "nozzle_diameter":diameter,"tool_index":0,"parameters":{},"results":{},"runs":{},"prints":{},"version":1,"setting_limits":bounds})).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(present(&s))))
}

pub(super) async fn switch(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    validate_body(&body, &["version"])?;
    let mut tx = app.db.begin().await?;
    let initial = edit(&mut tx, &actor, key, &body).await?;
    let pid = positive(&initial["filament_profile_id"])?;
    let rev = active(&mut tx, &actor, pid).await?.2;
    tx.commit().await?;
    if rev["id"] == initial["filament_revision_id"] {
        return Ok(Json(present(&initial)));
    }
    let limits = limits(&app, &rev["content"], positive(&initial["printer_id"])?).await?;
    let mut tx = app.db.begin().await?;
    let mut s = edit(&mut tx, &actor, key, &body).await?;
    if active(&mut tx, &actor, pid).await?.2["id"] != rev["id"] {
        return Err(ApiError::conflict(FILAMENT_CHANGED));
    }
    retire(&mut tx, &mut s, &STEPS).await?;
    let mut params = json!({});
    let mut results = json!({});
    let mut ordered = true;
    for step in STEPS {
        if let Ok(p) = validate_parameters(&limits, step, &s["parameters"][step]) {
            params[step] = p;
        }
        ordered &= validate(&limits, step, &s["results"][step]).is_ok();
        if ordered {
            results[step] = s["results"][step].clone();
        }
    }
    merge(
        &mut s,
        json!({"filament_revision_id":rev["id"],"setting_limits":limits,"parameters":params,"results":results}),
    );
    commit(tx, s).await
}
pub(super) async fn save(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Path(key): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    authorize(&actor, true)?;
    validate_body(
        &body,
        &["name", "share_local_copy", "update_profile", "version"],
    )?;
    let mut tx = app.db.begin().await?;
    let mut s = checked(tx.one(SESSIONS, json!({"id":key})).await?, &actor)?;
    if !s["saved_profile_id"].is_null() {
        return Ok(Json(present(&s)));
    }
    version(&s, &body)?;
    inactive(&mut tx, &s).await?;
    previous(&s, STEPS.len())?;
    let mut overrides = json!({});
    for (step, field) in STEPS.iter().zip(SETTINGS) {
        let n = validate(&s["setting_limits"], step, &s["results"][step])?;
        overrides[field] = json!([n.to_string()]);
    }
    overrides["nozzle_temperature_initial_layer"] = overrides["nozzle_temperature"].clone();
    overrides["enable_pressure_advance"] = json!(["1"]);
    let pid = positive(&s["filament_profile_id"])?;
    let (profile, acc, rev) = active(&mut tx, &actor, pid).await?;
    if rev["id"] != s["filament_revision_id"] {
        return Err(ApiError::conflict(FILAMENT_CHANGED));
    }
    if body["update_profile"] == true {
        if acc["source"] != "local" {
            return Err(ApiError::conflict(
                "Only local presets and your private copies can be updated",
            ));
        }
        let mut content = rev["content"].clone();
        if acc["remote_account_id"] == "installation" {
            let local = string(&profile["remote_profile_id"])
                .parse::<i64>()
                .map_err(|_| ApiError::conflict("Local preset not found"))?;
            let saved = tx.get("local_presets", local).await?;
            content = serde_json::from_str(required(&saved, "setting")?)?;
            if saved["preset_type"] != "filament" || !content.is_object() {
                return Err(ApiError::conflict("Invalid local filament preset"));
            }
            merge(&mut content, overrides);
            tx.update("local_presets",local,json!({"setting":content.to_string(),"pressure_advance":content["pressure_advance"][0],"updated_at":now()})).await?;
        } else if acc["sharing_state"] == "private"
            && acc["user_id"] == json!(actor.user_id)
            && actor.user_id.is_some()
        {
            merge(&mut content, overrides);
        } else {
            return Err(ApiError::conflict(
                "Cannot update this filament profile in place",
            ));
        }
        activate(
            &mut tx,
            &actor,
            &profile,
            &content,
            rev["resolved_metadata"]["metadata"].clone(),
            false,
        )
        .await?;
        s["saved_profile_id"] = json!(pid);
    } else {
        let copy=crate::profiles::copy_filament(&mut tx,&actor,pid,json!({"name":required(&body,"name")?,"overrides":overrides,"base_revision_id":rev["id"],"share_local_copy":body["share_local_copy"]==true})).await?;
        s["saved_profile_id"] = copy["profile_id"].clone();
    }
    commit(tx, s).await
}
