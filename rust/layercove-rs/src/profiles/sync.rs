use super::*;

#[derive(Clone)]
pub(super) struct Item {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub content: Value,
    pub meta: Value,
    pub version: Value,
}
impl Item {
    pub fn new(
        key: String,
        name: String,
        kind: &str,
        content: Value,
        version: Value,
    ) -> ApiResult<Self> {
        if key.is_empty()
            || key.chars().count() > 512
            || name.chars().count() > 512
            || !KINDS.contains(&kind)
        {
            return Err(ApiError::invalid("Invalid profile identity"));
        }
        validate_content(&content)?;
        let meta = json!({"compatible_printers":string_list(&content["compatible_printers"])});
        Ok(Self {
            key,
            name,
            kind: kind.to_owned(),
            content,
            meta,
            version,
        })
    }
    pub fn local(row: &Value) -> ApiResult<Self> {
        let content: Value = serde_json::from_str(string(&row["setting"]))
            .map_err(|_| ApiError::invalid("Invalid local preset content"))?;
        let mut item = Self::new(
            id(row)?.to_string(),
            row["name"].as_str().unwrap_or_default().into(),
            string(&row["preset_type"]),
            content,
            row["version"].clone(),
        )?;
        if item.content.get("compatible_printers").is_none()
            && let Ok(v) = serde_json::from_str(string(&row["compatible_printers"]))
        {
            item.meta["compatible_printers"] = string_list(&v);
        }
        Ok(item)
    }
}
pub(super) struct Snapshot<'a> {
    pub source: &'a str,
    pub remote: &'a str,
    pub name: &'a str,
    pub owner: Option<i64>,
    pub cursor: Option<String>,
    pub items: Vec<Item>,
    pub partial: bool,
}

fn dependencies(v: &Value, refs: &mut BTreeSet<String>) {
    match v {
        Value::Object(o) => {
            for (k, x) in o {
                if matches!(
                    k.as_str(),
                    "dependency_id" | "profile_id" | "remote_profile_id" | "source_inherits"
                ) && let Some(s) = x.as_str()
                {
                    refs.insert(s.to_owned());
                } else {
                    dependencies(x, refs)
                }
            }
        }
        Value::Array(a) => {
            for x in a {
                if let Some(s) = x.as_str() {
                    refs.insert(s.to_owned());
                } else {
                    dependencies(x, refs)
                }
            }
        }
        _ => (),
    }
}

pub(super) async fn local(tx: &mut Tx, a: &Actor) -> ApiResult<()> {
    let existing = tx
        .one(
            ACCOUNT,
            json!({"source":"local","remote_account_id":"installation"}),
        )
        .await?;
    if existing.as_ref().is_some_and(|x| x["sync_frozen"] == true) {
        return Ok(());
    }
    let rows = tx.list(LOCAL).await?;
    if existing.is_none() && rows.is_empty() {
        return Ok(());
    }
    let items = rows.iter().map(Item::local).collect::<ApiResult<_>>()?;
    ingest(
        tx,
        a,
        Snapshot {
            source: "local",
            remote: "installation",
            name: "LayerCove local presets",
            owner: None,
            cursor: None,
            items,
            partial: false,
        },
    )
    .await?;
    Ok(())
}

pub(super) async fn activate(
    tx: &mut Tx,
    a: &Actor,
    pid: i64,
    rid: i64,
    action: &str,
) -> ApiResult<()> {
    let mut row = json!({"revision_id":rid,"activated_by_user_id":a.user_id,"activated_at":now()});
    tx.upsert(ACTIVE, json!({"profile_id":pid}), row.clone())
        .await?;
    row["action"] = json!(action);
    row["profile_id"] = json!(pid);
    tx.insert(EVENT, row).await?;
    Ok(())
}

