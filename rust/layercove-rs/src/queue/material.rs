use super::source::Slice;
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn fresh(status: &Value) -> bool {
    status["connected"] == true
        && status["telemetry_stale"] != true
        && status["reconciling_after_restore"] != true
}

fn int(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| text(v).parse().ok())
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| text(v).parse().ok())
        .filter(|n| n.is_finite())
}
fn diameter(v: &Value) -> Option<f64> {
    number(v).filter(|n| *n > 0.0)
}
fn canonical(s: &str) -> String {
    match s.to_uppercase().as_str() {
        "PA12-CF" | "PAHT-CF" => "PA-CF".into(),
        s => s.into(),
    }
}
fn matches_material(a: &Value, b: &Value) -> bool {
    canonical(text(a)) == canonical(text(b))
}
fn color(v: &Value) -> String {
    text(v)
        .trim_start_matches('#')
        .chars()
        .take(6)
        .collect::<String>()
        .to_ascii_uppercase()
}
fn same_color(a: &Value, b: &Value) -> bool {
    let (a, b) = (color(a), color(b));
    if a.len() != 6 || b.len() != 6 {
        return false;
    }
    let (Ok(a), Ok(b)) = (hex::decode(a), hex::decode(b)) else {
        return false;
    };
    a.iter()
        .zip(b)
        .map(|(x, y)| i32::from(x.abs_diff(y)).pow(2))
        .sum::<i32>()
        <= 40 * 40
}

fn trays(status: &Value) -> BTreeMap<i64, &Value> {
    let mut result = BTreeMap::new();
    if fresh(status) {
        for unit in array(&status["ams"]) {
            let Some(ams) = int(&unit["id"]).filter(|n| (0..254).contains(n)) else {
                continue;
            };
            for tray in array(&unit["tray"]) {
                let Some(slot) = int(&tray["id"]).filter(|n| (0..4).contains(n)) else {
                    continue;
                };
                if !matches!(int(&tray["state"]), Some(9 | 10)) {
                    result.insert(if ams >= 128 { ams } else { ams * 4 + slot }, tray);
                }
            }
        }
        for tray in array(&status["vt_tray"]) {
            result.insert(int(&tray["id"]).unwrap_or(254), tray);
        }
    }
    result
}
fn idx(row: &Value) -> Option<usize> {
    row["slot_id"]
        .as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| (1..=256).contains(n))
        .map(|n| n - 1)
}

pub(super) fn score(item: &Value, printer: &Value, status: &Value) -> Result<usize, String> {
    if printer["provider"] == "moonraker" {
        return Ok(0);
    }
    let loaded = trays(status);
    let model_job = item["printer_id"].is_null();
    if model_job {
        for required in array(&item["required_filament_types"]) {
            if !loaded
                .values()
                .any(|t| matches_material(required, &t["tray_type"]))
            {
                return Err(format!("Waiting for filament: {}", text(required)));
            }
        }
    }
    let mut preferred = 0;
    let mut hits = 0;
    for o in array(&item["filament_overrides"]) {
        let matching = loaded.iter().any(|(global, t)| {
            let selected = idx(o)
                .and_then(|n| array(&item["ams_mapping"]).get(n))
                .and_then(int);
            selected.is_none_or(|id| id == *global)
                && matches_material(&o["type"], &t["tray_type"])
                && same_color(&o["color"], &t["tray_color"])
        });
        if o["force_color_match"] == true {
            if !matching {
                return Err(format!(
                    "No matching material/color. Waiting on {} ({})",
                    text(&o["type"]),
                    text(&o["color"])
                ));
            }
        } else {
            preferred += 1;
            hits += usize::from(matching);
        }
    }
    if model_job && preferred > 0 && hits == 0 {
        return Err("Waiting for filament: no matching color".into());
    }
    Ok(hits)
}

