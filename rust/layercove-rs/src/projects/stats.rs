use super::*;

// A log entry counts one run. The file's quantity counts parts, while a
// failure counts once even if the build plate held several parts.
#[derive(Default)]
struct Totals {
    runs: i64,
    parts: i64,
    completed: i64,
    failures: i64,
    queued: i64,
    printing: i64,
    seconds: f64,
    filament: f64,
    cost: f64,
    energy: f64,
    energy_cost: f64,
    previews: Vec<Value>,
    files: usize,
}

pub(super) fn round(n: f64, scale: f64) -> f64 {
    (n * scale).round_ties_even() / scale
}

fn progress(done: i64, target: &Value) -> Option<f64> {
    target
        .as_f64()
        .filter(|n| *n > 0.0)
        .map(|target| round(done as f64 / target * 100.0, 10.0))
}

fn remaining(done: i64, target: &Value) -> Option<i64> {
    target
        .as_i64()
        .filter(|n| *n > 0)
        .map(|n| n.saturating_sub(done).max(0))
}

impl Totals {
    fn record(&mut self, log: &Value, quantity: i64) -> ApiResult<()> {
        self.runs += 1;
        self.parts = add_quantity(self.parts, quantity)?;
        match text(log, "status") {
            "completed" => self.completed = add_quantity(self.completed, quantity)?,
            "failed" | "aborted" | "cancelled" | "stopped" => self.failures += 1,
            _ => {}
        }
        self.seconds += number(log, "duration_seconds");
        self.filament += number(log, "filament_used_grams");
        self.cost += number(log, "cost");
        self.energy += number(log, "energy_kwh");
        self.energy_cost += number(log, "energy_cost");
        Ok(())
    }

    fn detail(&self, p: &Value, items: &[Value]) -> Value {
        let bom_cost = items
            .iter()
            .map(|item| number(item, "unit_price") * number(item, "quantity_needed"))
            .sum();
        json!({
            "total_archives":self.runs,"total_items":self.parts,"completed_prints":self.completed,
            "failed_prints":self.failures,"queued_prints":self.queued,"in_progress_prints":self.printing,
            "total_print_time_hours":round(self.seconds/3600.0,100.0),
            "total_filament_grams":round(self.filament,100.0),
            "progress_percent":progress(self.runs,&p["target_count"]),
            "parts_progress_percent":progress(self.completed,&p["target_parts_count"]),
            "estimated_cost":round(self.cost,100.0),"total_energy_kwh":round(self.energy,1000.0),
            "total_energy_cost":round(self.energy_cost,1000.0),
            "remaining_prints":remaining(self.runs,&p["target_count"]),
            "remaining_parts":remaining(self.completed,&p["target_parts_count"]),
            "bom_total_items":items.len(),"bom_completed_items":items.iter().filter(|i|bom::complete(i)).count(),
            "bom_cost":round(bom_cost,100.0)
        })
    }
}

fn add_quantity(current: i64, quantity: i64) -> ApiResult<i64> {
    current
        .checked_add(quantity)
        .ok_or_else(|| ApiError::internal("Project part count is too large"))
}