async fn auto_activate(
    tx: &mut Tx,
    a: &Actor,
    acc: i64,
    current: &[(i64, i64)],
    created: &[i64],
) -> ApiResult<()> {
    for batch in tx
        .find(BATCH, json!({"account_id":acc,"status":"pending"}))
        .await?
    {
        let bid = id(&batch)?;
        let filters = json!({"review_batch_id":bid,"review_state":"pending"});
        let mut ids = tx
            .find(REV, filters.clone())
            .await?
            .iter()
            .map(id)
            .collect::<ApiResult<Vec<_>>>()?;
        ids.sort_unstable();
        tx.update_where(REV, filters, json!({"review_state":"approved"}))
            .await?;
        let mut summary = batch["summary"].clone();
        merge(
            &mut summary,
            json!({"approved_revision_ids":ids,"rejected_revision_ids":[],"approved_without_review":true}),
        );
        tx.update(
            BATCH,
            bid,
            json!({
                "status": "approved",
                "reviewed_at": now(),
                "reviewed_by_user_id": a.user_id,
                "summary": summary
            }),
        )
        .await?;
    }
    let created: HashSet<_> = created.iter().copied().collect();
    let mut actions = BTreeMap::new();
    for (_, row) in by_id(tx.list(EVENT).await?)? {
        actions.insert(positive(&row["profile_id"])?, row["action"].clone());
    }
    let mut active = HashMap::new();
    for row in tx.list(ACTIVE).await? {
        active.insert(
            positive(&row["profile_id"])?,
            positive(&row["revision_id"])?,
        );
    }
    for &(pid, rid) in current {
        if active.get(&pid) == Some(&rid) {
            continue;
        }
        if !created.contains(&rid)
            && (actions.get(&pid).is_some_and(|act| act == "rollback")
                || tx.get(REV, rid).await?["review_state"] != "approved")
        {
            continue;
        }
        activate(tx, a, pid, rid, "activate").await?;
    }
    Ok(())
}

