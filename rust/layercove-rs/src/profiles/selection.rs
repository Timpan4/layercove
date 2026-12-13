use super::*;
use bindings::{Catalog, Entry};

fn error(code: &str, status: u16) -> ApiError {
    ApiError::structured(status, json!({"code":code,"reason_codes":[code]}))
}
fn authorized(a: &Actor, e: Entry<'_>, kind: &str, exact: bool) -> ApiResult<()> {
    if e.p["profile_type"] != kind || e.r["review_state"] != "approved" {
        return Err(if exact {
            error("historical_revision_unavailable", 409)
        } else {
            error("profile_unavailable", 422)
        });
    }
    if !visible(a, e.acc) {
        return Err(error("profile_not_shared", if exact { 403 } else { 422 }));
    }
    if !exact && !e.p["tombstoned_at"].is_null() {
        return Err(error("profile_tombstoned", 422));
    }
    Ok(())
}

/// Resolve a saved preset reference for the slicer, preserving exact approved history.
///
/// # Errors
/// Returns an error for an inaccessible, unavailable or mismatched preset or provider.
pub async fn resolve_preset(
    app: &App,
    actor: &Actor,
    kind: &str,
    reference: &Value,
) -> ApiResult<Value> {
    let kind = profile_kind(kind).ok_or_else(|| ApiError::bad("Unknown preset type"))?;
    if !reference["profile_id"].is_null() || !reference["revision_id"].is_null() {
        let mut tx = app.db.begin().await?;
        let exact = !reference["revision_id"].is_null();
        let rid = if exact {
            positive(&reference["revision_id"])?
        } else {
            let pid = positive(&reference["profile_id"])?;
            let row = tx
                .one(ACTIVE, json!({"profile_id":pid}))
                .await?
                .ok_or_else(|| error("profile_unavailable", 422))?;
            positive(&row["revision_id"])?
        };
        let r = tx.get(REV, rid).await?;
        let pid = positive(&r["profile_id"])?;
        if !reference["profile_id"].is_null() && reference["profile_id"] != pid {
            return Err(error("profile_unavailable", 422));
        }
        let p = tx.get(PROFILE, pid).await?;
        let acc = tx.get(ACCOUNT, positive(&p["account_id"])?).await?;
        tx.commit().await?;
        authorized(
            actor,
            Entry {
                p: &p,
                r: &r,
                acc: &acc,
            },
            kind,
            exact,
        )?;
        let mut content = r["content"].clone();
        validate_content(&content)?;
        match string(&acc["source"]) {
            "standard" => remove(&mut content, "inherits"),
            "cloud" | "orca_cloud" => {
                return materialize(
                    content,
                    kind,
                    string(&p["remote_profile_id"]),
                    string(&p["display_name"]),
                );
            }
            _ => (),
        }
        return Ok(content);
    }
    let key = scalar(&reference["id"])
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ApiError::bad("Preset id required"))?;
    match string(&reference["source"]) {
        "local" => {
            let pid = key
                .parse::<i64>()
                .map_err(|_| ApiError::bad("Invalid local preset id"))?;
            let row = app
                .db
                .one(LOCAL, json!({"id":pid,"preset_type":kind}))
                .await?
                .ok_or_else(|| ApiError::bad(format!("Invalid {kind} preset id")))?;
            let data = serde_json::from_str(string(&row["setting"]))
                .map_err(|_| ApiError::bad("Invalid local preset content"))?;
            validate_content(&data)?;
            Ok(data)
        }
        "standard" => Ok(
            json!({"name":key,"inherits":key,"type":if kind=="printer"{"machine"}else{kind},"from":"system"}),
        ),
        "cloud" => {
            let mut data = cloud::detail(app, actor, &key).await?;
            if data["setting"].is_object() {
                data = data["setting"].take()
            }
            validate_content(&data)?;
            data["type"] = json!(if kind == "printer" { "machine" } else { kind });
            data["from"] = json!("system");
            Ok(data)
        }
        "orca_cloud" => {
            let row = orca::detail(app, actor, &key).await?;
            let name = row["name"].as_str().unwrap_or(&key);
            materialize(row["content"].clone(), kind, &key, name)
        }
        _ => Err(ApiError::bad(format!("Unknown preset source for {kind}"))),
    }
}