async fn totals(
    app: &App,
    actor: &Actor,
    projects: &[Value],
    cards: bool,
    templates: bool,
) -> ApiResult<HashMap<i64, Totals>> {
    let mut totals = HashMap::new();
    for p in projects {
        totals.insert(id(p)?, Totals::default());
    }
    if totals.is_empty() {
        return Ok(totals);
    }
    let filter = if let [project] = projects {
        json!({"project_id":project["id"]})
    } else {
        json!({})
    };
    let mut sources = HashMap::new();
    let columns = [
        "id",
        "project_id",
        "printer_id",
        "quantity",
        "created_at",
        "deleted_at",
        "print_name",
        "thumbnail_path",
        "status",
        "filament_type",
        "filament_color",
    ];
    let mut archives = app.db.pick(ARCHIVES, &columns, filter.clone()).await?;
    if cards && !templates {
        linked::newest(&mut archives);
    }
    for a in archives {
        let Some(pid) = a["project_id"].as_i64() else {
            continue;
        };
        let Some(stats) = totals.get_mut(&pid) else {
            continue;
        };
        if !allowed_printer(actor, &a) {
            continue;
        }
        stats.files += 1;
        if templates {
            continue;
        }
        sources.insert(id(&a)?, (pid, a["quantity"].as_i64().unwrap_or_default()));
        if cards && a["deleted_at"].is_null() && stats.previews.len() < 6 {
            stats.previews.push(fields(
                &a,
                &[
                    "id",
                    "print_name",
                    "thumbnail_path",
                    "status",
                    "filament_type",
                    "filament_color",
                ],
            ));
        }
    }
    if templates {
        return Ok(totals);
    }
    if !sources.is_empty() {
        let columns = [
            "archive_id",
            "printer_id",
            "status",
            "duration_seconds",
            "filament_used_grams",
            "cost",
            "energy_kwh",
            "energy_cost",
        ];
        let only = if sources.len() == 1 {
            json!({"archive_id":sources.keys().next()})
        } else {
            json!({})
        };
        let logs = app.db.pick("print_log_entries", &columns, only).await?;
        for log in logs {
            if let Some((pid, quantity)) =
                log["archive_id"].as_i64().and_then(|aid| sources.get(&aid))
                && let Some(s) = totals.get_mut(pid)
                && allowed_printer(actor, &log)
            {
                s.record(&log, *quantity)?;
            }
        }
    }
    let columns = ["project_id", "printer_id", "status"];
    for q in app.db.pick(QUEUE, &columns, filter).await? {
        if let Some(s) = q["project_id"]
            .as_i64()
            .and_then(|pid| totals.get_mut(&pid))
            && allowed_printer(actor, &q)
        {
            match text(&q, "status") {
                "pending" => s.queued += 1,
                "printing" => s.printing += 1,
                _ => {}
            }
        }
    }
    Ok(totals)
}

pub(super) async fn cards(
    app: &App,
    actor: &Actor,
    projects: Vec<Value>,
    templates: bool,
) -> Reply {
    let mut stats = totals(app, actor, &projects, true, templates).await?;
    let mut cards = Vec::with_capacity(projects.len());
    for project in projects {
        let s = stats.remove(&id(&project)?).unwrap_or_default();
        let mut card = fields(
            &project,
            &[
                "id",
                "name",
                "description",
                "color",
                "status",
                "target_count",
                "target_parts_count",
                "budget",
                "created_at",
                "url",
                "cover_image_filename",
            ],
        );
        if templates {
            card["target_parts_count"] = Value::Null;
            card["archive_count"] = json!(s.files);
            card["progress_percent"] = Value::Null;
        } else {
            card["archive_count"] = json!(s.runs);
            card["progress_percent"] = json!(progress(s.runs, &project["target_count"]));
        }
        card["total_items"] = json!(s.parts);
        card["completed_count"] = json!(s.completed);
        card["failed_count"] = json!(s.failures);
        card["queue_count"] = json!(s.queued + s.printing);
        card["archives"] = Value::Array(s.previews);
        cards.push(card);
    }
    Ok(Json(Value::Array(cards)))
}

pub(super) async fn detail(app: &App, actor: &Actor, mut project: Value) -> Reply {
    let pid = id(&project)?;
    let parent = if let Some(parent) = project["parent_id"].as_i64() {
        app.db
            .one(PROJECTS, json!({"id":parent}))
            .await?
            .map(|mut p| p["name"].take())
    } else {
        None
    };
    project["parent_name"] = json!(parent);
    let mut children = app.db.find(PROJECTS, json!({"parent_id":pid})).await?;
    children.sort_by(|a, b| text(a, "name").cmp(text(b, "name")));
    if !children.is_empty() {
        let mut completed = HashMap::<i64, i64>::new();
        for child in &children {
            completed.insert(id(child)?, 0);
        }
        let columns = ["project_id", "printer_id", "quantity"];
        let filter = json!({"status":"completed"});
        for row in app.db.pick(ARCHIVES, &columns, filter).await? {
            if let Some(pid) = row["project_id"].as_i64()
                && let Some(count) = completed.get_mut(&pid)
                && allowed_printer(actor, &row)
            {
                *count = add_quantity(*count, row["quantity"].as_i64().unwrap_or_default())?;
            }
        }
        for child in &mut children {
            let done = completed.get(&id(child)?).copied().unwrap_or_default();
            let percent = progress(done, &child["target_count"]);
            *child = fields(child, &["id", "name", "color", "status"]);
            child["progress_percent"] = json!(percent);
        }
    }
    project["children"] = Value::Array(children);
    let stats = totals(app, actor, std::slice::from_ref(&project), false, false)
        .await?
        .remove(&pid)
        .unwrap_or_default();
    let items = app.db.find(BOM, json!({"project_id":pid})).await?;
    project["stats"] = stats.detail(&project, &items);
    Ok(Json(project))
}