pub(super) async fn ingest(tx: &mut Tx, a: &Actor, snap: Snapshot<'_>) -> ApiResult<Value> {
    let Snapshot {
        source,
        remote,
        name,
        owner,
        cursor,
        items,
        partial,
    } = snap;
    let keys = json!({"source":source,"remote_account_id":remote});
    let shared = source == "standard" || source == "local" && remote == "installation";
    let acc = if let Some(acc) = tx.one(ACCOUNT, keys.clone()).await? {
        if acc["user_id"] != json!(owner) {
            return Err(ApiError::forbidden(
                "Catalog account belongs to another user",
            ));
        }
        if acc["sync_frozen"] == true {
            return Err(ApiError::conflict("Catalog account is frozen"));
        }
        acc
    } else {
        let mut data = keys;
        merge(
            &mut data,
            json!({
                "user_id": owner,
                "display_name": name,
                "sharing_state": if shared{"shared"}else{"private"},
                "consent_at": shared.then(now)
            }),
        );
        tx.insert(ACCOUNT, data).await?
    };
    let aid = id(&acc)?;
    let mut existing = HashMap::new();
    let mut by_remote: HashMap<String, HashMap<String, i64>> = HashMap::new();
    for p in tx.find(PROFILE, json!({"account_id":aid})).await? {
        let key = string(&p["remote_profile_id"]).to_owned();
        by_remote
            .entry(key.clone())
            .or_default()
            .insert(string(&p["profile_type"]).to_owned(), id(&p)?);
        existing.insert((string(&p["profile_type"]).to_owned(), key), p);
    }
    let mut changed = !partial && acc["sync_cursor"] != json!(cursor);
    let mut pending = Vec::new();
    let mut current = Vec::new();
    let mut seen = HashSet::new();
    let mut count = items.len();
    for item in &items {
        let key = (item.kind.clone(), item.key.clone());
        if !seen.insert(key.clone()) {
            return Err(ApiError::invalid("Duplicate catalog identity"));
        }
        let old = existing.remove(&key);
        let same_name = old.as_ref().is_some_and(|p| p["display_name"] == item.name);
        let pid = if let Some(p) = old {
            let pid = id(&p)?;
            if !same_name || !p["tombstoned_at"].is_null() {
                if !same_name && source == "standard" {
                    for rev in tx.find(REV, json!({"profile_id":pid})).await? {
                        if rev["resolved_metadata"]["display_name"].is_null() {
                            let mut meta = rev["resolved_metadata"].clone();
                            meta["display_name"] = p["display_name"].clone();
                            tx.update(REV, id(&rev)?, json!({"resolved_metadata":meta}))
                                .await?;
                        }
                    }
                }
                tx.update(
                    PROFILE,
                    pid,
                    json!({"display_name":item.name,"tombstoned_at":null}),
                )
                .await?;
                changed = true;
            }
            pid
        } else {
            changed = true;
            let p = tx
                .insert(
                    PROFILE,
                    json!({
                        "account_id": aid,
                        "remote_profile_id": item.key,
                        "profile_type": item.kind,
                        "display_name": item.name
                    }),
                )
                .await?;
            let pid = id(&p)?;
            by_remote
                .entry(item.key.clone())
                .or_default()
                .insert(item.kind.clone(), pid);
            pid
        };
        let mut input = json!({"content":item.content,"metadata":item.meta});
        if source == "standard" {
            input["display_name"] = json!(item.name)
        }
        let hash = digest(&input);
        let mut rev = tx
            .one(REV, json!({"profile_id":pid,"content_hash":hash}))
            .await?;
        if rev.is_none() && same_name && source == "standard" {
            remove(&mut input, "display_name");
            if let Some(old) = tx
                .one(REV, json!({"profile_id":pid,"content_hash":digest(&input)}))
                .await?
            {
                let mut meta = old["resolved_metadata"].clone();
                meta["display_name"] = json!(item.name);
                rev = Some(
                    tx.update(
                        REV,
                        id(&old)?,
                        json!({"content_hash":hash,"resolved_metadata":meta}),
                    )
                    .await?,
                );
            }
        }
        if let Some(rev) = rev {
            current.push((pid, id(&rev)?));
        } else {
            pending.push((pid, hash, item));
            changed = true;
        }
    }
    if !partial {
        count += existing.len();
        for p in existing.into_values() {
            let pid = id(&p)?;
            if source == "local" {
                bindings::references(tx, pid).await?.ensure_unused()?;
            }
            if p["tombstoned_at"].is_null() {
                tx.update(PROFILE, pid, json!({"tombstoned_at":now()}))
                    .await?;
                changed = true;
            }
        }
        let stamp = now();
        tx.update_where(PROFILE, json!({"account_id":aid}), json!({"stale_at":null}))
            .await?;
        tx.update(
            ACCOUNT,
            aid,
            json!({
                "display_name": name,
                "sync_cursor": cursor,
                "last_sync_at": stamp,
                "last_successful_sync_at": stamp,
                "last_sync_error": null
            }),
        )
        .await?;
    }
    let batch = if changed {
        Some(id(&tx
            .insert(
                BATCH,
                json!({
                    "account_id": aid,
                    "sync_cursor_before": acc["sync_cursor"],
                    "sync_cursor_after": cursor,
                    "summary": {
                        "profiles": count,
                        "revisions": pending.len()
                    },
                    "status": "pending"
                }),
            )
            .await?)?)
    } else {
        None
    };
    let mut revisions = Vec::new();
    for (pid, hash, item) in pending {
        let mut refs = BTreeSet::new();
        dependencies(&item.content, &mut refs);
        dependencies(&item.meta, &mut refs);
        let ids: BTreeSet<_> = refs
            .iter()
            .filter_map(|key| {
                let candidates = by_remote.get(key)?;
                if item.meta["source_inherits"] == *key {
                    candidates.get(&item.kind)
                } else if candidates.len() == 1 {
                    candidates.values().next()
                } else {
                    // Preserve the untyped reference but never guess a profile kind.
                    None
                }
            })
            .collect();
        let rev = tx
            .insert(
                REV,
                json!({
                    "profile_id": pid,
                    "review_batch_id": batch,
                    "remote_revision_id": item.version,
                    "created_by_user_id": a.user_id,
                    "content_hash": hash,
                    "content": item.content,
                    "review_state": "pending",
                    "resolved_metadata": {
                        "display_name": item.name,
                        "metadata": item.meta,
                        "dependency_refs": refs,
                        "dependency_ids": ids
                    }
                }),
            )
            .await?;
        let rid = id(&rev)?;
        revisions.push(rid);
        current.push((pid, rid));
    }
    for &(pid, rid) in &current {
        if tx
            .update_where(
                SOURCE,
                json!({"profile_id":pid}),
                json!({"revision_id":rid}),
            )
            .await?
            == 0
        {
            tx.insert(SOURCE, json!({"profile_id":pid,"revision_id":rid}))
                .await?;
        }
    }
    if partial && let Some(bid) = batch {
        // A filament copy is independently approved. It does not finalize
        // earlier batches still awaiting an administrator's decision.
        tx.update_where(
            REV,
            json!({"review_batch_id": bid}),
            json!({"review_state":"approved"}),
        )
        .await?;
        tx.update(
            BATCH,
            bid,
            json!({
                "status":"approved",
                "reviewed_at":now(),
                "reviewed_by_user_id":a.user_id,
                "summary":{
                    "profiles":count,
                    "revisions":revisions.len(),
                    "approved_revision_ids":revisions,
                    "rejected_revision_ids":[]
                }
            }),
        )
        .await?;
        for (pid, rid) in current {
            activate(tx, a, pid, rid, "activate").await?;
        }
    } else if source == "local" || acc["sharing_state"] != "shared" {
        auto_activate(tx, a, aid, &current, &revisions).await?;
    }
    Ok(json!({"account_id":aid,"review_batch_id":batch,"revision_ids":revisions,"cursor":cursor}))
}

