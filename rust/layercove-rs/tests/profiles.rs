use layercove_rs::testing::Server;
use reqwest::{
    Method,
    multipart::{Form, Part},
};
use serde_json::{Value, json};

async fn request(s: &Server, method: Method, path: &str, payload: Value, status: u16) -> Value {
    let mut req = s.client.request(method, s.url(&format!("/api/v1{path}")));
    if !payload.is_null() {
        req = req.json(&payload);
    }
    let res = req.send().await.unwrap();
    let actual = res.status();
    let text = res.text().await.unwrap();
    assert_eq!(actual.as_u16(), status, "{path} {text}");
    if status == 204 {
        assert!(text.is_empty());
        return Value::Null;
    }
    serde_json::from_str(&text).unwrap()
}

async fn get(s: &Server, path: &str) -> Value {
    request(s, Method::GET, path, Value::Null, 200).await
}
async fn create(s: &Server, name: &str, kind: &str, data: Value) -> Value {
    request(
        s,
        Method::POST,
        "/local-presets",
        json!({"name":name,"preset_type":kind,"setting":data}),
        200,
    )
    .await
}
async fn printer(s: &Server) -> Value {
    s.app
        .db
        .insert(
            "printers",
            json!({"name":"Workshop","model":"P1S","provider":"bambu","is_active":true}),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn local_changes_preserve_revisions_and_referenced_deletes_are_atomic() {
    let s = Server::start().await;
    let p = create(&s, "Fine", "process", json!({"layer_height":"0.16"})).await;
    let path = format!("/local-presets/{}", p["id"]);
    assert!(p.get("setting").is_none());
    let catalog = get(&s, "/slicer/catalog/profiles").await;
    assert_eq!(catalog.as_array().unwrap().len(), 1);
    let pid = &catalog[0]["profile_id"];
    let original = &catalog[0]["revision_id"];
    let url = format!("/slicer/catalog/profiles/{pid}");
    let update = json!({"setting":{"layer_height":"0.12"}});
    for _ in 0..2 {
        request(&s, Method::PUT, &path, update.clone(), 200).await;
    }
    let history = get(&s, &format!("{url}/revisions")).await;
    assert_eq!(history.as_array().unwrap().len(), 2);
    assert_eq!(history[1]["active"], true);
    request(
        &s,
        Method::POST,
        &format!("{url}/rollback"),
        json!({"revision_id":original}),
        200,
    )
    .await;
    create(&s, "Draft", "process", json!({})).await;
    let h = get(&s, &format!("{url}/revisions")).await;
    assert_eq!(h[0]["activations"][1]["action"], "rollback");
    assert_eq!(
        get(&s, &format!("/slicer/catalog/revisions/{original}")).await["content"]["layer_height"],
        "0.16"
    );
    let m = request(
        &s,
        Method::POST,
        "/slicer/catalog/mappings",
        json!({"profile_id":pid,"printer_id":printer(&s).await["id"]}),
        201,
    )
    .await;
    let err = request(&s, Method::DELETE, &path, Value::Null, 409).await;
    assert_eq!(err["detail"]["code"], "profile_replacement_required");
    assert_eq!(err["detail"]["mapping_ids"], json!([m["id"]]));
    assert_eq!(get(&s, &path).await["setting"], update["setting"]);
    request(
        &s,
        Method::DELETE,
        &format!("/slicer/catalog/mappings/{}", m["id"]),
        Value::Null,
        204,
    )
    .await;
    request(&s, Method::DELETE, &path, Value::Null, 200).await;
    let listed = get(&s, "/slicer/catalog/profiles?search=fiNe&limit=1").await;
    assert_eq!(listed[0]["tombstoned"], true);
}

#[tokio::test]
async fn import_metadata_duplicates_and_credentials() {
    let s = Server::start().await;
    let data = json!({"name":"Example PLA","filament_type":["PLA"],"default_filament_colour":["#abcdef"],"nozzle_temperature":["215","220"],"compatible_printers":["Mini"]});
    for count in [1, 0] {
        let resp = s
            .client
            .post(s.url("/api/v1/local-presets/import"))
            .multipart(Form::new().part(
                "file",
                Part::text(data.to_string()).file_name("sample.json"),
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);
        let r = resp.json::<Value>().await.unwrap();
        assert_eq!(
            r,
            json!({"success":true,"imported":count,"skipped":1-count,"errors":[]})
        );
    }
    let grouped = get(&s, "/local-presets/").await;
    let p = &grouped["filament"][0];
    assert_eq!(p["filament_vendor"], "Example");
    assert_eq!(p["nozzle_temp_max"], 220);
    s.app
        .db
        .set_setting("preferred_slicer", "disabled")
        .await
        .unwrap();
    let slots = get(&s, "/slicer/presets").await;
    assert_eq!(
        slots["local"]["filament"][0]["compatible_printers"],
        json!(["Mini"])
    );
    assert_eq!(slots["cloud_status"], "not_authenticated");
    let rejected=request(&s,Method::POST,"/local-presets",json!({"name":"reject","preset_type":"printer","setting":{"nested":[{"access_token":"sensitive-value"}]}}),422).await;
    assert!(!rejected.to_string().contains("sensitive-value"));
    assert!(
        get(&s, "/local-presets").await["printer"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn binding_compatibility_and_retirement() {
    let s = Server::start().await;
    let printer = printer(&s).await;
    let id = &printer["id"];
    create(
        &s,
        "A printer",
        "printer",
        json!({"printer_model":"BBL P1S","nozzle_diameter":["0.4"]}),
    )
    .await;
    create(
        &s,
        "B process",
        "process",
        json!({"compatible_printers":["A  PRINTER"]}),
    )
    .await;
    create(
        &s,
        "C filament",
        "filament",
        json!({"filament_type":["PETG"]}),
    )
    .await;
    create(
        &s,
        "D incompatible",
        "process",
        json!({"compatible_printers":["Other"]}),
    )
    .await;
    let c = get(&s, "/slicer/catalog/profiles").await;
    let ids: Vec<_> = c
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["profile_id"])
        .collect();
    assert_eq!(ids.len(), 4);
    let prefix = format!("/slicer/catalog/printers/{id}");
    assert_eq!(
        get(&s, &format!("{prefix}/suggestion")).await["suggested_profile_ids"],
        json!([ids[0]])
    );
    let b=request(&s,Method::POST,"/slicer/catalog/bindings",json!({"printer_id":id,"profile_id":ids[0],"default_process_profile_id":ids[1],"expected_nozzle_diameter":0.4}),201).await;
    let bid = &b["id"];
    assert_eq!(
        get(&s, &format!("/slicer/catalog/preferences/{bid}")).await,
        json!([])
    );
    request(
        &s,
        Method::DELETE,
        &format!("/slicer/catalog/preferences/{bid}"),
        Value::Null,
        404,
    )
    .await;
    let path = format!("{prefix}/classification?binding_id={bid}");
    let groups = get(&s, &path).await;
    assert_eq!(groups["selected_printer"][0]["profile_id"], *ids[1]);
    assert_eq!(groups["unclassified"][0]["profile_id"], *ids[2]);
    assert_eq!(groups["incompatible"][0]["profile_id"], *ids[3]);
    request(
        &s,
        Method::POST,
        "/slicer/catalog/mappings",
        json!({"printer_id":id,"profile_id":ids[3]}),
        422,
    )
    .await;
    request(
        &s,
        Method::POST,
        "/slicer/catalog/mappings",
        json!({"printer_id":id,"profile_id":ids[2]}),
        201,
    )
    .await;
    let g = get(&s, &path).await;
    assert_eq!(
        g["selected_printer"][1]["classification"]["reason_codes"],
        json!(["administrator_mapping", "offline_unknown"])
    );
    let e = request(
        &s,
        Method::POST,
        "/slicer/catalog/evaluations",
        json!({"binding_id":bid,"profile_id":ids[3]}),
        200,
    )
    .await;
    assert_eq!(e["dispatch_eligible"], true);
    assert_eq!(e["differs"], true);
    let retire = format!("/slicer/catalog/profiles/{}/retire", ids[1]);
    request(
        &s,
        Method::POST,
        &retire,
        json!({"replacement_profile_id":ids[3]}),
        422,
    )
    .await;
    let r = request(
        &s,
        Method::POST,
        &retire,
        json!({"disable_references":true}),
        200,
    )
    .await;
    assert_eq!(r["disabled_binding_ids"], json!([bid]));
    assert_eq!(
        get(&s, "/slicer/catalog/bindings").await[0]["is_active"],
        false
    );
}
#[tokio::test]
async fn bundled_catalog_review_and_historical_bed() {
    use axum::{Json, Router, routing::get as route_get};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let fake=Router::new().route("/profiles/bundled",route_get(||async {
 Json(json!({"printer":[
 {"name":"Bed","stable_id":"parent","content":{"name":"Bed","bed_shape":["0x0","250x0","250x250","0x250"],"printable_height":"215"}},
 {"name":"Custom","stable_id":"child","content":{"name":"Custom","inherits":"Bed","max_print_height":"180"}}
 ],"filament":[{"name":"Stock","stable_id":"stock","content":{"filament_type":["PLA"]}}]}))
 })).route("/slice/progress/abc",route_get(||async{Json(json!({"progress":42}))}));
    let server = tokio::spawn(async move { axum::serve(listener, fake).await.unwrap() });
    let s = Server::start().await;
    s.app
        .db
        .set_setting("bambu_studio_api_url", &base)
        .await
        .unwrap();
    assert_eq!(
        get(&s, "/slicer/preview-progress/abc").await,
        json!({"progress":42})
    );
    let path = "/slicer/catalog/standard/sync";
    let batch = request(&s, Method::POST, path, Value::Null, 200).await;
    assert_eq!(batch["revision_ids"].as_array().unwrap().len(), 3);
    let same = request(&s, Method::POST, path, Value::Null, 200).await;
    assert!(same["review_batch_id"].is_null());
    assert_eq!(same["cursor"], batch["cursor"]);
    assert_eq!(get(&s, "/slicer/catalog/profiles").await, json!([]));
    let profiles = get(&s, "/slicer/catalog/profiles?include_inactive=true").await;
    let parent = &profiles[0];
    let child = &profiles[1];
    assert_eq!(child["display_name"], "Custom");
    let rev = get(
        &s,
        &format!("/slicer/catalog/revisions/{}", child["revision_id"]),
    )
    .await;
    assert_eq!(rev["bed_parent_revision_id"], parent["revision_id"]);
    assert_eq!(rev["bed_content"]["max_print_height"], "180");
    assert!(rev["bed_content"].get("printable_height").is_none());
    assert_eq!(rev["content"]["inherits"], "Bed");
    let activate = format!("/slicer/catalog/profiles/{}/activate", child["profile_id"]);
    let payload = json!({"revision_id":child["revision_id"]});
    request(&s, Method::POST, &activate, payload.clone(), 422).await;
    let review = format!("/slicer/catalog/reviews/{}", batch["review_batch_id"]);
    request(
        &s,
        Method::POST,
        &review,
        json!({"approved":true,"revision_ids":[child["revision_id"]]}),
        200,
    )
    .await;
    request(&s, Method::POST, &review, json!({"approved":false}), 409).await;
    request(&s, Method::POST, &activate, payload, 200).await;
    assert_eq!(
        get(&s, "/slicer/catalog/profiles").await[0]["display_name"],
        "Custom"
    );
    let freeze = format!("/slicer/catalog/accounts/{}/freeze", batch["account_id"]);
    request(&s, Method::POST, &freeze, Value::Null, 200).await;
    request(&s, Method::POST, path, Value::Null, 409).await;
    assert_eq!(get(&s, "/slicer/catalog/profiles").await[0]["stale"], true);
    server.abort();
    let _ = server.await;
}

#[tokio::test]
async fn archive_inheritance_and_partial_import() {
    use std::io::{Cursor, Write};
    use zip::{ZipWriter, write::SimpleFileOptions};
    let s = Server::start().await;
    s.app.db.insert("orca_base_profiles",json!({"name":"Template","profile_type":"process","setting":"{\"layer_height\":\"0.2\",\"wall_loops\":\"3\"}"})).await.unwrap();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("bundle_structure.json", "{}"),
        (
            "process/child.json",
            r#"{"name":"Child","inherits":"Template","layer_height":"0.1"}"#,
        ),
        ("broken.json", "{"),
        ("machine/mini.json", r#"{"name":"Mini"}"#),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let body = Form::new().part("file", Part::bytes(bytes).file_name("profiles.bbscfg"));
    let response = s
        .client
        .post(s.url("/api/v1/local-presets/import"))
        .multipart(body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let result = response.json::<Value>().await.unwrap();
    assert_eq!(
        result,
        json!({"success":true,"imported":2,"skipped":0,"errors":["broken.json: Invalid JSON"]})
    );
    let rows = get(&s, "/local-presets").await;
    assert_eq!(rows["printer"][0]["name"], "Mini");
    let row = get(&s, &format!("/local-presets/{}", rows["process"][0]["id"])).await;
    assert_eq!(row["setting"]["wall_loops"], "3");
    assert_eq!(row["setting"]["layer_height"], "0.1");
}

#[tokio::test]
async fn selection_requires_acknowledgement_and_pins_exact_revisions() {
    use layercove_rs::{
        Actor,
        profiles::{resolve_preset, select_profiles},
    };
    let s = Server::start().await;
    let actor = Actor {
        user_id: None,
        username: None,
        api_key_id: None,
        printer_ids: None,
        auth_enabled: false,
        is_admin: false,
        permissions: Default::default(),
    };
    let id = printer(&s).await["id"].clone();
    let machine = create(&s, "A", "printer", json!({"nozzle_diameter":["0.4"]})).await;
    create(&s, "B", "process", json!({"compatible_printers":["A"]})).await;
    create(
        &s,
        "C",
        "filament",
        json!({"compatible_printers":["A"],"filament_type":["PLA"]}),
    )
    .await;
    let rows = get(&s, "/slicer/catalog/profiles").await;
    let binding=request(&s,Method::POST,"/slicer/catalog/bindings",json!({"printer_id":id,"profile_id":rows[0]["profile_id"],"expected_nozzle_diameter":0.4,"default_process_profile_id":rows[1]["profile_id"],"default_filament_profile_id":rows[2]["profile_id"]}),201).await;
    let mut req = json!({"catalog_binding_id":binding["id"],"catalog_printer_id":id,"catalog_process_profile_id":rows[1]["profile_id"],"catalog_filament_profile_ids":[rows[2]["profile_id"]],"force_validation":true});
    let err = select_profiles(&s.app, &actor, &req).await.unwrap_err();
    assert_eq!(err.status, 409);
    assert_eq!(err.into_detail()["code"], "slicer_acknowledgement_required");
    req["catalog_acknowledgement"] = json!({"confirmed":true});
    let data = select_profiles(&s.app, &actor, &req).await.unwrap();
    assert_eq!(data["provenance_state"], "resolved");
    assert_eq!(
        data["selection_evidence"]["profiles"]["printer"]["content_hash"],
        rows[0]["content_hash"]
    );
    assert_eq!(
        data["evaluation"]["selected_revision_ids"]["filaments"],
        json!([rows[2]["revision_id"]])
    );
    for snapshot in [
        json!({"connected":true,"nozzles":[{"tool_index":0,"diameter":0.4,"status":"confirmed"}]}),
        json!({"provider":"bambu","connected":true,"nozzles":[{"nozzle_type":"hardened_steel","nozzle_diameter":"0.4"}]}),
    ] {
        s.app
            .db
            .upsert(
                "printer_snapshots",
                json!({"printer_id":id}),
                json!({"status":snapshot}),
            )
            .await
            .unwrap();
        let state = get(&s, "/slicer/catalog/bindings").await;
        assert_eq!(state[0]["readiness"]["state"], "ready", "{state}");
    }
    request(
        &s,
        Method::PUT,
        &format!("/slicer/catalog/bindings/{}", binding["id"]),
        json!({"enforcement_state":"enforced"}),
        200,
    )
    .await;
    let legacy = json!({"printer_preset":{"source":"local","id":machine["id"].to_string()}});
    assert_eq!(
        select_profiles(&s.app, &actor, &legacy)
            .await
            .unwrap_err()
            .into_detail()["code"],
        "slicer_binding_required"
    );
    request(
        &s,
        Method::PUT,
        &format!("/local-presets/{}", machine["id"]),
        json!({"setting":{"nozzle_diameter":["0.6"]}}),
        200,
    )
    .await;
    assert_eq!(
        select_profiles(&s.app, &actor, &req)
            .await
            .unwrap_err()
            .into_detail()["code"],
        "slicer_profile_incompatible"
    );
    let pinned = resolve_preset(
        &s.app,
        &actor,
        "printer",
        &data["selection_evidence"]["profiles"]["printer"],
    )
    .await
    .unwrap();
    assert_eq!(pinned["nozzle_diameter"], json!(["0.4"]));
}
#[tokio::test]
async fn local_copy_validation_cloud_status_and_safe_fallbacks() {
    let s = Server::start().await;
    assert_eq!(
        get(&s, "/cloud/status").await,
        json!({"is_authenticated":false,"email":null,"region":null})
    );
    assert_eq!(
        get(&s, "/orca-cloud/status").await,
        json!({"connected":false,"email":null,"user_id":null})
    );
    let result = request(
        &s,
        Method::POST,
        "/orca-cloud/auth/start",
        json!({"provider":"github"}),
        200,
    )
    .await;
    assert!(
        result["auth_url"]
            .as_str()
            .unwrap()
            .contains("provider=github")
    );
    assert!(
        s.app
            .db
            .setting("orca_cloud_pending_verifier")
            .await
            .unwrap()
            .unwrap()
            .starts_with("fernet:")
    );
    request(&s, Method::POST, "/orca-cloud/logout", Value::Null, 200).await;
    assert!(
        s.app
            .db
            .setting("orca_cloud_pending_verifier")
            .await
            .unwrap()
            .is_none()
    );
    request(&s, Method::GET, "/cloud/settings", Value::Null, 401).await;
    create(
        &s,
        "Original",
        "filament",
        json!({"setting_id":"GFSL05","pressure_advance":["0.035"]}),
    )
    .await;
    let info = request(
        &s,
        Method::POST,
        "/cloud/filament-info",
        json!(["GFL05", "GFA00", "unknown"]),
        200,
    )
    .await;
    assert_eq!(info["GFL05"], json!({"name":"Original","k":0.035}));
    assert_eq!(info["GFA00"]["name"], "Bambu PLA Basic");
    assert_eq!(info["unknown"], json!({"name":"","k":null}));
    let row = get(&s, "/slicer/catalog/profiles").await[0].clone();
    let path = format!(
        "/slicer/catalog/profiles/{}/filament-copy",
        row["profile_id"]
    );
    let mut body = json!({"base_revision_id":row["revision_id"],"name":"Copy","overrides":{"setting_id":"replacement"}});
    request(&s, Method::POST, &path, body.clone(), 422).await;
    body["overrides"] = json!({"pressure_advance":["0.04"]});
    let copy = request(&s, Method::POST, &path, body, 201).await;
    let data = get(&s, &format!("/local-presets/{}", copy["local_preset_id"])).await;
    assert_eq!(data["setting"]["pressure_advance"], json!(["0.04"]));
    assert!(
        data["setting"]["setting_id"]
            .as_str()
            .unwrap()
            .starts_with("LC")
    );
}
#[tokio::test]
async fn private_catalog_hides_copies_and_retains_history_only_for_owner() {
    use layercove_rs::{
        Actor,
        profiles::{copy_filament, resolve_preset},
    };
    let s = Server::start().await;
    create(&s, "Base", "filament", json!({"filament_type":["PLA"]})).await;
    let base = get(&s, "/slicer/catalog/profiles").await[0].clone();
    let user = s
        .app
        .db
        .insert("users", json!({"username":"Copy owner"}))
        .await
        .unwrap();
    let owner = Actor {
        user_id: user["id"].as_i64(),
        username: None,
        api_key_id: None,
        printer_ids: None,
        auth_enabled: true,
        is_admin: false,
        permissions: ["settings:update".into()].into(),
    };
    let mut tx = s.app.db.begin().await.unwrap();
    let copy = copy_filament(
        &mut tx,
        &owner,
        base["profile_id"].as_i64().unwrap(),
        json!({
            "name":"My private copy","base_revision_id":base["revision_id"],
            "overrides":{"pressure_advance":["0.025"]}
        }),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
    assert!(copy["local_preset_id"].is_null());
    assert_eq!(
        get(&s, "/slicer/catalog/profiles")
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    request(
        &s,
        Method::GET,
        &format!("/slicer/catalog/revisions/{}", copy["revision_id"]),
        Value::Null,
        404,
    )
    .await;
    let other = Actor {
        user_id: Some(owner.user_id.unwrap() + 1),
        ..owner.clone()
    };
    assert_eq!(
        resolve_preset(&s.app, &other, "filament", &copy)
            .await
            .unwrap_err()
            .status,
        403
    );
    s.app
        .db
        .update(
            "slicer_profiles",
            copy["profile_id"].as_i64().unwrap(),
            json!({"tombstoned_at":layercove_rs::now()}),
        )
        .await
        .unwrap();
    let exact = resolve_preset(&s.app, &owner, "filament", &copy)
        .await
        .unwrap();
    assert_eq!(exact["pressure_advance"], json!(["0.025"]));
    let active = json!({"profile_id":copy["profile_id"]});
    assert_eq!(
        resolve_preset(&s.app, &owner, "filament", &active)
            .await
            .unwrap_err()
            .into_detail()["code"],
        "profile_tombstoned"
    );
}

#[tokio::test]
async fn inheritance_cache_separates_same_name_by_kind() {
    let s = Server::start().await;
    for kind in ["process", "printer"] {
        s.app.db.insert("orca_base_profiles",json!({"name":"Template","profile_type":kind,"setting":json!({"marker":kind}).to_string()})).await.unwrap();
    }
    for kind in ["printer", "process"] {
        let p = create(&s, kind, kind, json!({"inherits":"Template"})).await;
        let path = format!("/local-presets/{}", p["id"]);
        request(
            &s,
            Method::PUT,
            &path,
            json!({"setting":{"inherits":"Template"}}),
            200,
        )
        .await;
        let row = get(&s, &path).await;
        assert_eq!(row["setting"]["marker"], kind);
    }
}

#[tokio::test]
async fn retirement_preserves_binding_when_replacement_breaks_defaults_or_nozzle() {
    let s = Server::start().await;
    let pid = printer(&s).await["id"].clone();
    for (name, size) in [("A", "0.4"), ("B", "0.6"), ("C", "0.4")] {
        create(&s, name, "printer", json!({"nozzle_diameter":[size]})).await;
    }
    for kind in ["filament", "process"] {
        create(&s, kind, kind, json!({"compatible_printers":["A","B"]})).await;
    }
    s.app.db.insert("printer_snapshots",json!({"printer_id":pid,"status":{"connected":true,"nozzles":[{"nozzle_diameter":"0.4"}]}})).await.unwrap();
    let rows = get(&s, "/slicer/catalog/profiles").await;
    let original = &rows[0]["profile_id"];
    request(&s,Method::POST,"/slicer/catalog/bindings",json!({"printer_id":pid,"profile_id":original,"default_filament_profile_id":rows[3]["profile_id"],"default_process_profile_id":rows[4]["profile_id"],"enforcement_state":"enforced","expected_nozzle_diameter":0.4}),201).await;
    for i in [1, 2] {
        request(
            &s,
            Method::POST,
            &format!("/slicer/catalog/profiles/{original}/retire"),
            json!({"replacement_profile_id":rows[i]["profile_id"]}),
            422,
        )
        .await;
        assert_eq!(
            get(&s, "/slicer/catalog/bindings").await[0]["profile_id"],
            *original
        );
    }
}

#[tokio::test]
async fn exact_reslice_rejects_reassigned_binding_even_if_both_printers_are_compatible() {
    use layercove_rs::{Actor, profiles::select_profiles};
    let actor = Actor {
        user_id: None,
        username: None,
        api_key_id: None,
        printer_ids: None,
        auth_enabled: false,
        is_admin: false,
        permissions: Default::default(),
    };
    let s = Server::start().await;
    let pid = printer(&s).await["id"].clone();
    let first = create(&s, "A", "printer", json!({"nozzle_diameter":["0.4"]})).await;
    create(&s, "B", "printer", json!({"nozzle_diameter":["0.4"]})).await;
    for kind in ["filament", "process"] {
        create(&s, kind, kind, json!({"compatible_printers":["A","B"]})).await;
    }
    let rows = get(&s, "/slicer/catalog/profiles").await;
    let b = request(
        &s,
        Method::POST,
        "/slicer/catalog/bindings",
        json!({"printer_id":pid,"profile_id":rows[0]["profile_id"],"expected_nozzle_diameter":0.4}),
        201,
    )
    .await;
    let mut req = json!({"catalog_binding_id":b["id"],"catalog_printer_id":pid,"catalog_process_profile_id":rows[3]["profile_id"],"catalog_filament_profile_ids":[rows[2]["profile_id"]],"catalog_acknowledgement":{"confirmed":true}});
    let data = select_profiles(&s.app, &actor, &req).await.unwrap();
    req["revision_ids"] = data["evaluation"]["selected_revision_ids"].clone();
    request(
        &s,
        Method::PUT,
        &format!("/local-presets/{}", first["id"]),
        json!({"setting":{"nozzle_diameter":["0.4"],"version":"2"}}),
        200,
    )
    .await;
    assert_eq!(
        select_profiles(&s.app, &actor, &req).await.unwrap()["evaluation"]["selected_revision_ids"],
        req["revision_ids"]
    );
    request(
        &s,
        Method::PUT,
        &format!("/slicer/catalog/bindings/{}", b["id"]),
        json!({"profile_id":rows[1]["profile_id"]}),
        200,
    )
    .await;
    assert_eq!(
        select_profiles(&s.app, &actor, &req)
            .await
            .unwrap_err()
            .into_detail()["code"],
        "binding_profile_mismatch"
    );
}

async fn retired_history() -> (Server, String) {
    let s = Server::start().await;
    let pid = printer(&s).await["id"].clone();
    let first = create(&s, "A", "printer", json!({"nozzle_diameter":["0.4"]})).await;
    let rows = get(&s, "/slicer/catalog/profiles").await;
    let b = request(
        &s,
        Method::POST,
        "/slicer/catalog/bindings",
        json!({"printer_id":pid,"profile_id":rows[0]["profile_id"],"expected_nozzle_diameter":0.4}),
        201,
    )
    .await;
    request(
        &s,
        Method::PUT,
        &format!("/local-presets/{}", first["id"]),
        json!({"setting":{"nozzle_diameter":["0.4"],"version":"2"}}),
        200,
    )
    .await;
    // A corrupt unused historical body must not break active reads.
    if let layercove_rs::Db::Sqlite(pool) = &s.app.db {
        sqlx::query("UPDATE slicer_profile_revisions SET content = 'broken' WHERE id = ?")
            .bind(rows[0]["revision_id"].as_i64().unwrap())
            .execute(pool)
            .await
            .unwrap();
    }
    (
        s,
        format!(
            "/slicer/catalog/printers/{pid}/classification?binding_id={}",
            b["id"]
        ),
    )
}

#[tokio::test]
async fn catalog_page_only_decodes_selected_revisions() {
    let (s, _) = retired_history().await;
    for inactive in [false, true] {
        let rows = get(
            &s,
            &format!("/slicer/catalog/profiles?limit=1&include_inactive={inactive}"),
        )
        .await;
        assert_eq!(rows[0]["display_name"], "A");
        assert!(rows[0]["revision_id"].as_i64().unwrap() > 1);
    }
}
#[tokio::test]
async fn bindings_only_decode_active_revisions() {
    let (s, path) = retired_history().await;
    assert!(get(&s, "/slicer/catalog/bindings").await[0]["id"].is_number());
    assert!(get(&s, &path).await["selected_printer"].is_array());
}
