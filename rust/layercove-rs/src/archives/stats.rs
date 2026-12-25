use super::*;
use chrono::Timelike;

struct Events {
    runs: Vec<Value>,
    estimates: HashMap<i64, Value>,
}
impl Events {
    async fn load(app: &App, actor: &Actor, f: &Filters, own_scope: bool) -> ApiResult<Self> {
        if own_scope {
            reader(actor)?;
        } else {
            actor.require("stats:read")?;
        }
        if f.created_by_id.is_some() {
            actor.require("stats:filter_by_user")?;
        }
        let user = if own_scope && !actor.has("archives:read_all") {
            Some(actor.user_id.ok_or_else(absent)?)
        } else {
            f.created_by_id
        };
        let mut filter = json!({});
        if let Some(i) = user {
            filter["created_by_id"] = json!((i != -1).then_some(i));
        }
        if let Some(p) = f.printer_id {
            actor.printer(p)?;
            filter["printer_id"] = json!(p);
        }
        let mut runs = app.db.find(RUNS, filter).await?;
        let mut estimates = HashMap::new();
        let mut by_project = json!({});
        if let Some(p) = f.project_id {
            by_project["project_id"] = json!(p);
        }
        let columns = ["id", "printer_id", "print_time_seconds"];
        for row in app.db.pick(ARCHIVES, &columns, by_project).await? {
            if scoped(actor, &row) {
                estimates.insert(id(&row)?, row["print_time_seconds"].clone());
            }
        }
        runs.retain(|r| {
            scoped(actor, r)
                && (f.project_id.is_none()
                    || r["archive_id"]
                        .as_i64()
                        .is_some_and(|i| estimates.contains_key(&i)))
        });
        Ok(Self { runs, estimates })
    }
    fn estimate(&self, r: &Value) -> Option<&Value> {
        r["archive_id"]
            .as_i64()
            .and_then(|i| self.estimates.get(&i))
    }
}
fn duration(r: &Value) -> Option<i64> {
    r["duration_seconds"]
        .as_i64()
        .filter(|n| *n > 0)
        .or_else(|| elapsed(r))
}
pub(super) async fn slim(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
) -> Data {
    let range = f.range()?;
    let limit = f.limit.unwrap_or(10000);
    if limit > 50000 {
        return Err(ApiError::invalid("limit must be at most 50000"));
    }
    let mut events = Events::load(&app, &actor, &f, true).await?;
    newest(&mut events.runs, "created_at");
    let rows = events
        .runs
        .iter()
        .filter(|r| range.contains(r))
        .skip(f.offset)
        .take(limit)
        .map(|r| {
            let mut data = fields(
                r,
                &[
                    "printer_id",
                    "print_name",
                    "filament_used_grams",
                    "filament_type",
                    "filament_color",
                    "status",
                    "started_at",
                    "completed_at",
                    "cost",
                    "created_at",
                ],
            );
            data["actual_time_seconds"] = json!(duration(r));
            data["print_time_seconds"] = json!(events.estimate(r));
            data["quantity"] = json!(1);
            data
        })
        .collect();
    Ok(Json(Value::Array(rows)))
}

#[derive(Default)]
struct Counts {
    total: usize,
    success: usize,
    failed: usize,
    cancelled: usize,
}
impl Counts {
    fn add(&mut self, run: &Value) {
        self.total += 1;
        match string(run, "status") {
            "completed" => self.success += 1,
            "failed" => self.failed += 1,
            "stopped" | "cancelled" | "aborted" | "skipped" => self.cancelled += 1,
            _ => (),
        }
    }
    fn rate(&self) -> f64 {
        rounded(
            100. * self.failed as f64 / (self.success + self.failed).max(1) as f64,
            10.,
        )
    }
}
#[derive(Default)]
struct Average {
    count: usize,
    sum: f64,
}
impl Average {
    fn add(&mut self, n: f64) {
        self.count += 1;
        self.sum += n;
    }
    fn value(&self) -> Option<f64> {
        (self.count > 0).then(|| rounded(self.sum / self.count as f64, 10.))
    }
}