pub(super) async fn stale(tx: &mut Tx, aid: i64, error: &str) -> ApiResult<()> {
    let stamp = now();
    tx.update(
        ACCOUNT,
        aid,
        json!({"last_sync_at":stamp,"last_sync_error":error}),
    )
    .await?;
    tx.update_where(
        PROFILE,
        json!({"account_id":aid}),
        json!({"stale_at":stamp}),
    )
    .await?;
    Ok(())
}
pub(super) async fn before(
    app: &App,
    source: &str,
    remote: &str,
    owner: Option<i64>,
) -> ApiResult<Option<Value>> {
    let acc = app
        .db
        .one(ACCOUNT, json!({"source":source,"remote_account_id":remote}))
        .await?;
    if let Some(row) = &acc {
        if row["user_id"] != json!(owner) {
            return Err(ApiError::forbidden(
                "Catalog account belongs to another user",
            ));
        }
        if row["sync_frozen"] == true {
            return Err(ApiError::conflict("Catalog account is frozen"));
        }
    }
    Ok(acc)
}
pub(super) async fn commit(
    app: &App,
    a: &Actor,
    snapshot: Snapshot<'_>,
    previous: Option<&Value>,
) -> ApiResult<Value> {
    let mut tx = app.db.begin().await?;
    let live = tx
        .one(
            ACCOUNT,
            json!({"source":snapshot.source,"remote_account_id":snapshot.remote}),
        )
        .await?;
    // A concurrent sync can finish while this caller is waiting on the provider.
    if live
        .as_ref()
        .map(|r| (&r["id"], &r["sync_cursor"], &r["last_sync_at"]))
        != previous.map(|r| (&r["id"], &r["sync_cursor"], &r["last_sync_at"]))
    {
        return Err(ApiError::conflict("Catalog changed during sync"));
    }
    let result = ingest(&mut tx, a, snapshot).await?;
    tx.commit().await?;
    Ok(result)
}
pub(super) async fn failed(app: &App, previous: Option<&Value>) -> ApiResult<()> {
    if let Some(acc) = previous {
        let mut tx = app.db.begin().await?;
        let aid = id(acc)?;
        let live = tx.get(ACCOUNT, aid).await?;
        if live["last_sync_at"] == acc["last_sync_at"] && live["sync_frozen"] != true {
            stale(&mut tx, aid, "sync_failed").await?;
        }
        tx.commit().await?;
    }
    Ok(())
}
