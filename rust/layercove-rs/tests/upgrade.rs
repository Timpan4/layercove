//! Verify first boot against a database created before the Rust service.
use layercove_rs::{App, testing::Server};
use serde_json::{Value, json};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

#[tokio::test]
async fn upgrade_preserves_login_archive_download_and_held_print() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("layercove.db");
    let mut previous = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&file)
            .create_if_missing(true)
            .foreign_keys(true),
    )
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("fixtures/layercove-0.2.5.sql"))
        .execute(&mut previous)
        .await
        .unwrap();
    sqlx::raw_sql(r#"
        INSERT INTO virtual_printers(name,enabled,mode,serial_suffix,position)
        VALUES ('Legacy VP',1,'review','123456789',1);
        INSERT INTO settings (key,value) VALUES ('setup_completed','true'),('auth_enabled','true'),('currency','SEK');
        INSERT INTO users (id,username,password_hash,role,auth_source,is_active)
            VALUES (15,'Existing','$pbkdf2-sha256$29000$AAECAwQFBgcICQoLDA0ODw$nnKbJOu32P7HYhb6/Oki6TNB8bELDENM1v6sPDrIGu8','admin','local',1);
        INSERT INTO groups (id,name,permissions,is_system) VALUES (10,'Administrators','[]',1);
        INSERT INTO user_groups (user_id,group_id) VALUES (15,10);
        INSERT INTO printers (id,name,provider,model,serial_number,nozzle_count,is_active,auto_archive,
            print_hours_offset,runtime_seconds,external_camera_enabled,camera_rotation,
            plate_detection_enabled,awaiting_plate_clear)
            VALUES (30,'Disconnected','bambu','X1C','EXAMPLE-LEGACY',1,0,1,0,0,0,0,0,0);
        INSERT INTO projects (id,name,status,priority,is_template) VALUES (90,'Original project','active','normal',0);
        INSERT INTO print_archives (id,printer_id,project_id,created_by_id,filename,file_path,
            file_size,print_name,status,is_favorite,quantity)
            VALUES (52,30,90,15,'previous.gcode','/app/data/archive/library/files/previous.gcode',
            11,'Earlier print','completed',0,1);
        INSERT INTO library_files (id,project_id,created_by_id,is_external,filename,file_path,file_type,
            file_size,print_count,file_metadata)
            VALUES (71,90,15,0,'previous.gcode','/app/data/archive/library/files/previous.gcode',
            'gcode',11,1,'{"print_name":"Earlier print"}');
        INSERT INTO print_queue (id,printer_id,archive_id,position,manual_start,require_previous_success,
            auto_off_after,been_jumped,gcode_injection,cleanup_library_after_dispatch,bed_levelling,
            flow_cali,vibration_cali,layer_inspect,timelapse,use_ams,nozzle_offset_cali,preheat_override,
            status,gate_acknowledged,filament_short,skip_filament_check,created_by_id)
            VALUES (76,30,52,1,1,0,0,0,0,0,1,0,1,0,0,1,0,'inherit','pending',0,0,0,15);
        INSERT INTO spool (id,material,label_weight,core_weight,weight_used,weight_used_baseline,weight_locked)
            VALUES (18,'PLA',1000,200,123.25,0,0);
    "#).execute(&mut previous).await.unwrap();
    previous.close().await.unwrap();
    let library = dir.path().join("archive/library/files");
    std::fs::create_dir_all(&library).unwrap();
    std::fs::write(library.join("previous.gcode"), "; previous\n").unwrap();

    let url = format!("sqlite://{}", file.display());
    let first = Server::with_app(App::open(dir.path(), &url).await.unwrap()).await;
    assert_columns(&first.app).await;
    if let layercove_rs::Db::Sqlite(pool) = &first.app.db {
        let hits: i64 =
            sqlx::query_scalar("SELECT count(*) FROM archive_fts WHERE archive_fts MATCH 'vious'")
                .fetch_one(pool)
                .await
                .unwrap();
        assert_eq!(
            hits, 1,
            "legacy search index must support the same substrings as archive search"
        );
    }
    let virtuals=first.app.db.find("virtual_printers",json!({"auto_dispatch":true,"tailscale_disabled":true,"queue_force_color_match":false,"gcode_injection":false})).await.unwrap();
    assert_eq!(
        virtuals.len(),
        1,
        "legacy boolean defaults must be filterable"
    );
    check_sizes(&first.app).await;
    let login = first
        .client
        .post(first.url("/api/v1/auth/login"))
        .json(&serde_json::json!({"username":"Existing","password":"Demo-123a"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(login["user"]["is_admin"], true);
    let token = login["access_token"].as_str().unwrap();
    drop(first);
    let next = Server::with_app(App::open(dir.path(), &url).await.unwrap()).await;
    let get = async |path: &str| {
        next.client
            .get(next.url(&format!("/api/v1/{path}")))
            .bearer_auth(token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
    };
    let read = async |path: &str| get(path).await.json::<Value>().await.unwrap();
    assert_eq!(read("auth/me").await["username"], "Existing");
    assert_eq!(read("settings").await["currency"], "SEK");
    assert_eq!(read("projects").await[0]["name"], "Original project");
    assert_eq!(read("archives").await[0]["print_name"], "Earlier print");
    assert_eq!(read("queue").await[0]["manual_start"], true);
    assert_eq!(
        get("library/files/71/download").await.text().await.unwrap(),
        "; previous\n"
    );
    assert_eq!(
        next.app.db.get("spool", 18).await.unwrap()["weight_used"],
        123.25
    );
    assert!(
        next.app
            .db
            .list("device_commands")
            .await
            .unwrap()
            .is_empty()
    );
}

async fn assert_columns(app: &App) {
    let schema: Vec<Value> =
        serde_json::from_str(include_str!("../migrations/schema.json")).unwrap();
    let mut actual = std::collections::BTreeMap::<String, Vec<String>>::new();
    let columns:Vec<(String,String)>=match &app.db {
        layercove_rs::Db::Sqlite(pool)=>sqlx::query_as(
            "SELECT m.name, c.name FROM sqlite_master m JOIN pragma_table_info(m.name) c WHERE m.type='table'"
        ).fetch_all(pool).await.unwrap(),
        layercove_rs::Db::Postgres(pool)=>sqlx::query_as(
            "SELECT table_name::text,column_name::text FROM information_schema.columns WHERE table_schema=current_schema()"
        ).fetch_all(pool).await.unwrap()
    };
    for (table, column) in columns {
        actual.entry(table).or_default().push(column);
    }
    for table in schema {
        let name = table["name"].as_str().unwrap();
        for column in table["columns"].as_object().unwrap().keys() {
            assert!(
                actual.get(name).is_some_and(|cols| cols.contains(column)),
                "missing {name}.{column}"
            );
        }
    }
}

async fn check_sizes(app: &App) {
    for table in ["print_archives", "library_files", "pending_uploads"] {
        for size in [i64::from(i32::MAX), 1_i64 << 31, 1_i64 << 32] {
            let name = format!("sample-{size}.3mf");
            let mut fields = json!({"filename":name,"file_path":name,"file_size":size});
            if table == "library_files" {
                fields["file_type"] = json!("3mf");
            }
            let row = app.db.insert(table, fields).await.unwrap();
            assert_eq!(row["file_size"], size);
            let id = row["id"].as_i64().unwrap();
            assert_eq!(app.db.get(table, id).await.unwrap()["file_size"], size);
            app.db.delete(table, id).await.unwrap();
        }
    }
}

#[tokio::test]
async fn postgres_upgrades_a_complete_legacy_schema_and_preserves_large_files() {
    use sqlx::{AssertSqlSafe, PgConnection};
    let Ok(base) = std::env::var("LAYERCOVE_TEST_PG_SCHEMAS") else {
        return;
    };
    let schema = format!("lc_legacy_{}", uuid::Uuid::new_v4().simple());
    let mut db = PgConnection::connect(&base).await.unwrap();
    sqlx::query(AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
        .execute(&mut db)
        .await
        .unwrap();
    let mut url = url::Url::parse(&base).unwrap();
    url.query_pairs_mut()
        .append_pair("options[search_path]", &schema);
    let mut old = PgConnection::connect(url.as_str()).await.unwrap();
    sqlx::raw_sql(include_str!("fixtures/layercove-0.2.5-postgresql.sql"))
        .execute(&mut old)
        .await
        .unwrap();
    sqlx::query("INSERT INTO settings (key,value) VALUES ('currency','SEK')")
        .execute(&mut old)
        .await
        .unwrap();
    old.close().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        let app = App::open(dir.path(), url.as_str()).await.unwrap();
        assert_eq!(
            app.db.setting("currency").await.unwrap().as_deref(),
            Some("SEK")
        );
        assert_columns(&app).await;
        check_sizes(&app).await;
        if let layercove_rs::Db::Postgres(pool) = &app.db {
            pool.close().await;
        }
    }
    sqlx::query(AssertSqlSafe(format!("DROP SCHEMA {schema} CASCADE")))
        .execute(&mut db)
        .await
        .unwrap();
}
