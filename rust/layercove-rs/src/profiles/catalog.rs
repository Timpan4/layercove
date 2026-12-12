use super::*;
pub(super) fn routes(r: &mut Router) {
    r.get("/slicer/catalog/profiles", profiles);
    r.get("/slicer/catalog/profiles/{profile_id}/revisions", revisions);
    r.get("/slicer/catalog/revisions/{revision_id}", revision);
    r.get("/slicer/catalog/accounts", accounts);
    r.post("/slicer/catalog/orca/sync", orca::sync_catalog);
    r.post("/slicer/catalog/cloud/sync", cloud::sync_catalog);
    r.post("/slicer/catalog/standard/sync", presets::sync_standard);
    r.put("/slicer/catalog/accounts/{account_id}/sharing", sharing);
    r.get("/slicer/catalog/accounts/{account_id}/reviews", reviews);
    r.post("/slicer/catalog/reviews/{batch_id}", review);
    r.post("/slicer/catalog/profiles/{profile_id}/activate", activate);
    r.post("/slicer/catalog/profiles/{profile_id}/rollback", rollback);
    r.post("/slicer/catalog/accounts/{account_id}/freeze", freeze);
    r.post("/slicer/catalog/accounts/{account_id}/resume", resume);
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Filters {
    include_inactive: bool,
    offset: i64,
    limit: Option<i64>,
    search: String,
}

async fn profiles(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Query(q): Query<Filters>,
) -> Reply {
    a.require("printers:read")?;
    let mut tx = app.db.read().await?;
    let accounts = by_id(tx.list(ACCOUNT).await?)?;
    let mut active = HashMap::new();
    for row in tx.list(ACTIVE).await? {
        active.insert(
            positive(&row["profile_id"])?,
            positive(&row["revision_id"])?,
        );
    }
    let search = q.search.trim().to_lowercase();
    let mut rows = tx.list(PROFILE).await?;
    rows.retain(|p| {
        p["account_id"]
            .as_i64()
            .and_then(|i| accounts.get(&i))
            .is_some_and(|acc| visible(&a, acc))
            && (q.include_inactive
                || p["id"]
                    .as_i64()
                    .is_some_and(|key| active.contains_key(&key)))
            && (search.is_empty() || string(&p["display_name"]).to_lowercase().contains(&search))
    });
    sort_name(&mut rows, "display_name");
    let skip = usize::try_from(q.offset.max(0)).unwrap_or(usize::MAX);
    let take = q
        .limit
        .map(|l| l.clamp(1, 100) as usize)
        .unwrap_or(usize::MAX);
    let page: Vec<_> = rows.into_iter().skip(skip).take(take).collect();
    let mut selected = HashMap::new();
    let wanted = page.iter().map(id).collect::<ApiResult<Vec<_>>>()?;
    if !wanted.is_empty() {
        let mut query = tx.select(REV, &json!({}))?;
        if q.include_inactive {
            query.latest_profile_revisions(&wanted)?;
        } else {
            let ids: Vec<_> = wanted
                .iter()
                .filter_map(|pid| active.get(pid).copied())
                .collect();
            query.in_ids("id", &ids)?;
        }
        for rev in query.rows(&mut tx).await? {
            let pid = positive(&rev["profile_id"])?;
            if q.include_inactive || active.get(&pid) == Some(&id(&rev)?) {
                selected.insert(pid, rev);
            }
        }
    }
    tx.commit().await?;
    let mut out = Vec::with_capacity(page.len());
    for p in page {
        let pid = id(&p)?;
        let acc = &accounts[&positive(&p["account_id"])?];
        let rev = selected.get(&pid).unwrap_or(&Value::Null);
        let mut meta = metadata(rev).as_object().cloned().unwrap_or_default();
        if p["profile_type"] == "filament" {
            let material = &rev["content"]["filament_type"];
            let types: BTreeSet<_> = if material.is_array() {
                names(material).into_iter().collect()
            } else {
                material
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .into_iter()
                    .collect()
            };
            if types.len() == 1 {
                meta.insert("filament_type".into(), json!(types.first()));
            }
        }
        let mut item = json!({
            "profile_id": pid,
            "revision_id": rev["id"],
            "source": acc["source"],
            "account_id": acc["id"],
            "account_name": acc["display_name"],
            "remote_profile_id": p["remote_profile_id"],
            "profile_type": p["profile_type"],
            "display_name": p["display_name"],
            "content_hash": rev["content_hash"],
            "compatibility_metadata": meta,
            "tombstoned": !p["tombstoned_at"].is_null(),
            "stale": !p["stale_at"].is_null(),
            "sharing_state": acc["sharing_state"]
        });
        if q.include_inactive {
            merge(
                &mut item,
                json!({
                    "latest_revision_id": rev["id"],
                    "current_revision_id": rev["id"],
                    "active_revision_id": active.get(&pid),
                    "active": active.contains_key(&pid),
                    "review_state": rev["review_state"]
                }),
            );
        }
        out.push(item);
    }
    Ok(Json(json!(out)))
}

async fn revisions(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    a.require("printers:read")?;
    let mut tx = app.db.begin().await?;
    profile(&mut tx, &a, pid).await?;
    let filter = json!({"profile_id":pid});
    let active = tx.one(ACTIVE, filter.clone()).await?.unwrap_or_default();
    let events = by_id(tx.find(EVENT, filter.clone()).await?)?;
    let rows = by_id(tx.find(REV, filter).await?)?;
    tx.commit().await?;
    let mut result = vec![];
    for (rid, r) in rows {
        let activations: Vec<_> = events
            .values()
            .filter(|e| e["revision_id"] == rid)
            .map(|e| fields(e, &["action", "activated_by_user_id", "activated_at"]))
            .collect();
        result.push(json!({
            "id": rid,
            "content_hash": r["content_hash"],
            "review_state": r["review_state"],
            "created_at": r["created_at"],
            "active": active["revision_id"]==rid,
            "activations": activations
        }));
    }
    Ok(Json(json!(result)))
}
const GEOMETRY: [[&str; 2]; 2] = [
    ["printable_area", "bed_shape"],
    ["printable_height", "max_print_height"],
];
fn bed(content: &Value) -> Value {
    fields(
        content,
        &[
            "printable_area",
            "bed_shape",
            "printable_height",
            "max_print_height",
        ],
    )
}
async fn bed_content(
    tx: &mut Tx,
    p: &Value,
    revision: &Value,
) -> ApiResult<(Value, Option<i64>, Option<&'static str>)> {
    let mut data = bed(&revision["content"]);
    let mut parent_id = None;
    if p["profile_type"] != "printer" || revision["content"]["inherits"].is_null() {
        return Ok((data, None, None));
    }
    let accounts = by_id(
        tx.find(
            ACCOUNT,
            json!({"source":"standard","sharing_state":"shared"}),
        )
        .await?,
    )?;
    let profiles = by_id(tx.find(PROFILE, json!({"profile_type":"printer"})).await?)?;
    let mut latest = BTreeMap::new();
    let rid = id(revision)?;
    for (i, r) in by_id(tx.list(REV).await?)? {
        if i > rid {
            break;
        }
        let pid = positive(&r["profile_id"])?;
        if r["review_state"] != "rejected"
            && let Some(p) = profiles.get(&pid)
            && accounts.contains_key(&positive(&p["account_id"])?)
        {
            latest.insert(pid, (p, r));
        }
    }
    let mut seen = HashSet::new();
    let mut current = revision;
    let mut chain = Vec::new();
    loop {
        let content = &current["content"];
        let key = string(&content["inherits"]).trim();
        if key.is_empty()
            || GEOMETRY
                .iter()
                .all(|pair| pair.iter().any(|k| content.get(*k).is_some()))
        {
            break;
        }
        if !seen.insert(id(current)?) {
            return Ok((json!({}), None, Some("inheritance_cycle")));
        }
        let mut matches: Vec<_> = latest
            .values()
            .filter(|(_, r)| {
                r["resolved_metadata"]
                    .get("display_name")
                    .unwrap_or(&r["content"]["name"])
                    == key
            })
            .collect();
        if matches.is_empty() {
            matches = latest
                .values()
                .filter(|(p, _)| p["display_name"] == key)
                .collect()
        }
        let base = string(&content["base_id"]).trim();
        if !base.is_empty() {
            matches.retain(|(_, r)| r["content"]["setting_id"] == base)
        }
        if matches.len() != 1 {
            return Ok((
                json!({}),
                None,
                Some(if matches.is_empty() {
                    "missing_parent"
                } else {
                    "ambiguous_parent"
                }),
            ));
        }
        current = &matches[0].1;
        chain.push(current);
    }
    for parent in &chain {
        for pair in GEOMETRY {
            if pair.iter().all(|k| data.get(*k).is_none()) {
                let inherited = fields(&parent["content"], &pair);
                if inherited.as_object().is_some_and(|o| !o.is_empty()) {
                    parent_id = Some(id(chain[0])?);
                    merge(&mut data, inherited);
                }
            }
        }
    }
    Ok((data, parent_id, None))
}
async fn revision(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(rid): Path<i64>,
) -> Reply {
    a.require("printers:read")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(REV, rid).await?;
    let p = profile(&mut tx, &a, positive(&row["profile_id"])?).await?;
    let (data, parent, issue) = bed_content(&mut tx, &p, &row).await?;
    tx.commit().await?;
    validate_content(&row["content"])?;
    let mut out = fields(
        &row,
        &[
            "id",
            "profile_id",
            "content_hash",
            "review_state",
            "content",
            "resolved_metadata",
            "created_at",
        ],
    );
    merge(
        &mut out,
        json!({"bed_content":data,"bed_parent_revision_id":parent,"bed_issue":issue}),
    );
    Ok(Json(out))
}

async fn accounts(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("settings:read")?;
    let rows: Vec<_> = by_id(app.db.list(ACCOUNT).await?)?
        .into_values()
        .filter(|r| visible(&a, r))
        .map(|r| {
            fields(
                &r,
                &[
                    "id",
                    "source",
                    "remote_account_id",
                    "display_name",
                    "sharing_state",
                    "consent_at",
                    "sync_cursor",
                    "last_sync_at",
                    "last_successful_sync_at",
                    "last_sync_error",
                    "sync_frozen",
                ],
            )
        })
        .collect();
    Ok(Json(json!(rows)))
}
async fn pending_again(tx: &mut Tx, aid: i64) -> ApiResult<()> {
    let batches = tx
        .find(BATCH, json!({"account_id":aid,"status":"approved"}))
        .await?;
    let mut rows = Vec::new();
    for batch in batches {
        if batch["summary"]["approved_without_review"] == true {
            rows.extend(
                tx.find(
                    REV,
                    json!({"review_batch_id":id(&batch)?,"review_state":"approved"}),
                )
                .await?,
            );
        }
    }
    if rows.is_empty() {
        return Ok(());
    }
    let n = rows
        .iter()
        .filter_map(|r| r["profile_id"].as_i64())
        .collect::<HashSet<_>>()
        .len();
    let batch = tx
        .insert(
            BATCH,
            json!({
                "account_id": aid,
                "status": "pending",
                "summary": {
                    "profiles": n,
                    "revisions": rows.len()
                }
            }),
        )
        .await?;
    for r in rows {
        tx.update(
            REV,
            id(&r)?,
            json!({"review_batch_id":batch["id"],"review_state":"pending"}),
        )
        .await?;
        tx.delete_where(ACTIVE, json!({"revision_id":r["id"]}))
            .await?;
    }
    Ok(())
}
async fn sharing(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(aid): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    if !a.has("cloud:auth") && !a.has("orca_cloud:auth") || a.api_key_id.is_some() {
        return Err(ApiError::forbidden("Cloud owner permission required"));
    }
    let shared = body["shared"]
        .as_bool()
        .ok_or_else(|| ApiError::invalid("shared must be boolean"))?;
    let mut tx = app.db.begin().await?;
    let acc = tx.get(ACCOUNT, aid).await?;
    match string(&acc["source"]) {
        "cloud" => a.require("cloud:auth")?,
        "orca_cloud" => a.require("orca_cloud:auth")?,
        _ => {
            return Err(ApiError::invalid(
                "Only account-owned cloud catalogs have sharing consent",
            ));
        }
    }
    if acc["user_id"] != json!(a.user_id) {
        return Err(ApiError::forbidden(
            "Only the connected account owner can change sharing consent",
        ));
    }
    if shared && !a.has("settings:update") {
        pending_again(&mut tx, aid).await?
    }
    let row = tx
        .update(
            ACCOUNT,
            aid,
            json!({
                "sharing_state": if shared{"shared"}else{"private"},
                "consent_at": shared.then(now)
            }),
        )
        .await?;
    tx.commit().await?;
    Ok(Json(fields(&row, &["id", "sharing_state", "consent_at"])))
}
async fn reviews(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(aid): Path<i64>,
) -> Reply {
    a.require("settings:read")?;
    let mut tx = app.db.begin().await?;
    account(&mut tx, &a, aid).await?;
    let batches = by_id(tx.find(BATCH, json!({"account_id":aid})).await?)?;
    let profiles = by_id(tx.find(PROFILE, json!({"account_id":aid})).await?)?;
    let mut items: HashMap<i64, Vec<Value>> = HashMap::new();
    for (rid, r) in by_id(tx.list(REV).await?)? {
        if let Some(bid) = r["review_batch_id"].as_i64()
            && let Some(p) = profiles.get(&positive(&r["profile_id"])?)
        {
            items
                .entry(bid)
                .or_default()
                .push(json!({"id":rid,"profile_id":p["id"],"display_name":p["display_name"]}));
        }
    }
    tx.commit().await?;
    let mut out = vec![];
    for (bid, b) in batches.into_iter().rev() {
        let mut row = fields(
            &b,
            &[
                "id",
                "status",
                "summary",
                "sync_cursor_before",
                "sync_cursor_after",
                "reviewed_at",
                "created_at",
            ],
        );
        row["revisions"] = json!(items.remove(&bid).unwrap_or_default());
        out.push(row);
    }
    Ok(Json(json!(out)))
}

#[derive(Deserialize)]
struct Review {
    approved: bool,
    revision_ids: Option<Vec<i64>>,
}
async fn review(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(bid): Path<i64>,
    Json(body): Json<Review>,
) -> Reply {
    a.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    let batch = tx.get(BATCH, bid).await?;
    account(&mut tx, &a, positive(&batch["account_id"])?).await?;
    if batch["status"] != "pending" {
        return Err(ApiError::conflict("Review batch is already finalized"));
    }
    let all = tx
        .find(REV, json!({"review_batch_id":bid}))
        .await?
        .iter()
        .map(id)
        .collect::<ApiResult<BTreeSet<_>>>()?;
    let mut summary = batch["summary"].clone();
    let selected = if body.approved {
        let ids = body
            .revision_ids
            .map(|v| v.into_iter().collect::<BTreeSet<_>>())
            .unwrap_or_else(|| all.clone());
        if ids.is_empty() || !ids.is_subset(&all) {
            return Err(ApiError::invalid(
                "Select at least one revision belonging to this review batch",
            ));
        }
        merge(
            &mut summary,
            json!({"approved_revision_ids":ids,"rejected_revision_ids":all.difference(&ids).collect::<Vec<_>>()}),
        );
        ids
    } else {
        if body.revision_ids.is_some() {
            return Err(ApiError::invalid(
                "revision_ids are valid only when approving a batch",
            ));
        }
        BTreeSet::new()
    };
    for rid in all {
        tx.update(
            REV,
            rid,
            json!({"review_state":if selected.contains(&rid){"approved"}else{"rejected"}}),
        )
        .await?;
    }
    let status = if body.approved {
        "approved"
    } else {
        "rejected"
    };
    tx.update(
        BATCH,
        bid,
        json!({
            "status": status,
            "summary": summary,
            "reviewed_by_user_id": a.user_id,
            "reviewed_at": now()
        }),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id":bid,"status":status})))
}
async fn set_revision(app: &App, a: &Actor, pid: i64, request: &Value, action: &str) -> Reply {
    a.require("settings:update")?;
    let rid = positive(&request["revision_id"])?;
    let mut tx = app.db.begin().await?;
    profile(&mut tx, a, pid).await?;
    let rev = tx
        .one(REV, json!({"id":rid,"profile_id":pid}))
        .await?
        .ok_or_else(|| ApiError::invalid("Revision does not belong to profile"))?;
    if rev["review_state"] != "approved" {
        return Err(ApiError::invalid(
            "revision must be approved before activation",
        ));
    }
    sync::activate(&mut tx, a, pid, rid, action).await?;
    tx.commit().await?;
    Ok(Json(json!({"profile_id":pid,"revision_id":rid})))
}
async fn activate(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    set_revision(&app, &a, pid, &body, "activate").await
}
async fn rollback(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    set_revision(&app, &a, pid, &body, "rollback").await
}
async fn set_frozen(app: &App, a: &Actor, aid: i64, frozen: bool) -> Reply {
    a.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    let row = account(&mut tx, a, aid).await?;
    if frozen {
        sync::stale(&mut tx, aid, "disconnected").await?
    }
    tx.update(ACCOUNT, aid, json!({"sync_frozen":frozen}))
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"id":aid,"stale":frozen||!row["last_sync_error"].is_null(),"sync_frozen":frozen}),
    ))
}
async fn freeze(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(aid): Path<i64>,
) -> Reply {
    set_frozen(&app, &a, aid, true).await
}
async fn resume(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(aid): Path<i64>,
) -> Reply {
    set_frozen(&app, &a, aid, false).await
}