pub(super) fn map_slots(
    item: &mut Value,
    status: &Value,
    slice: &Slice,
    stock: &Stock,
    prefer_lowest: bool,
) {
    if !item["ams_mapping"].is_null() || item["use_ams"] == false {
        return;
    }
    let loaded = trays(status);
    let mut mapped = vec![];
    let mut used = BTreeSet::new();
    let mut requirements = slice.filaments.clone();
    for o in array(&item["filament_overrides"]) {
        if let Some(req) = requirements
            .iter_mut()
            .find(|f| f["slot_id"] == o["slot_id"])
        {
            *req = o.clone();
        } else {
            requirements.push(o.clone());
        }
    }
    for req in requirements {
        let Some(i) = idx(&req) else { continue };
        let candidate = loaded
            .iter()
            .filter(|(global, t)| {
                let target = req["nozzle_id"].as_i64();
                let extruder = int(&status["ams_extruder_map"][slot(**global).0.to_string()]);
                matches_material(&req["type"], &t["tray_type"])
                    && (target.is_none() || extruder.is_none() || target == extruder)
                    && (req["force_color_match"] != true
                        || same_color(&req["color"], &t["tray_color"]))
            })
            .min_by_key(|(global, t)| {
                let low = if prefer_lowest && status["ams_filament_backup"] != false {
                    stock
                        .get(&slot(**global))
                        .map(|s| s.remaining)
                        .or_else(|| number(&t["remain"]).filter(|n| *n > 0.0))
                        .unwrap_or(f64::INFINITY)
                        .to_bits()
                } else {
                    0
                };
                (
                    used.contains(*global),
                    !text(&req["tray_info_idx"]).is_empty()
                        && req["tray_info_idx"] != t["tray_info_idx"],
                    !same_color(&req["color"], &t["tray_color"]),
                    **global >= 254,
                    low,
                )
            });
        if let Some((&global, _)) = candidate {
            used.insert(global);
            mapped.resize(mapped.len().max(i + 1), -1);
            mapped[i] = global;
        }
    }
    if !mapped.is_empty() {
        item["ams_mapping"] = json!(mapped);
    }
}

