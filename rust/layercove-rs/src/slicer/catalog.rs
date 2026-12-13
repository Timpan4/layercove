use super::jobs::Source;
use super::*;

fn error(status: u16, code: &str) -> ApiError {
    ApiError::structured(
        status,
        json!({"code":code,"message":code.replace('_'," "),"reason_codes":[code]}),
    )
}

pub(super) async fn revision(app: &App, profile_id: i64) -> ApiResult<Value> {
    let active = app
        .db
        .one(
            "slicer_profile_activations",
            json!({"profile_id":profile_id}),
        )
        .await?
        .ok_or_else(|| error(409, "profile_unavailable"))?;
    let rev = app
        .db
        .get(
            "slicer_profile_revisions",
            positive(&active["revision_id"])?,
        )
        .await?;
    if rev["profile_id"] != profile_id || rev["review_state"] != "approved" {
        return Err(error(409, "profile_unavailable"));
    }
    Ok(rev)
}

pub(super) async fn reference(app: &App, actor: &Actor, profile: &Value) -> ApiResult<Value> {
    let account = app
        .db
        .get("slicer_profile_accounts", positive(&profile["account_id"])?)
        .await?;
    if account["sharing_state"] != "shared"
        && (account["user_id"] != json!(actor.user_id)
            || actor.auth_enabled && actor.user_id.is_none())
    {
        return Err(error(403, "profile_not_shared"));
    }
    Ok(json!({"source":account["source"],"id":profile["remote_profile_id"]}))
}

async fn destination(app: &App, actor: &Actor, req: &mut Value) -> ApiResult<()> {
    let Some(pid) = req["catalog_printer_id"].as_i64() else {
        return Ok(());
    };
    actor.printer(pid)?;
    let printer = app.db.get("printers", pid).await?;
    if printer["is_active"] != true {
        return Err(error(422, "binding_unavailable"));
    }
    let kind = match string(&printer["provider"]) {
        "bambu" => "bambu_3mf",
        "moonraker" => "klipper_gcode",
        _ => return Err(error(422, "unsupported_printer_provider")),
    };
    if !req["destination_artifact_kind"].is_null() && req["destination_artifact_kind"] != kind {
        return Err(ApiError::structured(
            422,
            json!({"code":"destination_artifact_mismatch","reason_codes":[format!("requires_{kind}")]}),
        ));
    }
    req["destination_artifact_kind"] = json!(kind);
    Ok(())
}

pub(super) async fn history(
    app: &App,
    actor: &Actor,
    job: &Value,
    body: &Value,
) -> ApiResult<Value> {
    if job["source_kind"] == "calibration_session" {
        return Err(ApiError::conflict(
            "Generate calibration tests from their session",
        ));
    }
    let exact = match string(&body["mode"]) {
        "exact" => true,
        "upgrade" if body["catalog_tombstone_acknowledgement"].is_null() => false,
        _ => return Err(invalid("Invalid history mode")),
    };
    let missing = || error(409, "historical_provenance_unknown");
    let prov = app
        .db
        .one(
            "slicer_job_provenance",
            json!({"slice_job_id":job["id"],"provenance_state":"resolved"}),
        )
        .await?
        .ok_or_else(missing)?;
    let mut req =
        jobs::verified(job).ok_or_else(|| error(409, "historical_request_unavailable"))?;
    let evidence = &prov["selection_evidence"];
    let binding = positive(&evidence["binding_id"]).map_err(|_| missing())?;
    let printer_id = positive(&evidence["printer_id"]).map_err(|_| missing())?;
    let mut revisions = vec![&prov["printer_revision_id"], &prov["process_revision_id"]];
    revisions.extend(array(&prov["filament_revision_ids"]));
    if revisions.len() < 3 {
        return Err(missing());
    }
    let mut refs = Vec::new();
    let mut profile_ids = Vec::new();
    let mut ids = Vec::new();
    let mut tombstoned = false;
    for (i, key) in revisions.iter().enumerate() {
        let rev = app
            .db
            .one(
                "slicer_profile_revisions",
                json!({"id":positive(key).map_err(|_|missing())?,"review_state":"approved"}),
            )
            .await?
            .ok_or_else(|| error(409, "historical_revision_unavailable"))?;
        let mut p = app
            .db
            .get("slicer_profiles", positive(&rev["profile_id"])?)
            .await?;
        let mut rf = reference(app, actor, &p).await?;
        if !exact && i == 0 {
            let b = app.db.get("printer_slicer_bindings", binding).await?;
            p = app
                .db
                .get("slicer_profiles", positive(&b["profile_id"])?)
                .await?;
            rf = reference(app, actor, &p).await?;
        }
        let kind = match i {
            0 => "printer",
            1 => "process",
            _ => "filament",
        };
        if p["profile_type"] != kind {
            return Err(error(409, "historical_revision_unavailable"));
        }
        if !p["tombstoned_at"].is_null() {
            if !exact {
                return Err(error(422, "profile_tombstoned"));
            }
            tombstoned = true;
        }
        profile_ids.push(id(&p)?);
        ids.push(if exact {
            id(&rev)?
        } else {
            id(&revision(app, id(&p)?).await?)?
        });
        refs.push(rf);
    }
    merge(
        &mut req,
        json!({
            "catalog_printer_id":printer_id,"catalog_binding_id":binding,"catalog_process_profile_id":profile_ids[1],
            "catalog_filament_profile_ids":&profile_ids[2..],"catalog_history_job_id":job["id"],"catalog_history_mode":body["mode"],
            "printer_preset":refs[0],"process_preset":refs[1],"filament_preset":refs[2],"filament_presets":&refs[2..],
            "catalog_acknowledgement":body["catalog_acknowledgement"],"catalog_tombstone_acknowledgement":body["catalog_tombstone_acknowledgement"]
        }),
    );
    destination(app, actor, &mut req).await?;
    Ok(
        json!({"source_kind":job["source_kind"],"source_id":job["source_id"],"request":request::normalize(&req)?,"tombstoned":tombstoned,
        "revision_ids":{"printer":ids[0],"process":ids[1],"filaments":&ids[2..]}}),
    )
}