async fn plug_energy(
    app: &App,
    actor: &Actor,
    range: Range,
    printer: Option<i64>,
) -> ApiResult<(f64, bool)> {
    let mut history = HashMap::<i64, Vec<(DateTime<Utc>, f64)>>::new();
    let filter = printer.map_or_else(|| json!({}), |id| json!({"printer_id":id}));
    let mut tx = app.db.read().await?;
    let mut plugs = tx.select("smart_plugs", &filter)?;
    if let Some(ids) = &actor.printer_ids {
        plugs.in_ids("printer_id", ids)?;
    }
    let ids = plugs
        .rows(&mut tx)
        .await?
        .iter()
        .map(id)
        .collect::<ApiResult<Vec<_>>>()?;
    let mut snapshots = tx.select("smart_plug_energy_snapshots", &json!({}))?;
    snapshots.in_ids("plug_id", &ids)?;
    for row in snapshots.rows(&mut tx).await? {
        if let (Some(i), Some(at), Some(kwh)) = (
            row["plug_id"].as_i64(),
            timestamp(string(&row, "recorded_at")),
            row["lifetime_kwh"].as_f64(),
        ) {
            history.entry(i).or_default().push((at, kwh));
        }
    }
    let mut sum = 0.;
    let mut warming = false;
    for plug_id in ids {
        let Some(samples) = history.get_mut(&plug_id) else {
            warming = true;
            continue;
        };
        samples.sort_by_key(|s| s.0);
        let endpoint = samples
            .iter()
            .rev()
            .find(|(dt, _)| range.to.is_none_or(|t| *dt <= t));
        let baseline = if range.from.is_none() && range.to.is_none() {
            0.
        } else {
            range
                .from
                .and_then(|t| samples.iter().rev().find(|(dt, _)| *dt <= t))
                .unwrap_or_else(|| {
                    warming = true;
                    &samples[0]
                })
                .1
        };
        if let Some((_, end)) = endpoint {
            sum += (end - baseline).max(0.);
        }
    }
    Ok((sum, warming))
}

