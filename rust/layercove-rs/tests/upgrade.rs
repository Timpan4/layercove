//! Verify first boot against a database created before the Rust service.
use layercove_rs::{App, testing::Server};
use serde_json::Value;
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

#[tokio::test]
async fn upgrade_preserves_login_archive_download_and_held_print() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("layercove.db");
    let mut previous = SqliteConnection::connect_with(
        &SqliteConnectOptions::new()
            .filename(&file)
            .create_if_missing(true)
            // Only the tables used by the fixture are in the snapshot.
            .foreign_keys(false),
    )
    .await
    .unwrap();
    sqlx::raw_sql(include_str!("fixtures/layercove-0.2.5.sql"))
        .execute(&mut previous)
        .await
        .unwrap();
    sqlx::raw_sql(r#"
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