fn canonical(s: &str) -> String {
    let upper = s.trim().to_ascii_uppercase();
    match upper.as_str() {
        "PA12-CF" | "PAHT-CF" => "PA-CF".into(),
        _ => upper,
    }
}
pub(super) async fn select(
    app: &App,
    actor: &Actor,
    source: &Source,
    req: &mut Value,
) -> ApiResult<Value> {
    let mut selection = json!({});
    if let Some(previous) = req["catalog_history_job_id"].as_i64() {
        let job = jobs::visible(app, actor, previous).await?;
        if job["source_kind"] != source.kind
            || job["source_id"] != source.id
            || job["owner_id"] != json!(actor.user_id)
        {
            return Err(error(404, "historical_job_unavailable"));
        }
        let preview=history(app,actor,&job,&json!({"mode":req["catalog_history_mode"],"catalog_acknowledgement":req["catalog_acknowledgement"],
            "catalog_tombstone_acknowledgement":req["catalog_tombstone_acknowledgement"]})).await?;
        if preview["tombstoned"] == true
            && req["catalog_tombstone_acknowledgement"]["confirmed"] != true
        {
            return Err(ApiError::structured(
                409,
                json!({"code":"historical_tombstone_acknowledgement_required","reason_codes":["profile_tombstoned"]}),
            ));
        }
        for k in [
            "catalog_printer_id",
            "catalog_binding_id",
            "catalog_process_profile_id",
            "catalog_filament_profile_ids",
            "printer_preset",
            "process_preset",
            "filament_preset",
            "filament_presets",
        ] {
            req[k] = preview["request"][k].clone();
        }
        if req["catalog_history_mode"] == "exact" {
            selection["revision_ids"] = preview["revision_ids"].clone();
        }
    }
    destination(app, actor, req).await?;
    cloud_access(actor, req)?;
    merge(&mut selection, req.clone());
    selection["force_validation"] =
        json!(source.kind == "calibration_session" || req["catalog_history_job_id"].is_i64());
    let mut prov = crate::profiles::select_profiles(app, actor, &selection).await?;
    if prov["provenance_state"] != "resolved" {
        if !req["catalog_printer_id"].is_null() {
            return Err(error(409, "profile_unavailable"));
        }
        return Ok(json!({"provenance_state":"provenance_unknown"}));
    }
    if !req["catalog_history_job_id"].is_null() {
        prov["selection_evidence"]["history"] = json!({"source_job_id":req["catalog_history_job_id"],"mode":req["catalog_history_mode"],"tombstone_acknowledgement":req["catalog_tombstone_acknowledgement"]});
    }
    if let Some(path) = source.path.clone() {
        let plate = req["plate"].as_u64().unwrap_or(1);
        let mut slots = if source.filename.to_ascii_lowercase().ends_with(".3mf") {
            tokio::task::spawn_blocking(move || project::inspect(std::fs::File::open(path)?, plate))
                .await
                .map_err(|_| ApiError::bad("Cannot read source materials"))??
                .materials
        } else {
            Vec::new()
        };
        if slots.is_empty() {
            slots.push(String::new());
        }
        let revs = array(&prov["filament_revision_ids"]);
        if slots.len() != revs.len() {
            return Err(error(422, "filament_slot_count_mismatch"));
        }
        let mut reasons = std::collections::BTreeSet::new();
        for (src, r) in slots.iter().zip(revs) {
            let row = app.db.get("slicer_profile_revisions", positive(r)?).await?;
            let material = &row["content"]["filament_type"];
            let types: HashSet<_> = array(material)
                .iter()
                .map(|t| canonical(string(t)))
                .collect();
            let selected = if types.len() > 1 {
                String::new()
            } else if material.is_null() {
                let meta = &row["resolved_metadata"]["metadata"];
                canonical(
                    meta["filament_type"]
                        .as_str()
                        .unwrap_or(string(&meta["material_type"])),
                )
            } else {
                canonical(string(first(material)))
            };
            if selected.is_empty() || src.trim().is_empty() {
                reasons.insert("material_unverified");
            } else if selected != canonical(src) {
                reasons.insert("material_mismatch");
            }
        }
        if !reasons.is_empty() {
            if req["catalog_acknowledgement"]["confirmed"] != true {
                return Err(ApiError::structured(
                    409,
                    json!({"code":"slicer_acknowledgement_required","reason_codes":reasons}),
                ));
            }
            let evidence = &mut prov["selection_evidence"]["readiness"];
            if evidence["state"] != "blocked" {
                evidence["state"] = json!("acknowledgement_required");
            }
            let mut codes = array(&evidence["reason_codes"]).to_vec();
            codes.extend(reasons.into_iter().map(Value::from));
            evidence["reason_codes"] = Value::Array(codes);
            if prov["evaluation"].is_object() {
                prov["evaluation"]["readiness_state"] =
                    prov["selection_evidence"]["readiness"]["state"].clone();
            }
        }
    }
    Ok(prov)
}