pub(super) async fn totals(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
) -> Data {
    let range = f.range()?;
    let events = Events::load(&app, &actor, &f, false).await?;
    let mut counts = Counts::default();
    let mut by_filament = BTreeMap::new();
    let mut by_printer = BTreeMap::new();
    let mut accuracy = Average::default();
    let mut per_printer = BTreeMap::<String, Average>::new();
    let (mut seconds, mut grams, mut cost, mut energy, mut energy_cost) = (0., 0., 0., 0., 0.);
    for r in events.runs.iter().filter(|r| range.contains(r)) {
        counts.add(r);
        let pid = r["printer_id"].as_i64().map(|n| n.to_string());
        *by_printer
            .entry(pid.clone().unwrap_or_else(|| "None".into()))
            .or_insert(0usize) += 1;
        for t in split(string(r, "filament_type")) {
            *by_filament.entry(t).or_insert(0usize) += 1;
        }
        grams += number(r, "filament_used_grams");
        cost += number(r, "cost");
        energy += number(r, "energy_kwh");
        energy_cost += number(r, "energy_cost");
        if let Some(d) = duration(r) {
            seconds += d as f64;
            if r["status"] == "completed"
                && let Some(est) = events.estimate(r).and_then(Value::as_f64)
            {
                let pct = 100. * est / d as f64;
                if (50.0..=200.0).contains(&pct) {
                    accuracy.add(pct);
                    per_printer
                        .entry(pid.unwrap_or_else(|| "unknown".into()))
                        .or_default()
                        .add(pct);
                }
            }
        }
    }
    let mut warming = false;
    // Lifetime meters cannot attribute consumption to projects or users.
    if f.project_id.is_none()
        && f.created_by_id.is_none()
        && app
            .db
            .setting("energy_tracking_mode")
            .await?
            .as_deref()
            .unwrap_or("total")
            == "total"
    {
        (energy, warming) = plug_energy(&app, &actor, range, f.printer_id).await?;
        energy_cost = energy
            * app
                .db
                .setting("energy_cost_per_kwh")
                .await?
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.15);
    }
    let averages = per_printer
        .into_iter()
        .map(|(k, avg)| (k, avg.value()))
        .collect::<BTreeMap<_, _>>();
    Ok(Json(json!({
        "total_prints":counts.total,
        "successful_prints":counts.success,
        "failed_prints":counts.failed,
        "cancelled_prints":counts.cancelled,
        "total_print_time_hours":rounded(seconds/3600.,10.),
        "total_filament_grams":rounded(grams,10.),
        "total_cost":rounded(cost,100.),
        "prints_by_filament_type":by_filament,
        "prints_by_printer":by_printer,
        "average_time_accuracy":accuracy.value(),
        "time_accuracy_by_printer":(!averages.is_empty()).then_some(averages),
        "total_energy_kwh":rounded(energy,1000.),
        "total_energy_cost":rounded(energy_cost,1000.),
        "energy_data_warming_up":warming
    })))
}
pub(super) async fn failures(
    Extension(app): Extension<App>,
    Extension(actor): Extension<Actor>,
    Query(f): Query<Filters>,
) -> Data {
    Ok(Json(analysis(&app, &actor, &f, true).await?))
}
pub(super) async fn analysis(
    app: &App,
    actor: &Actor,
    f: &Filters,
    own_scope: bool,
) -> ApiResult<Value> {
    let mut range = f.range()?;
    let now = Utc::now();
    let dates = range.from.is_some() || range.to.is_some();
    let period = if dates {
        Some(
            (range.to.unwrap_or(now) - range.from.unwrap_or(now - TimeDelta::days(365)))
                .num_days()
                .max(1),
        )
    } else if f.all_time {
        None
    } else {
        let d = f.days.unwrap_or(30);
        if !(1..=36500).contains(&d) {
            return Err(ApiError::invalid("Invalid period"));
        }
        range.from = Some(now - TimeDelta::days(d));
        Some(d)
    };
    let mut events = Events::load(app, actor, f, own_scope).await?;
    newest(&mut events.runs, "created_at");
    let printers = names(
        app,
        "printers",
        "name",
        events
            .runs
            .iter()
            .filter_map(|r| r["printer_id"].as_i64())
            .collect(),
    )
    .await?;
    let mut counts = Counts::default();
    let mut reasons = BTreeMap::new();
    let mut filament = BTreeMap::new();
    let mut by_printer = BTreeMap::new();
    let mut hours = (0..24).map(|i| (i, 0usize)).collect::<BTreeMap<_, _>>();
    let mut recent = vec![];
    let mut weeks = BTreeMap::<i64, Counts>::new();
    let fixed = dates || f.all_time;
    let days = period.unwrap_or_default();
    let times = events
        .runs
        .iter()
        .filter(|r| range.contains(r))
        .filter_map(|r| timestamp(string(r, "created_at")));
    let first = range
        .from
        .or_else(|| times.clone().min())
        .unwrap_or(now)
        .date_naive();
    let last = range.to.or_else(|| times.max()).unwrap_or(now).date_naive();
    let n = if fixed {
        if (range.from.is_none() || range.to.is_none())
            && !events.runs.iter().any(|r| range.contains(r))
        {
            0
        } else {
            (last - first).num_days().div_euclid(7) + 1
        }
    } else {
        (days / 7).max(1)
    };
    if n > 10000 {
        return Err(ApiError::invalid("Date range too long"));
    }
    let start = if fixed {
        first.and_time(chrono::NaiveTime::MIN).and_utc()
    } else {
        now - TimeDelta::weeks(n)
    };
    for run in &events.runs {
        if let Some(dt) = timestamp(string(run, "created_at"))
            && dt >= start
            && (!fixed || range.contains(run))
        {
            let bucket = (dt - start).num_days() / 7;
            if bucket < n {
                weeks.entry(bucket).or_default().add(run);
            }
        }
        if !range.contains(run) {
            continue;
        }
        counts.add(run);
        if run["status"] != "failed" {
            continue;
        }
        let label = |key: &str| {
            run[key]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("Unknown")
        };
        *reasons.entry(label("failure_reason")).or_insert(0usize) += 1;
        *filament.entry(label("filament_type")).or_insert(0usize) += 1;
        if let Some(pid) = run["printer_id"].as_i64() {
            let name = printers
                .get(&pid)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("Printer {pid}"));
            *by_printer.entry(name).or_insert(0usize) += 1;
        }
        if let Some(dt) = timestamp(string(run, "started_at")) {
            *hours.entry(dt.hour()).or_default() += 1;
        }
        if recent.len() < 10 {
            let mut item = fields(
                run,
                &[
                    "print_name",
                    "failure_reason",
                    "filament_type",
                    "printer_id",
                    "created_at",
                ],
            );
            item["id"] = run["archive_id"].clone();
            recent.push(item);
        }
    }
    let trend = (0..n)
        .map(|i| {
            let week = weeks.remove(&i).unwrap_or_default();
            json!({
                "week_start": (start + TimeDelta::weeks(i)).date_naive(),
                "total_prints": week.total,
                "failed_prints": week.failed,
                "failure_rate": week.rate()
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "period_days":period,
        "total_prints":counts.total,
        "outcome_prints":counts.failed+counts.success,
        "failed_prints":counts.failed,
        "failure_rate":counts.rate(),
        "failures_by_reason":reasons,
        "failures_by_filament":filament,
        "failures_by_printer":by_printer,
        "failures_by_hour":hours,
        "recent_failures":recent,
        "trend":trend
    }))
}