// Keep persisted confirmation keys compatible with Python's sorted json.dumps.
fn fingerprint(v: &Value) -> String {
    match v {
        Value::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(fingerprint)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(map) => {
            let sorted: BTreeMap<_, _> = map.iter().collect();
            format!(
                "{{{}}}",
                sorted
                    .iter()
                    .map(|(k, v)| format!("{}: {}", fingerprint(&json!(k)), fingerprint(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
        Value::String(_) => v
            .to_string()
            .encode_utf16()
            .map(|c| {
                if c > 126 {
                    format!("\\u{c:04x}")
                } else {
                    char::from(u8::try_from(c).unwrap_or_default()).to_string()
                }
            })
            .collect(),
        _ => v.to_string(),
    }
}

pub(super) async fn check(
    item: &Value,
    printer: &Value,
    status: &Value,
    src: &Value,
    slice: &Slice,
) -> ApiResult<Value> {
    let supports = printer["provider"] == "bambu";
    let use_ams = item["use_ams"] != false;
    let external = !supports || !use_ams || array(&status["ams"]).is_empty();
    let mapping = array(&item["ams_mapping"]);
    let mut blocking = Vec::<String>::new();
    let mut advisories = Vec::<&str>::new();
    if slice.path.is_none() || slice.missing_plate {
        let msg = if slice.missing_plate {
            "Selected plate is unavailable."
        } else {
            "Source file is unavailable."
        };
        return Ok(
            json!({"external_spool":external,"filaments":[],"blocking":[msg],"advisories":[],"confirmation_key":null,"supports_ams":supports,"material_unknown":true}),
        );
    }
    let mut filaments = slice.filaments.clone();
    for f in &mut filaments {
        if let Some(g) = number(&f["used_grams"]) {
            f["used_grams"] = json!((g * 10.0).round_ties_even() / 10.0);
        }
    }
    if filaments.is_empty()
        && let Some(kind) = src["filament_type"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.contains(','))
    {
        filaments.push(json!({"slot_id":1,"type":kind}));
    }
    let mut unknown = filaments.is_empty() || filaments.iter().any(|f| text(&f["type"]).is_empty());
    if unknown {
        advisories
            .push("The file's required material is unknown. Check the file and loaded filament.");
    }
    let loaded = trays(status);
    for f in &filaments {
        let Some(i) = idx(f) else { continue };
        let required = text(&f["type"]);
        let selected = mapping
            .get(i)
            .and_then(int)
            .filter(|n| !external || *n != -1);
        let tray = if !supports {
            None
        } else if !use_ams && selected.is_some_and(|n| n < 254) {
            blocking.push(
                "AMS slots cannot be selected when AMS use is disabled. Select the external spool."
                    .into(),
            );
            continue;
        } else if let Some(n) = selected {
            if n < 0 || (n < 254 && fresh(status) && !loaded.contains_key(&n)) {
                blocking.push(format!(
                    "Choose a loaded filament slot for filament {}.",
                    i + 1
                ));
                continue;
            }
            loaded.get(&n).copied()
        } else if external {
            let mut candidates = loaded
                .range(254..)
                .filter_map(|(_, t)| (!text(&t["tray_type"]).is_empty()).then_some(*t));
            candidates.next().filter(|_| candidates.next().is_none())
        } else {
            let candidate = loaded
                .range(..254)
                .find_map(|(_, t)| matches_material(&f["type"], &t["tray_type"]).then_some(*t));
            if !required.is_empty() && fresh(status) && candidate.is_none() {
                blocking.push(format!("No loaded AMS slot matches required {required}."));
            }
            candidate
        };
        let actual = tray.map(|t| text(&t["tray_type"])).unwrap_or_default();
        if actual.is_empty() {
            unknown = true;
            advisories.push(
                "Loaded material is not reported. Check the loaded filament before printing.",
            );
        } else if !required.is_empty() && canonical(required) != canonical(actual) {
            blocking.push(format!(
                "Filament {} requires {required}, but the selected slot reports {actual}.",
                i + 1
            ));
        }
    }
    let nozzle = &source::metadata(src)["nozzle_diameter"];
    if nozzle.is_null() {
        advisories.push("The file's nozzle size is unknown. Check the file and installed nozzle.");
    } else {
        let rack = array(&item["nozzle_mapping"]);
        let mut tools = BTreeSet::<Option<i64>>::new();
        if !rack.is_empty() {
            if filaments.is_empty() {
                tools.extend(rack.iter().filter_map(int).filter(|i| *i >= 0).map(Some));
            } else {
                tools.extend(
                    filaments
                        .iter()
                        .map(|f| idx(f).and_then(|i| rack.get(i)).and_then(int)),
                );
            }
            if tools.is_empty() {
                tools.insert(None);
            }
        } else {
            tools.extend(
                filaments
                    .iter()
                    .map(|f| Some(int(&f["nozzle_id"]).unwrap_or_default())),
            );
            if tools.is_empty() {
                tools.insert(Some(0));
            }
        }
        for tool in tools {
            let resolved = tool
                .filter(|t| *t >= 0 && fresh(status))
                .and_then(|tool| {
                    if !rack.is_empty() {
                        array(&status["nozzle_rack"])
                            .iter()
                            .find(|slot| int(&slot["id"]) == Some(tool))
                    } else {
                        array(&status["nozzles"])
                            .iter()
                            .enumerate()
                            .find_map(|(i, n)| {
                                ((n["status"].is_null() || n["status"] == "confirmed")
                                    && int(&n["tool_index"]).or_else(|| i64::try_from(i).ok())
                                        == Some(tool))
                                .then_some(n)
                            })
                    }
                })
                .and_then(|n| diameter(&n["diameter"]).or_else(|| diameter(&n["nozzle_diameter"])));
            match (diameter(nozzle), resolved) {
                (Some(a), Some(b)) if a != b => blocking.push(format!(
                    "The file requires a {a} mm nozzle; the printer reports {b} mm."
                )),
                (Some(_), Some(_)) => (),
                _ => advisories
                    .push("Nozzle size is not verified. Check the file and installed nozzle."),
            }
        }
    }
    let mut seen = BTreeSet::new();
    advisories.retain(|s| seen.insert(*s));
    let key = if !advisories.is_empty() && blocking.is_empty() {
        let data = json!({"file":slice.digest().await?,"printer":printer["id"],"provider":printer["provider"],"supports_ams":supports,"plate":item["plate_id"],"ams_mapping":item["ams_mapping"],"use_ams":use_ams,"nozzle_mapping":item["nozzle_mapping"],"filaments":filaments,"nozzle":nozzle,"advisories":advisories});
        Some(hex::encode(Sha256::digest(fingerprint(&data).as_bytes())))
    } else {
        None
    };
    let external = external || mapping.iter().filter_map(int).any(|n| n >= 254);
    Ok(
        json!({"external_spool":external,"filaments":filaments,"blocking":blocking,"advisories":advisories,"confirmation_key":key,"supports_ams":supports,"material_unknown":unknown}),
    )
}

type Slot = (i64, i64);
fn slot(id: i64) -> Slot {
    match id {
        254..=i64::MAX => (255, id - 254),
        128..=253 => (id, 0),
        _ => (id / 4, id % 4),
    }
}
pub(super) struct Spool {
    remaining: f64,
    identity: String,
    extruder: i64,
}
pub(super) type Stock = BTreeMap<Slot, Spool>;

pub(super) async fn enabled(app: &App, key: &str) -> ApiResult<bool> {
    Ok(app
        .db
        .setting(key)
        .await?
        .is_some_and(|s| s.eq_ignore_ascii_case("true") || s == "1"))
}

pub(super) async fn stock(app: &App, pid: i64, status: &Value) -> ApiResult<Stock> {
    let remote = enabled(app, "spoolman_enabled").await?;
    let table = if remote {
        "spoolman_slot_assignments"
    } else {
        "spool_assignment"
    };
    let assignments = app.db.find(table, json!({"printer_id":pid})).await?;
    let mut stock = BTreeMap::new();
    for row in assignments {
        let (Some(ams), Some(tray)) = (int(&row["ams_id"]), int(&row["tray_id"])) else {
            continue;
        };
        let extruder = int(&status["ams_extruder_map"][ams.to_string()]).unwrap_or_default();
        let (remaining, identity) = if remote {
            let Some(spool_id) = int(&row["spoolman_spool_id"]) else {
                continue;
            };
            let Ok(s) = crate::spools::get_spool(app, spool_id).await else {
                continue;
            };
            let f = &s["filament"];
            let Some(remaining) = number(&s["remaining_weight"])
                .filter(|n| *n >= 0.0)
                .or_else(|| Some((number(&f["weight"])? - number(&s["used_weight"])?).max(0.0)))
            else {
                continue;
            };
            let tint = if s["color_hex"].is_string() {
                &s["color_hex"]
            } else {
                &f["color_hex"]
            };
            let key = if f["id"].is_null() {
                format!("spool:{spool_id}")
            } else {
                format!("filament:{}:{}", f["id"], color(tint))
            };
            (remaining, key)
        } else {
            let Some(spool_id) = int(&row["spool_id"]) else {
                continue;
            };
            let s = app.db.get("spool", spool_id).await?;
            let Some(weight) = diameter(&s["label_weight"]) else {
                continue;
            };
            let preset = text(&s["slicer_filament"]).trim();
            let key = if preset.is_empty() {
                format!("spool:{spool_id}")
            } else {
                format!("preset:{preset}:{}", color(&s["rgba"]))
            };
            (
                (weight - number(&s["weight_used"]).unwrap_or_default()).max(0.0),
                key,
            )
        };
        stock.insert(
            (ams, tray),
            Spool {
                remaining,
                identity,
                extruder,
            },
        );
    }
    Ok(stock)
}

pub(super) fn deficits(item: &Value, slice: &Slice, status: &Value, stock: &Stock) -> Vec<Value> {
    let mapping = array(&item["ams_mapping"]);
    let backup = status["ams_filament_backup"] == true;
    let loaded = trays(status);
    let mut demands = Vec::new();
    for req in &slice.filaments {
        let Some(global) = idx(req)
            .and_then(|i| mapping.get(i))
            .and_then(int)
            .filter(|n| *n >= 0)
        else {
            continue;
        };
        let Some(grams) = number(&req["used_grams"]).filter(|n| *n > 0.0) else {
            continue;
        };
        let key = slot(global);
        if let Some(spool) = stock.get(&key) {
            demands.push((key, spool, req, grams));
        }
    }
    let mut result = Vec::new();
    for &(key, spool, req, grams) in &demands {
        let same_pool = |slot: Slot, other: &Spool| {
            key == slot
                || (backup
                    && slot.0 != 255
                    && key.0 != 255
                    && other.identity == spool.identity
                    && other.extruder == spool.extruder)
        };
        let required: f64 = demands
            .iter()
            .filter(|(k, s, _, _)| same_pool(*k, s))
            .map(|(_, _, _, g)| g)
            .sum();
        let remaining: f64 = stock
            .iter()
            .filter(|(k, s)| {
                same_pool(**k, s) && (**k == key || loaded.keys().any(|id| slot(*id) == **k))
            })
            .map(|(_, s)| s.remaining)
            .sum();
        if remaining < required {
            result.push(json!({"slot_id":req["slot_id"],"ams_id":key.0,"tray_id":key.1,"filament_type":req["type"],"required_grams":grams,"remaining_grams":spool.remaining}));
        }
    }
    result
}