use std::collections::HashSet;
pub(super) fn cloud_access(actor: &Actor, req: &Value) -> ApiResult<()> {
    if req["catalog_binding_id"].is_null() {
        for rf in [&req["printer_preset"], &req["process_preset"]]
            .into_iter()
            .chain(array(&req["filament_presets"]))
        {
            match string(&rf["source"]) {
                "cloud" => actor.require("cloud:auth")?,
                "orca_cloud" => actor.require("orca_cloud:auth")?,
                _ => {}
            }
        }
    }
    Ok(())
}
pub(super) async fn resolve(app: &App, actor: &Actor, job: &Value) -> ApiResult<sidecar::Profiles> {
    let req = &job["request_snapshot"];
    let prov = app
        .db
        .one("slicer_job_provenance", json!({"slice_job_id":job["id"]}))
        .await?
        .unwrap_or_default();
    let mut refs = vec![req["printer_preset"].clone(), req["process_preset"].clone()];
    refs.extend_from_slice(array(&req["filament_presets"]));
    if refs.len() < 3 {
        return Err(invalid("Missing filament presets"));
    }
    let mut standard = refs[1]["source"] == "standard";
    if prov["provenance_state"] == "resolved" {
        let mut ids = vec![&prov["printer_revision_id"], &prov["process_revision_id"]];
        ids.extend(array(&prov["filament_revision_ids"]));
        if ids.len() != refs.len() {
            return Err(error(409, "historical_revision_unavailable"));
        }
        for (i, r) in ids.into_iter().enumerate() {
            let rev = app.db.get("slicer_profile_revisions", positive(r)?).await?;
            refs[i] = json!({"profile_id":rev["profile_id"],"revision_id":r});
        }
        standard = prov["selection_evidence"]["profiles"]["process"]["source"] == "standard";
    } else if req["catalog_binding_id"].is_i64() {
        return Err(error(409, "historical_provenance_unknown"));
    }
    let resolve = async |kind: &str, r: &Value| -> ApiResult<Value> {
        let data = crate::profiles::resolve_preset(app, actor, kind, r).await?;
        if !data.is_object() {
            return Err(ApiError::new(502, "Resolved profile must be an object"));
        }
        Ok(data)
    };
    let printer = resolve("printer", &refs[0]).await?;
    let process = resolve("process", &refs[1]).await?;
    let mut filaments = Vec::new();
    for rf in &refs[2..] {
        filaments.push(resolve("filament", rf).await?);
    }
    Ok(sidecar::Profiles {
        printer,
        process,
        filaments,
        standard,
    })
}
