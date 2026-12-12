use super::*;
pub(super) fn routes(r: &mut Router) {
    r.get("/slicer/catalog/bindings", all);
    r.get(
        "/slicer/catalog/printers/{printer_id}/bindings",
        for_printer,
    );
    r.post("/slicer/catalog/bindings", create);
    r.put("/slicer/catalog/bindings/{binding_id}", update);
    r.post("/slicer/catalog/bindings/{binding_id}/disable", disable);
    r.get("/slicer/catalog/printers/{printer_id}/suggestion", suggest);
    r.get(
        "/slicer/catalog/printers/{printer_id}/classification",
        classify,
    );
    r.get("/slicer/catalog/mappings", mappings);
    r.post("/slicer/catalog/mappings", map);
    r.delete("/slicer/catalog/mappings/{mapping_id}", unmap);
    r.get("/slicer/catalog/filament-rules", rules);
    r.post("/slicer/catalog/filament-rules", add_rule);
    r.delete("/slicer/catalog/filament-rules/{rule_id}", delete_rule);
    r.get("/slicer/catalog/preferences/{id}", preferences);
    r.get(
        "/slicer/catalog/bindings/{binding_id}/preferences",
        preferences,
    );
    r.put("/slicer/catalog/preferences", save_preference);
    r.delete("/slicer/catalog/preferences/{id}", delete_preference);
    r.post("/slicer/catalog/profiles/{profile_id}/retire", retire);
    r.post("/slicer/catalog/evaluations", evaluate);
}
#[derive(Clone, Copy)]
pub(super) struct Entry<'a> {
    pub p: &'a Value,
    pub r: &'a Value,
    pub acc: &'a Value,
}
impl Entry<'_> {
    fn compatible(&self) -> Vec<&str> {
        names(
            self.r["content"]
                .get("compatible_printers")
                .unwrap_or(&metadata(self.r)["compatible_printers"]),
        )
    }
    fn matches(&self, names_set: &HashSet<String>) -> bool {
        [
            string(&self.p["display_name"]),
            string(&self.r["content"]["name"]),
        ]
        .into_iter()
        .chain(names(&metadata(self.r)["aliases"]))
        .any(|s| names_set.contains(&normalize(s)))
    }
    pub fn evidence(&self) -> Value {
        json!({
            "profile_id": self.p["id"],
            "revision_id": self.r["id"],
            "content_hash": self.r["content_hash"],
            "source": self.acc["source"],
            "account_id": self.acc["id"],
            "remote_account_id": self.acc["remote_account_id"],
            "remote_profile_id": self.p["remote_profile_id"]
        })
    }
}
fn normalize(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

// Read each table once per classification so adding a candidate does not add DB round trips.
pub(super) struct Catalog {
    pub printers: BTreeMap<i64, Value>,
    pub bindings: BTreeMap<i64, Value>,
    pub profiles: BTreeMap<i64, Value>,
    accounts: BTreeMap<i64, Value>,
    revisions: BTreeMap<i64, Value>,
    active: HashMap<i64, i64>,
    snapshots: HashMap<i64, Value>,
    pub mapped: HashMap<i64, BTreeSet<i64>>,
}
impl Catalog {
    pub async fn load(tx: &mut Tx) -> ApiResult<Self> {
        let mut active = HashMap::new();
        for r in tx.list(ACTIVE).await? {
            active.insert(positive(&r["profile_id"])?, positive(&r["revision_id"])?);
        }
        let mut mapped: HashMap<i64, BTreeSet<i64>> = HashMap::new();
        for m in tx.list(MAPPING).await? {
            mapped
                .entry(positive(&m["profile_id"])?)
                .or_default()
                .insert(positive(&m["printer_id"])?);
        }
        let mut snapshots = HashMap::new();
        for mut row in tx.list("printer_snapshots").await? {
            let stamp = string(&row["updated_at"]);
            if let Ok(d) = chrono::DateTime::parse_from_rfc3339(stamp)
                .map(|d| d.to_utc())
                .or_else(|_| {
                    stamp
                        .parse::<chrono::NaiveDateTime>()
                        .map(|dt| dt.and_utc())
                })
                && chrono::Utc::now() - d > chrono::Duration::seconds(60)
            {
                continue;
            }
            snapshots.insert(positive(&row["printer_id"])?, row["status"].take());
        }
        let ids: Vec<_> = active.values().copied().collect();
        let mut revisions = tx.select(REV, &json!({}))?;
        revisions.in_ids("id", &ids)?;
        Ok(Self {
            active,
            mapped,
            snapshots,
            printers: by_id(tx.list("printers").await?)?,
            bindings: by_id(tx.list(BIND).await?)?,
            profiles: by_id(tx.list(PROFILE).await?)?,
            accounts: by_id(tx.list(ACCOUNT).await?)?,
            revisions: by_id(revisions.rows(tx).await?)?,
        })
    }

    pub async fn include_history(&mut self, tx: &mut Tx, ids: &Value) -> ApiResult<()> {
        let missing: BTreeSet<_> = [&ids["printer"], &ids["process"]]
            .into_iter()
            .chain(list(&ids["filaments"]))
            .filter_map(Value::as_i64)
            .filter(|id| !self.revisions.contains_key(id))
            .collect();
        if !missing.is_empty() {
            let mut query = tx.select(REV, &json!({}))?;
            query.in_ids("id", &missing.into_iter().collect::<Vec<_>>())?;
            self.revisions.extend(by_id(query.rows(tx).await?)?);
        }
        Ok(())
    }
    pub fn printer(&self, a: &Actor, key: i64) -> ApiResult<&Value> {
        a.printer(key)?;
        self.printers
            .get(&key)
            .filter(|p| p["is_active"] == true)
            .ok_or_else(|| ApiError::not_found("Active printer not found"))
    }
    pub fn binding(&self, a: &Actor, key: i64) -> ApiResult<&Value> {
        let b = self
            .bindings
            .get(&key)
            .ok_or_else(|| ApiError::not_found("Binding not found"))?;
        a.printer(positive(&b["printer_id"])?)?;
        Ok(b)
    }
    pub fn exact(&self, rid: i64) -> Option<Entry<'_>> {
        let r = self.revisions.get(&rid)?;
        let p = self.profiles.get(&r["profile_id"].as_i64()?)?;
        let acc = self.accounts.get(&p["account_id"].as_i64()?)?;
        Some(Entry { p, r, acc })
    }
    pub fn active(&self, pid: i64) -> Option<Entry<'_>> {
        self.exact(*self.active.get(&pid)?)
            .filter(|e| e.p["id"] == pid && e.r["review_state"] == "approved")
    }
    pub fn available(&self, pid: i64, kind: &str, owner: Option<&Actor>) -> ApiResult<Entry<'_>> {
        self.active(pid)
            .filter(|e| {
                e.p["tombstoned_at"].is_null()
                    && (kind.is_empty() || e.p["profile_type"] == kind)
                    && (e.acc["sharing_state"] == "shared"
                        || owner.is_some_and(|a| visible(a, e.acc)))
            })
            .ok_or_else(|| {
                ApiError::invalid("Profile must have an active approved visible revision")
            })
    }
    pub fn nozzle(&self, b: &Value) -> Value {
        let status = b["printer_id"]
            .as_i64()
            .and_then(|i| self.snapshots.get(&i))
            .unwrap_or(&Value::Null);
        let tool = b["tool_index"].as_u64().unwrap_or_default();
        // Moonraker carries explicit tool indices. Bambu snapshots carry an
        // ordered array of nozzles, with the diameter encoded as a string.
        let nozzles = list(&status["nozzles"]);
        let explicit = nozzles
            .iter()
            .find(|n| n["tool_index"].as_u64() == Some(tool));
        let (diameter, confirmed) = if let Some(n) = explicit {
            (number(&n["diameter"]), n["status"] == "confirmed")
        } else {
            let diameter = usize::try_from(tool)
                .ok()
                .and_then(|index| nozzles.get(index))
                .filter(|n| n["tool_index"].is_null())
                .and_then(|n| number(&n["nozzle_diameter"]));
            (diameter, true)
        };
        let diameter = diameter.filter(|d| *d > 0.0);
        let state = if status["connected"] != true {
            "offline"
        } else if status["telemetry_stale"] == true {
            "stale"
        } else if !confirmed || diameter.is_none() {
            "unknown"
        } else {
            "confirmed"
        };
        json!({"status":state,"tool_index":tool,"diameter":diameter})
    }
    fn printer_entry(&self, b: &Value) -> Option<Entry<'_>> {
        self.available(b["profile_id"].as_i64()?, "printer", None)
            .ok()
    }
    fn readiness(
        &self,
        b: &Value,
        printer: Option<Entry<'_>>,
        n: &Value,
        defaults: bool,
    ) -> (&'static str, &'static str) {
        if b["is_active"] != true {
            return ("blocked", "binding_inactive");
        }
        let Some(printer) = printer else {
            return ("blocked", "profile_unavailable");
        };
        let raw = &printer.r["content"]["nozzle_diameter"];
        let expected = number(&b["expected_nozzle_diameter"]);
        if !raw.is_null() {
            let value = if list(raw).len() > 1 {
                b["tool_index"]
                    .as_u64()
                    .and_then(|i| usize::try_from(i).ok())
                    .and_then(|i| raw.get(i))
                    .unwrap_or(&Value::Null)
            } else {
                first(raw)
            };
            let diameter = number(value);
            if diameter.is_none_or(|d| d <= 0.0) {
                return ("blocked", "profile_nozzle_invalid");
            }
            if diameter != expected {
                return ("blocked", "profile_nozzle_mismatch");
            }
        }
        if defaults
            && ["process", "filament"].iter().any(|k| {
                b[format!("default_{k}_profile_id")]
                    .as_i64()
                    .is_none_or(|pid| self.available(pid, k, None).is_err())
            })
        {
            return ("blocked", "default_unavailable");
        }
        match string(&n["status"]) {
            "offline" => ("acknowledgement_required", "offline_unknown"),
            "stale" => ("acknowledgement_required", "telemetry_stale"),
            "confirmed" if number(&n["diameter"]) == expected => ("ready", "nozzle_match"),
            "confirmed" => ("blocked", "nozzle_mismatch"),
            _ => ("acknowledgement_required", "nozzle_unknown"),
        }
    }
    fn describe(&self, b: &Value) -> Value {
        let n = self.nozzle(b);
        let printer = self.printer_entry(b);
        let (state, reason) = self.readiness(b, printer, &n, true);
        let mut out = fields(
            b,
            &[
                "id",
                "printer_id",
                "profile_id",
                "tool_index",
                "default_process_profile_id",
                "default_filament_profile_id",
                "enforcement_state",
                "is_active",
                "confirmed_at",
            ],
        );
        let name = b["printer_id"]
            .as_i64()
            .and_then(|key| self.printers.get(&key))
            .map(|p| &p["name"]);
        merge(
            &mut out,
            json!({
                "printer_name": name,
                "profile_name": printer.map(|e|string(&e.p["display_name"])).unwrap_or("Unavailable profile"),
                "expected_nozzle_diameter": number(&b["expected_nozzle_diameter"]),
                "readiness": {
                    "state": state,
                    "reason_codes": [reason]
                },
                "nozzle": n
            }),
        );
        out
    }
    pub fn classify(
        &self,
        b: &Value,
        e: Entry<'_>,
        printer: Option<Entry<'_>>,
        n: &Value,
        selection: bool,
    ) -> Value {
        let result = |group: &str, compatibility: &str, readiness: &str, reasons: Vec<&str>| {
            let selectable = matches!(group, "selected_printer" | "unclassified");
            json!({
                "group": group,
                "compatibility": compatibility,
                "readiness": readiness,
                "reason_codes": reasons,
                "reason_details": reasons.iter().map(|s|s.replace('_'," ")).collect::<Vec<_>>(),
                "selectable": selectable,
                "auto_selectable": group=="selected_printer",
                "acknowledgement_required": selectable&&(group=="unclassified"||readiness=="acknowledgement_required")
            })
        };
        if !selection && !e.p["tombstoned_at"].is_null() {
            return result(
                "incompatible",
                "mismatch",
                "blocked",
                vec!["profile_tombstoned"],
            );
        }
        let declared: HashSet<_> = e.compatible().into_iter().map(normalize).collect();
        let mapped = e.p["id"].as_i64().and_then(|pid| self.mapped.get(&pid));
        let matches = |binding: &Value, p: Option<Entry<'_>>| {
            if declared.is_empty() {
                binding["printer_id"]
                    .as_i64()
                    .is_some_and(|i| mapped.is_some_and(|ids| ids.contains(&i)))
            } else {
                p.is_some_and(|p| p.matches(&declared))
            }
        };
        let selected = matches(b, printer);
        let other = !selection
            && !selected
            && self.bindings.values().any(|x| {
                x["printer_id"] != b["printer_id"]
                    && x["is_active"] == true
                    && self.printer_entry(x).is_some_and(|p| matches(x, Some(p)))
            });
        let (compat, reason) = if !declared.is_empty() {
            if selected {
                ("match", "resolved_metadata_match")
            } else {
                ("mismatch", "resolved_metadata_mismatch")
            }
        } else if selected {
            ("match", "administrator_mapping")
        } else if other {
            ("mismatch", "administrator_mapping_other_printer")
        } else {
            ("unknown", "compatibility_unknown")
        };
        if other {
            return result(
                "other_installed_printers",
                compat,
                "blocked",
                vec![reason, "other_installed_printer"],
            );
        }
        if compat == "mismatch" {
            return result("incompatible", compat, "blocked", vec![reason]);
        }
        let (state, code) = self.readiness(b, printer, n, false);
        result(
            if state == "blocked" {
                "incompatible"
            } else if selected {
                "selected_printer"
            } else {
                "unclassified"
            },
            compat,
            state,
            vec![reason, code],
        )
    }
    fn validate_default(
        &self,
        b: &Value,
        pid: i64,
        kind: &str,
        a: Option<&Actor>,
    ) -> ApiResult<()> {
        let e = self.available(pid, kind, a)?;
        if self.classify(b, e, self.printer_entry(b), &self.nozzle(b), false)["group"]
            != "selected_printer"
        {
            return Err(ApiError::invalid(format!(
                "Default {kind} profile is not compatible with binding"
            )));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Filter {
    printer_id: Option<i64>,
}
async fn all(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Query(q): Query<Filter>,
) -> Reply {
    listing(&app, &a, q.printer_id, false).await
}
async fn for_printer(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    listing(&app, &a, Some(pid), true).await
}
async fn listing(app: &App, a: &Actor, printer: Option<i64>, check: bool) -> Reply {
    a.require("printers:read")?;
    let mut tx = app.db.read().await?;
    let c = Catalog::load(&mut tx).await?;
    tx.commit().await?;
    if let Some(pid) = printer {
        a.printer(pid)?;
        if check {
            c.printer(a, pid)?;
        }
    }
    let rows: Vec<_> = c
        .bindings
        .values()
        .filter(|b| {
            b["printer_id"]
                .as_i64()
                .is_some_and(|i| printer.is_none_or(|p| i == p) && a.printer(i).is_ok())
        })
        .map(|b| c.describe(b))
        .collect();
    Ok(Json(json!(rows)))
}
fn diameter(v: &Value) -> ApiResult<f64> {
    number(v)
        .filter(|d| *d > 0.0 && *d < 100.0 && (*d * 100.0 - (*d * 100.0).round()).abs() < 1e-8)
        .ok_or_else(|| ApiError::invalid("Invalid nozzle diameter"))
}
fn validate_binding(c: &Catalog, a: &Actor, key: Option<i64>, b: &Value) -> ApiResult<()> {
    c.printer(a, positive(&b["printer_id"])?)?;
    c.available(positive(&b["profile_id"])?, "printer", None)?;
    for k in ["process", "filament"] {
        let v = &b[format!("default_{k}_profile_id")];
        if !v.is_null() {
            c.validate_default(b, positive(v)?, k, None)?
        }
    }
    let view = c.describe(b);
    if b["enforcement_state"] == "enforced" && view["readiness"]["state"] != "ready" {
        return Err(ApiError::structured(
            422,
            json!({"code":"printer_not_ready","reason_codes":view["readiness"]["reason_codes"]}),
        ));
    }
    if c.bindings.iter().any(|(i, x)| {
        Some(*i) != key
            && ["printer_id", "profile_id", "tool_index"]
                .iter()
                .all(|k| b[*k] == x[*k])
            && number(&b["expected_nozzle_diameter"]) == number(&x["expected_nozzle_diameter"])
    }) {
        return Err(ApiError::conflict("Exact binding already exists"));
    }
    Ok(())
}
async fn save_binding(app: &App, a: &Actor, key: Option<i64>, body: &Value) -> Reply {
    a.require("printers:update")?;
    if !body.is_object() {
        return Err(ApiError::invalid("Binding object required"));
    }
    let mut tx = app.db.begin().await?;
    let c = Catalog::load(&mut tx).await?;
    let mut b = if let Some(i) = key {
        c.binding(a, i)?.clone()
    } else {
        json!({
            "printer_id": positive(&body["printer_id"])?,
            "tool_index": 0,
            "is_active": true,
            "enforcement_state": "shadow"
        })
    };
    let allowed = [
        "profile_id",
        "expected_nozzle_diameter",
        "tool_index",
        "default_process_profile_id",
        "default_filament_profile_id",
        "enforcement_state",
        "is_active",
    ];
    merge(&mut b, fields(body, &allowed));
    if key.is_none() {
        b["is_active"] = json!(true)
    }
    b["expected_nozzle_diameter"] = json!(diameter(&b["expected_nozzle_diameter"])?);
    if !b["is_active"].is_boolean()
        || b["tool_index"].as_u64().is_none_or(|n| n > i32::MAX as u64)
        || !matches!(string(&b["enforcement_state"]), "shadow" | "enforced")
    {
        return Err(ApiError::invalid("Invalid binding state or tool"));
    }
    validate_binding(&c, a, key, &b)?;
    let mut changes = fields(&b, &allowed);
    merge(
        &mut changes,
        json!({"confirmed_by_user_id":a.user_id,"confirmed_at":now()}),
    );
    let row = if let Some(i) = key {
        tx.update(BIND, i, changes).await?
    } else {
        changes["printer_id"] = b["printer_id"].clone();
        tx.insert(BIND, changes).await?
    };
    tx.commit().await?;
    Ok(Json(c.describe(&row)))
}
async fn create(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    Ok((
        StatusCode::CREATED,
        save_binding(&app, &a, None, &body).await?,
    ))
}
async fn update(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<i64>,
    Json(body): Json<Value>,
) -> Reply {
    save_binding(&app, &a, Some(key), &body).await
}
async fn disable(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<i64>,
) -> Reply {
    a.require("printers:update")?;
    let mut tx = app.db.begin().await?;
    let b = tx.get(BIND, key).await?;
    a.printer(positive(&b["printer_id"])?)?;
    tx.update(BIND, key, json!({"is_active":false})).await?;
    tx.commit().await?;
    Ok(Json(json!({"id":key,"is_active":false})))
}
async fn suggest(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
) -> Reply {
    a.require("printers:read")?;
    let mut tx = app.db.read().await?;
    let c = Catalog::load(&mut tx).await?;
    tx.commit().await?;
    let printer = c.printer(&a, pid)?;
    let mut suggested = vec![];
    if printer["provider"] == "bambu" && normalize(string(&printer["model"])).contains("p1s") {
        for &i in c.profiles.keys() {
            if let Ok(e) = c.available(i, "printer", None)
                && [metadata(e.r), &e.r["content"]]
                    .iter()
                    .flat_map(|m| [&m["model"], &m["printer_model"]])
                    .find(|v| !string(v).is_empty())
                    .is_some_and(|m| normalize(string(m)).contains("p1s"))
            {
                suggested.push(i)
            }
        }
    }
    let ready = c
        .bindings
        .values()
        .any(|b| b["printer_id"] == pid && b["is_active"] == true);
    Ok(Json(json!({
        "printer_id": pid,
        "suggested_profile_ids": suggested,
        "requires_confirmation": true,
        "readiness": if ready{"configured"}else{"setup_required"}
    })))
}
#[derive(Deserialize)]
struct Target {
    binding_id: i64,
}
async fn classify(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
    Query(q): Query<Target>,
) -> Reply {
    a.require("printers:read")?;
    let mut tx = app.db.read().await?;
    let c = Catalog::load(&mut tx).await?;
    tx.commit().await?;
    c.printer(&a, pid)?;
    let b = c.binding(&a, q.binding_id)?;
    if b["printer_id"] != pid {
        return Err(ApiError::invalid("Binding does not target printer"));
    }
    let n = c.nozzle(b);
    let printer = c.printer_entry(b);
    let mut groups = json!({"selected_printer":[],"other_installed_printers":[],"unclassified":[],"incompatible":[]});
    let mut rows: Vec<_> = c
        .profiles
        .keys()
        .filter_map(|&i| c.available(i, "", Some(&a)).ok())
        .filter(|e| matches!(string(&e.p["profile_type"]), "process" | "filament"))
        .collect();
    rows.sort_by_key(|e| string(&e.p["display_name"]));
    for e in rows {
        let classification = c.classify(b, e, printer, &n, false);
        let group = string(&classification["group"]);
        if let Some(items) = groups[group].as_array_mut() {
            items.push(json!({
                "profile_id": e.p["id"],
                "revision_id": e.r["id"],
                "profile_type": e.p["profile_type"],
                "display_name": e.p["display_name"],
                "source": e.acc["source"],
                "account_id": e.acc["id"],
                "account_name": e.acc["display_name"],
                "stale": !e.p["stale_at"].is_null(),
                "classification": classification
            }));
        }
    }
    Ok(Json(groups))
}
async fn mappings(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("printers:read")?;
    let rows: Vec<_> = by_id(app.db.list(MAPPING).await?)?
        .into_values()
        .filter(|m| {
            m["printer_id"]
                .as_i64()
                .is_some_and(|i| a.printer(i).is_ok())
        })
        .map(|m| fields(&m, &["id", "profile_id", "printer_id"]))
        .collect();
    Ok(Json(json!(rows)))
}
async fn map(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    a.require("printers:update")?;
    let pid = positive(&body["profile_id"])?;
    let printer = positive(&body["printer_id"])?;
    let mut tx = app.db.begin().await?;
    let c = Catalog::load(&mut tx).await?;
    c.printer(&a, printer)?;
    if !c.available(pid, "", None)?.compatible().is_empty() {
        return Err(ApiError::invalid(
            "Administrator mappings can only fill unknown compatibility",
        ));
    }
    if c.mapped.get(&pid).is_some_and(|m| m.contains(&printer)) {
        return Err(ApiError::conflict("Compatibility mapping already exists"));
    }
    let row = tx
        .insert(
            MAPPING,
            json!({"profile_id":pid,"printer_id":printer,"created_by_user_id":a.user_id}),
        )
        .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(fields(&row, &["id", "profile_id", "printer_id"])),
    ))
}
async fn unmap(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<i64>,
) -> ApiResult<StatusCode> {
    a.require("printers:update")?;
    let mut tx = app.db.begin().await?;
    a.printer(positive(&tx.get(MAPPING, key).await?["printer_id"])?)?;
    tx.delete(MAPPING, key).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

const RULE_KEYS: [&str; 9] = [
    "scope",
    "filament_profile_id",
    "binding_id",
    "external_source",
    "external_identity",
    "material_type",
    "vendor",
    "nozzle_diameter_min",
    "nozzle_diameter_max",
];
async fn rules(Extension(app): Extension<App>, Extension(a): Extension<Actor>) -> Reply {
    a.require("printers:read")?;
    let bindings = by_id(app.db.list(BIND).await?)?;
    let mut out = vec![];
    for (key, row) in by_id(app.db.list(RULE).await?)? {
        if let Some(i) = row["binding_id"].as_i64()
            && !bindings.get(&i).is_some_and(|b| {
                b["printer_id"]
                    .as_i64()
                    .is_some_and(|p| a.printer(p).is_ok())
            })
        {
            continue;
        }
        let mut item = fields(&row, &RULE_KEYS);
        merge(&mut item, json!({"id":key,"is_active":row["is_active"]}));
        out.push(item)
    }
    Ok(Json(json!(out)))
}
async fn add_rule(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    a.require("settings:update")?;
    let mut row = fields(&body, &RULE_KEYS);
    for (key, limit) in [
        ("external_source", 64),
        ("external_identity", 255),
        ("material_type", 128),
        ("vendor", 255),
    ] {
        if !row[key].is_null() && !row[key].is_string() {
            return Err(ApiError::invalid("Text required"));
        }
        let s = string(&row[key]).trim();
        if s.chars().count() > limit {
            return Err(ApiError::invalid("Rule field too long"));
        }
        row[key] = json!((!s.is_empty()).then_some(s));
    }
    let keys = match string(&row["scope"]) {
        "exact_external"
            if row["external_source"].is_string() && row["external_identity"].is_string() =>
        {
            ["external_source", "external_identity"]
        }
        "signature" if row["material_type"].is_string() || row["vendor"].is_string() => {
            ["material_type", "vendor"]
        }
        _ => {
            return Err(ApiError::invalid(
                "Rule requires an external source and identity or a material or vendor signature",
            ));
        }
    };
    for k in ["nozzle_diameter_min", "nozzle_diameter_max"] {
        if !row[k].is_null() {
            row[k] = json!(diameter(&row[k])?)
        }
    }
    if let (Some(min), Some(max)) = (
        number(&row["nozzle_diameter_min"]),
        number(&row["nozzle_diameter_max"]),
    ) && min > max
    {
        return Err(ApiError::invalid(
            "Minimum nozzle diameter cannot exceed maximum",
        ));
    }
    let pid = positive(&row["filament_profile_id"])?;
    let mut tx = app.db.begin().await?;
    let c = Catalog::load(&mut tx).await?;
    c.available(pid, "filament", None)?;
    if !row["binding_id"].is_null() {
        let b = c.binding(&a, positive(&row["binding_id"])?)?;
        c.validate_default(b, pid, "filament", None)?;
        row["printer_profile_id"] = b["profile_id"].clone();
    }
    let mut filters = json!({"scope":row["scope"],"binding_id":row["binding_id"],"is_active":true});
    for k in keys {
        filters[k] = row[k].clone()
    }
    if tx.one(RULE, filters).await?.is_some() {
        return Err(ApiError::conflict("Filament rule already exists"));
    }
    merge(
        &mut row,
        json!({"created_by_user_id":a.user_id,"is_active":true}),
    );
    let inserted = tx.insert(RULE, row).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(fields(&inserted, &["id", "scope", "filament_profile_id"])),
    ))
}
async fn delete_rule(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<i64>,
) -> ApiResult<StatusCode> {
    a.require("settings:update")?;
    let mut tx = app.db.begin().await?;
    if let Some(bid) = tx.get(RULE, key).await?["binding_id"].as_i64() {
        a.printer(positive(&tx.get(BIND, bid).await?["printer_id"])?)?;
    }
    tx.delete(RULE, key).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
fn pref(row: &Value) -> Value {
    json!({"id":row["id"],"key":row["preference_key"],"value":row["value"]})
}
async fn preferences(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(bid): Path<i64>,
) -> Reply {
    a.require("printers:read")?;
    let Some(uid) = a.user_id else {
        return Ok(Json(json!([])));
    };
    a.printer(positive(&app.db.get(BIND, bid).await?["printer_id"])?)?;
    let rows = app
        .db
        .find(PREF, json!({"binding_id":bid,"user_id":uid}))
        .await?;
    Ok(Json(json!(rows.iter().map(pref).collect::<Vec<_>>())))
}
async fn save_preference(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    a.require("printers:read")?;
    let uid = a
        .user_id
        .ok_or_else(|| ApiError::conflict("Per-user preferences require an authenticated user"))?;
    let bid = positive(&body["binding_id"])?;
    let pid = positive(&body["profile_id"])?;
    let kind = required(&body, "profile_type")?;
    if !matches!(kind, "process" | "filament") {
        return Err(ApiError::invalid("Invalid profile type"));
    }
    let mut tx = app.db.begin().await?;
    let c = Catalog::load(&mut tx).await?;
    c.validate_default(c.binding(&a, bid)?, pid, kind, Some(&a))?;
    let row = tx
        .upsert(
            PREF,
            json!({"binding_id":bid,"user_id":uid,"preference_key":format!("{kind}_profile")}),
            json!({"value":{"profile_id":pid}}),
        )
        .await?;
    tx.commit().await?;
    Ok(Json(pref(&row)))
}
async fn delete_preference(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(key): Path<i64>,
) -> ApiResult<StatusCode> {
    a.require("printers:read")?;
    let mut tx = app.db.begin().await?;
    let row = tx.get(PREF, key).await?;
    if a.user_id.is_none() || row["user_id"] != json!(a.user_id) {
        return Err(ApiError::not_found("Preference not found"));
    }
    a.printer(positive(
        &tx.get(BIND, positive(&row["binding_id"])?).await?["printer_id"],
    )?)?;
    tx.delete(PREF, key).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) struct References {
    bindings: Vec<Value>,
    mappings: Vec<Value>,
    rules: Vec<Value>,
    prefs: Vec<Value>,
}
const PROFILE_KEYS: [&str; 3] = [
    "profile_id",
    "default_process_profile_id",
    "default_filament_profile_id",
];
pub(super) async fn references(tx: &mut Tx, pid: i64) -> ApiResult<References> {
    Ok(References {
        bindings: tx
            .list(BIND)
            .await?
            .into_iter()
            .filter(|b| PROFILE_KEYS.iter().any(|k| b[*k] == pid))
            .collect(),
        mappings: tx.find(MAPPING, json!({"profile_id":pid})).await?,
        rules: tx.find(RULE, json!({"filament_profile_id":pid})).await?,
        prefs: tx
            .list(PREF)
            .await?
            .into_iter()
            .filter(|p| p["value"]["profile_id"] == pid)
            .collect(),
    })
}
impl References {
    pub fn ensure_unused(&self) -> ApiResult<()> {
        if [&self.bindings, &self.mappings, &self.rules, &self.prefs]
            .iter()
            .all(|r| r.is_empty())
        {
            return Ok(());
        }
        let ids = |rows: &[Value]| {
            rows.iter()
                .filter_map(|r| r["id"].as_i64())
                .collect::<BTreeSet<_>>()
        };
        Err(ApiError::structured(
            409,
            json!({
                "code": "profile_replacement_required",
                "binding_ids": ids(&self.bindings),
                "mapping_ids": ids(&self.mappings),
                "rule_ids": ids(&self.rules),
                "preference_ids": ids(&self.prefs)
            }),
        ))
    }
}
#[derive(Deserialize)]
struct Retirement {
    replacement_profile_id: Option<i64>,
    #[serde(default)]
    disable_references: bool,
}
async fn retire(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Path(pid): Path<i64>,
    Json(body): Json<Retirement>,
) -> Reply {
    a.require("settings:update")?;
    let replace = body.replacement_profile_id;
    if replace.is_some() && body.disable_references || replace == Some(pid) {
        return Err(ApiError::invalid(
            "Choose a different replacement or disable references",
        ));
    }
    let mut tx = app.db.begin().await?;
    let p = profile(&mut tx, &a, pid).await?;
    let refs = references(&mut tx, pid).await?;
    let mut disabled = BTreeSet::new();
    if replace.is_none() && !body.disable_references {
        refs.ensure_unused()?
    }
    let c = Catalog::load(&mut tx).await?;
    let kind = string(&p["profile_type"]);
    let authority = if let Some(new) = replace {
        !c.available(new, kind, None)?.compatible().is_empty()
    } else {
        false
    };
    for b in &refs.bindings {
        let bid = id(b)?;
        a.printer(positive(&b["printer_id"])?)?;
        if let Some(new) = replace {
            let mut changes = json!({});
            for k in PROFILE_KEYS {
                if b[k] == pid {
                    changes[k] = json!(new)
                }
            }
            let mut proposed = b.clone();
            merge(&mut proposed, changes.clone());
            validate_binding(&c, &a, Some(bid), &proposed)?;
            tx.update(BIND, bid, changes).await?;
            tx.update_where(
                RULE,
                json!({"binding_id":bid,"printer_profile_id":pid}),
                json!({"printer_profile_id":new}),
            )
            .await?;
        } else if b["is_active"] == true {
            disabled.insert(bid);
            tx.update(BIND, bid, json!({"is_active":false})).await?;
        }
    }
    for m in &refs.mappings {
        let printer = positive(&m["printer_id"])?;
        a.printer(printer)?;
        if let Some(new) = replace
            && !authority
            && !c.mapped.get(&new).is_some_and(|ids| ids.contains(&printer))
        {
            tx.update(MAPPING, id(m)?, json!({"profile_id":new}))
                .await?;
        } else {
            tx.delete(MAPPING, id(m)?).await?;
        }
    }
    for r in refs.rules.iter().chain(&refs.prefs) {
        if let Some(bid) = r["binding_id"].as_i64() {
            let b = c.binding(&a, bid)?;
            if let Some(new) = replace {
                c.validate_default(b, new, kind, None)?
            }
        }
    }
    for r in refs.rules {
        tx.update(
            RULE,
            id(&r)?,
            if let Some(new) = replace {
                json!({"filament_profile_id":new})
            } else {
                json!({"is_active":false})
            },
        )
        .await?;
    }
    for mut pref in refs.prefs {
        if let Some(new) = replace {
            pref["value"]["profile_id"] = json!(new);
            tx.update(PREF, id(&pref)?, fields(&pref, &["value"]))
                .await?;
        } else {
            tx.delete(PREF, id(&pref)?).await?;
        }
    }
    tx.update(PROFILE, pid, json!({"tombstoned_at":now()}))
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"profile_id":pid,"replacement_profile_id":replace,"disabled_binding_ids":disabled,"retired":true}),
    ))
}
async fn evaluate(
    Extension(app): Extension<App>,
    Extension(a): Extension<Actor>,
    Json(body): Json<Value>,
) -> Reply {
    a.require("printers:read")?;
    let pid = positive(&body["profile_id"])?;
    let bid = positive(&body["binding_id"])?;
    let mut tx = app.db.begin().await?;
    let c = Catalog::load(&mut tx).await?;
    let b = c.binding(&a, bid)?;
    let e = c
        .active(pid)
        .filter(|e| {
            visible(&a, e.acc) && matches!(string(&e.p["profile_type"]), "process" | "filament")
        })
        .ok_or_else(|| ApiError::invalid("Process or filament profile is required"))?;
    let n = c.nozzle(b);
    let result = c.classify(b, e, c.printer_entry(b), &n, false);
    let eligible = result["group"] == "selected_printer" && result["selectable"] == true;
    let mapped = c.mapped.get(&pid).cloned().unwrap_or_default();
    let row = tx
        .insert(
            "slicer_selection_evaluations",
            json!({
                "printer_id": b["printer_id"],
                "binding_id": bid,
                "readiness_state": result["readiness"],
                "selected_revision_ids": {(string(&e.p["profile_type"])):e.r["id"]},
                "compatibility_evidence": {
                    "classification": result,
                    "administrator_mapping_printer_ids": mapped,
                    "legacy_eligible": true,
                    "new_eligible": eligible
                },
                "nozzle_evidence": n,
                "acknowledgement": body["acknowledgement"]
            }),
        )
        .await?;
    tx.commit().await?;
    Ok(Json(
        json!({"evaluation_id":row["id"],"dispatch_eligible":true,"differs":!eligible,"classification":result}),
    ))
}