fn selected<'c>(
    c: &'c Catalog,
    a: &Actor,
    key: &Value,
    kind: &str,
    exact: bool,
) -> ApiResult<Entry<'c>> {
    let i = positive(key)?;
    let e = if exact {
        c.exact(i)
            .ok_or_else(|| error("historical_revision_unavailable", 409))?
    } else {
        c.active(i)
            .ok_or_else(|| error("profile_unavailable", 422))?
    };
    authorized(a, e, kind, exact)?;
    Ok(e)
}

/// Validate a slice selection and produce immutable revision IDs and evaluation data.
/// The caller persists these records alongside the job.
///
/// # Errors
/// Rejects unavailable bindings, inaccessible revisions, incompatible enforced
/// profiles and missing acknowledgements.
pub async fn select_profiles(app: &App, actor: &Actor, request: &Value) -> ApiResult<Value> {
    let mut tx = app.db.read().await?;
    if request["catalog_binding_id"].is_null() {
        let preset = &request["printer_preset"];
        if let (Some(key), Some(source)) = (scalar(&preset["id"]), preset["source"].as_str()) {
            for p in tx
                .find(
                    PROFILE,
                    json!({"profile_type":"printer","remote_profile_id":key}),
                )
                .await?
            {
                let account = tx.get(ACCOUNT, positive(&p["account_id"])?).await?;
                if account["source"] != source {
                    continue;
                }
                let enforced = json!({
                    "profile_id": p["id"],
                    "is_active": true,
                    "enforcement_state": "enforced"
                });
                if tx.one(BIND, enforced).await?.is_some() {
                    return Err(error("slicer_binding_required", 409));
                }
            }
        }
        tx.commit().await?;
        return Ok(json!({"provenance_state":"provenance_unknown"}));
    }
    let bid = positive(&request["catalog_binding_id"])?;
    let pid = positive(&request["catalog_printer_id"])?;
    actor.printer(pid)?;
    let mut c = Catalog::load(&mut tx).await?;
    if !request["revision_ids"].is_null() {
        c.include_history(&mut tx, &request["revision_ids"]).await?;
    }
    tx.commit().await?;
    let b = c
        .bindings
        .get(&bid)
        .filter(|b| b["is_active"] == true)
        .ok_or_else(|| error("binding_unavailable", 422))?;
    if b["printer_id"] != pid {
        return Err(error("binding_printer_mismatch", 422));
    }
    if c.printers.get(&pid).is_none_or(|p| p["is_active"] != true) {
        return Err(error("binding_unavailable", 422));
    }
    let ids = &request["revision_ids"];
    let exact = !ids.is_null();
    let printer = selected(
        &c,
        actor,
        if exact {
            &ids["printer"]
        } else {
            &b["profile_id"]
        },
        "printer",
        exact,
    )?;
    let process = selected(
        &c,
        actor,
        if exact {
            &ids["process"]
        } else {
            &request["catalog_process_profile_id"]
        },
        "process",
        exact,
    )?;
    let filaments = list(if exact {
        &ids["filaments"]
    } else {
        &request["catalog_filament_profile_ids"]
    })
    .iter()
    .map(|key| selected(&c, actor, key, "filament", exact))
    .collect::<ApiResult<Vec<_>>>()?;
    if filaments.is_empty()
        || request["filament_presets"]
            .as_array()
            .is_some_and(|p| !p.is_empty() && p.len() != filaments.len())
    {
        return Err(error("filament_slot_count_mismatch", 422));
    }
    if exact
        && [printer, process]
            .into_iter()
            .chain(filaments.iter().copied())
            .any(|e| !e.p["tombstoned_at"].is_null())
        && request["catalog_tombstone_acknowledgement"]["confirmed"] != true
    {
        return Err(ApiError::structured(
            409,
            json!({"code":"historical_tombstone_acknowledgement_required","reason_codes":["profile_tombstoned"]}),
        ));
    }
    if b["profile_id"] != printer.p["id"] {
        return Err(error("binding_profile_mismatch", 409));
    }
    let mut n = c.nozzle(b);
    n["observed_at"] = json!(now());
    let mut blocked = BTreeSet::new();
    let mut warnings = BTreeSet::new();
    let mut classifications = Vec::new();
    for e in std::iter::once(process).chain(filaments.iter().copied()) {
        let mut class = c.classify(b, e, Some(printer), &n, true);
        remove(&mut class, "reason_details");
        let reasons = names(&class["reason_codes"]).into_iter().map(str::to_owned);
        if class["selectable"] != true {
            blocked.extend(reasons)
        } else if class["acknowledgement_required"] == true {
            warnings.extend(reasons)
        }
        let mappings = c.mapped.get(&id(e.p)?).cloned().unwrap_or_default();
        classifications.push(json!({
            "profile_id": e.p["id"],
            "revision_id": e.r["id"],
            "profile_type": e.p["profile_type"],
            "classification": class,
            "administrator_mapping_printer_ids": mappings
        }));
    }
    let force = exact
        || !request["catalog_history_job_id"].is_null()
        || request["force_validation"] == true
        || b["enforcement_state"] == "enforced";
    if force && !blocked.is_empty() {
        return Err(ApiError::structured(
            422,
            json!({"code":"slicer_profile_incompatible","reason_codes":blocked}),
        ));
    }
    if force && !warnings.is_empty() && request["catalog_acknowledgement"]["confirmed"] != true {
        return Err(ApiError::structured(
            409,
            json!({"code":"slicer_acknowledgement_required","reason_codes":warnings}),
        ));
    }
    let state = if !blocked.is_empty() {
        "blocked"
    } else if !warnings.is_empty() {
        "acknowledgement_required"
    } else {
        "ready"
    };
    let ids = json!({
        "printer": printer.r["id"],
        "process": process.r["id"],
        "filaments": filaments.iter().map(|e|&e.r["id"]).collect::<Vec<_>>()
    });
    let eval = json!({
        "printer_id": pid,
        "binding_id": bid,
        "readiness_state": state,
        "selected_revision_ids": ids,
        "compatibility_evidence": {
            "profiles": classifications,
            "legacy_eligible": true,
            "new_eligible": blocked.is_empty(),
            "differs": !blocked.is_empty()
        },
        "nozzle_evidence": n,
        "acknowledgement": request["catalog_acknowledgement"]
    });
    let mut evidence = json!({
        "printer_id": pid,
        "binding_id": bid,
        "expected_nozzle_diameter": number(&b["expected_nozzle_diameter"]),
        "tool_index": b["tool_index"],
        "enforcement_state": b["enforcement_state"],
        "profiles": {
            "printer": printer.evidence(),
            "process": process.evidence(),
            "filaments": filaments.iter().map(Entry::evidence).collect::<Vec<_>>()
        },
        "compatibility": classifications,
        "readiness": {
            "state": state,
            "reason_codes": blocked.union(&warnings).collect::<Vec<_>>()
        },
        "nozzle": n,
        "acknowledgement": request["catalog_acknowledgement"],
        "selection": request["catalog_selection_evidence"]
    });
    if !request["catalog_history_job_id"].is_null() {
        evidence["history"] = json!({
            "source_job_id": request["catalog_history_job_id"],
            "mode": request["catalog_history_mode"],
            "tombstone_acknowledgement": request["catalog_tombstone_acknowledgement"]
        });
    }
    Ok(json!({
        "provenance_state": "resolved",
        "printer_revision_id": ids["printer"],
        "process_revision_id": ids["process"],
        "filament_revision_ids": ids["filaments"],
        "selection_evidence": evidence,
        "evaluation": eval
    }))
}
