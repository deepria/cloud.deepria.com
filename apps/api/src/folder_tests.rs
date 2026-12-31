use super::{AppState, Auth, Browser, ORIGIN, json_body, router};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;
const ACTIONS: &str = "/api/folders/actions";
fn command(board: &Value, action: Value) -> Value {
    json!({"request_key":Uuid::new_v4(),"version":board["version"],"action":action})
}
async fn send(b: &Browser, c: &str, v: Value) -> axum::response::Response {
    b.call(Method::POST, ACTIONS, c, Some(ORIGIN), Some(v))
        .await
}
async fn get(b: &Browser, c: &str) -> Value {
    json_body(
        b.call(Method::GET, "/api/folders", c, None, None).await,
        StatusCode::OK,
    )
    .await
}
async fn change(b: &Browser, c: &str, board: &Value, action: Value) -> Value {
    json_body(send(b, c, command(board, action)).await, StatusCode::OK).await
}
fn id_named(board: &Value, name: &str) -> Value {
    board["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == name)
        .unwrap()["id"]
        .clone()
}
async fn reserve(b: &Browser, c: &str, key: Uuid, folder: Value) -> axum::response::Response {
    b.call(Method::POST,"/api/files/uploads",c,Some(ORIGIN),Some(json!({"request_key":key,"original_name":"folder upload.bin","size_bytes":6,"folder_id":folder}))).await
}
async fn usage(b: &Browser, c: &str) -> Value {
    json_body(
        b.call(Method::GET, "/api/files/usage", c, None, None).await,
        StatusCode::OK,
    )
    .await
}

pub(super) async fn verify_folders(
    browser: &Browser,
    db: &PgPool,
    a: &str,
    owner_a: Uuid,
    b: &str,
    owner_b: Uuid,
) {
    assert_eq!(
        browser
            .call(Method::GET, "/api/folders", "", None, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let mut board = get(browser, a).await;
    assert!(board["items"].as_array().unwrap().is_empty());
    let create = command(
        &board,
        json!({"type":"create","parent_id":null,"name":"保管"}),
    );
    assert_eq!(
        browser
            .call(
                Method::POST,
                ACTIONS,
                a,
                Some("https://unrelated.invalid"),
                Some(create.clone())
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    board = json_body(send(browser, a, create.clone()).await, StatusCode::OK).await;
    let parent = id_named(&board, "保管");
    assert_eq!(
        json_body(send(browser, a, create.clone()).await, StatusCode::OK).await["version"],
        board["version"]
    );
    let mut duplicate = create.clone();
    duplicate["action"]["name"] = json!("changed");
    assert_eq!(
        send(browser, a, duplicate).await.status(),
        StatusCode::CONFLICT
    );
    board = change(
        browser,
        a,
        &board,
        json!({"type":"create","parent_id":parent,"name":"child"}),
    )
    .await;
    let child = id_named(&board, "child");
    board = change(
        browser,
        a,
        &board,
        json!({"type":"create","parent_id":null,"name":"collision"}),
    )
    .await;
    board = change(
        browser,
        a,
        &board,
        json!({"type":"create","parent_id":parent,"name":"collision"}),
    )
    .await;
    let before = get(browser, a).await;
    assert_eq!(
        send(
            browser,
            a,
            command(&board, json!({"type":"delete","id":parent}))
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(get(browser, a).await, before);
    let collision_child = board["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["name"] == "collision" && f["parent_id"] == parent)
        .unwrap()["id"]
        .clone();
    board = change(
        browser,
        a,
        &board,
        json!({"type":"rename","id":collision_child,"name":"保管"}),
    )
    .await;
    // The child may take its deleted parent's name after promotion (deferred sibling uniqueness).
    let mut other = get(browser, b).await;
    other = change(
        browser,
        b,
        &other,
        json!({"type":"create","parent_id":null,"name":"other"}),
    )
    .await;
    let foreign = id_named(&other, "other");
    assert_eq!(
        reserve(browser, a, Uuid::new_v4(), foreign.clone())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    for action in [
        json!({"type":"rename","id":parent,"name":"x"}),
        json!({"type":"delete","id":parent}),
        json!({"type":"create","parent_id":parent,"name":"x"}),
    ] {
        assert_eq!(
            send(browser, b, command(&other, action)).await.status(),
            StatusCode::NOT_FOUND
        );
    }
    for name in [" ", "..", "a/b", "a\\b", "bad\0"] {
        assert_eq!(
            send(
                browser,
                a,
                command(
                    &board,
                    json!({"type":"create","parent_id":null,"name":name})
                )
            )
            .await
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        send(
            browser,
            a,
            command(
                &board,
                json!({"type":"create","parent_id":null,"name":"collision"})
            )
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    let key = Uuid::new_v4();
    let reservation = json_body(
        reserve(browser, a, key, parent.clone()).await,
        StatusCode::CREATED,
    )
    .await;
    let file: Uuid = reservation["file_id"].as_str().unwrap().parse().unwrap();
    let upload: Uuid = reservation["upload_id"].as_str().unwrap().parse().unwrap();
    sqlx::query("UPDATE app.files SET status='ready',sha256=$2 WHERE id=$1")
        .bind(file)
        .bind(vec![8u8; 32])
        .execute(db)
        .await
        .unwrap();
    let initial = usage(browser, a).await;
    assert_eq!(
        send(
            browser,
            b,
            command(
                &other,
                json!({"type":"move_file","id":file,"folder_id":foreign,"from_folder_id":parent})
            )
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    let move_command = command(
        &board,
        json!({"type":"move_file","id":file,"folder_id":child,"from_folder_id":parent}),
    );
    board = json_body(send(browser, a, move_command.clone()).await, StatusCode::OK).await;
    assert_eq!(
        send(
            browser,
            a,
            command(
                &board,
                json!({"type":"move_file","id":file,"folder_id":null,"from_folder_id":parent})
            )
        )
        .await
        .status(),
        StatusCode::CONFLICT
    );
    board = change(
        browser,
        a,
        &board,
        json!({"type":"move_file","id":file,"folder_id":parent,"from_folder_id":child}),
    )
    .await;
    json_body(send(browser, a, move_command).await, StatusCode::OK).await;
    assert_eq!(
        sqlx::query_scalar::<_, Option<Uuid>>("SELECT folder_id FROM app.files WHERE id=$1")
            .bind(file)
            .fetch_one(db)
            .await
            .unwrap(),
        Some(parent.as_str().unwrap().parse().unwrap())
    );
    board = change(browser, a, &board, json!({"type":"delete","id":parent})).await;
    assert!(
        board["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["parent_id"].is_null())
    );
    assert_eq!(usage(browser, a).await, initial);
    let detail = json_body(
        browser
            .call(Method::GET, &format!("/api/files/{file}"), a, None, None)
            .await,
        StatusCode::OK,
    )
    .await;
    assert!(detail["folder_id"].is_null());
    assert_eq!(detail["status"], "ready");
    let download = browser
        .call(
            Method::GET,
            &format!("/api/files/{file}/content"),
            a,
            None,
            None,
        )
        .await;
    assert_eq!(download.status(), StatusCode::OK);
    assert_eq!(
        download.headers()["x-accel-redirect"],
        format!("/_protected/files/{upload}")
    );
    assert_eq!(
        sqlx::query_scalar::<_, Vec<u8>>("SELECT sha256 FROM app.files WHERE id=$1")
            .bind(file)
            .fetch_one(db)
            .await
            .unwrap(),
        vec![8u8; 32]
    );
    let replay = json_body(send(browser, a, create).await, StatusCode::OK).await;
    assert!(
        !replay["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["id"] == parent)
    );
    // A paused reservation survives its original folder deletion and resumes at its current classification.
    let retry = json_body(
        reserve(browser, a, key, parent.clone()).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(retry["file_id"], file.to_string());
    assert!(retry["folder_id"].is_null());
    assert_eq!(
        reserve(browser, a, Uuid::new_v4(), parent.clone())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let folder: Uuid = child.as_str().unwrap().parse().unwrap();
    verify_sorting(browser, db, a, owner_a, folder).await;
    // Concurrent folder removal/new reservation cannot leave a broken FK or lose an accepted file.
    board = get(browser, a).await;
    board = change(
        browser,
        a,
        &board,
        json!({"type":"create","parent_id":null,"name":"race"}),
    )
    .await;
    let race = id_named(&board, "race");
    let race_key = Uuid::new_v4();
    let (removed, created) = tokio::join!(
        send(
            browser,
            a,
            command(&board, json!({"type":"delete","id":race}))
        ),
        reserve(browser, a, race_key, race.clone())
    );
    assert_eq!(removed.status(), StatusCode::OK);
    assert!(matches!(
        created.status(),
        StatusCode::CREATED | StatusCode::NOT_FOUND
    ));
    if created.status() == StatusCode::CREATED {
        let value = json_body(created, StatusCode::CREATED).await;
        let id: Uuid = value["file_id"].as_str().unwrap().parse().unwrap();
        assert!(
            sqlx::query_scalar::<_, Option<Uuid>>("SELECT folder_id FROM app.files WHERE id=$1")
                .bind(id)
                .fetch_one(db)
                .await
                .unwrap()
                .is_none()
        );
    }
    board = get(browser, a).await;
    let x = command(
        &board,
        json!({"type":"create","parent_id":null,"name":"once"}),
    );
    let (one, two) = tokio::join!(send(browser, a, x.clone()), send(browser, a, x));
    assert_eq!(one.status(), StatusCode::OK);
    assert_eq!(two.status(), StatusCode::OK);
    let current = get(browser, a).await;
    assert_eq!(
        current["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["name"] == "once")
            .count(),
        1
    );
    let mut nested = Value::Null;
    board = current;
    for n in 0..16 {
        board = change(
            browser,
            a,
            &board,
            json!({"type":"create","parent_id":nested,"name":format!("depth{n}")}),
        )
        .await;
        nested = id_named(&board, &format!("depth{n}"));
    }
    assert_eq!(
        send(
            browser,
            a,
            command(
                &board,
                json!({"type":"create","parent_id":nested,"name":"too deep"})
            )
        )
        .await
        .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    verify_runtime(browser, db, b, owner_b).await;
    // Even SQL with the runtime role cannot attach a file to another account's folder.
    assert!(
        sqlx::query("UPDATE app.files SET folder_id=$2 WHERE id=$1")
            .bind(file)
            .bind(foreign.as_str().unwrap().parse::<Uuid>().unwrap())
            .execute(db)
            .await
            .is_err()
    );
    sqlx::query("DELETE FROM app.files WHERE owner_id=ANY($1)")
        .bind(&[owner_a, owner_b][..])
        .execute(db)
        .await
        .unwrap();
    for q in [
        "DELETE FROM app.file_folders WHERE owner_id=ANY($1)",
        "DELETE FROM app.file_folder_requests WHERE owner_id=ANY($1)",
        "DELETE FROM app.file_folder_boards WHERE owner_id=ANY($1)",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(q))
            .bind(&[owner_a, owner_b][..])
            .execute(db)
            .await
            .unwrap();
    }
}

async fn verify_sorting(b: &Browser, db: &PgPool, c: &str, owner: Uuid, folder: Uuid) {
    let mut fixtures = Vec::new();
    for n in 0..36 {
        let id = Uuid::new_v4();
        let name = if n % 3 == 0 {
            "한글 같은 이름".to_owned()
        } else {
            format!("name-{:02}", n % 7)
        };
        let size = (n % 5) as i64;
        let stamp = format!("2026-12-{:02}T00:00:00Z", 1 + n % 3);
        sqlx::query("INSERT INTO app.files(id,owner_id,reservation_key,original_name,size_bytes,folder_id,created_at) VALUES($1,$2,$3,$4,$5,$6,$7::timestamptz)").bind(id).bind(owner).bind(Uuid::new_v4()).bind(&name).bind(size).bind(folder).bind(&stamp).execute(db).await.unwrap();
        sqlx::query("INSERT INTO app.uploads(id,file_id) VALUES($1,$2)")
            .bind(Uuid::new_v4())
            .bind(id)
            .execute(db)
            .await
            .unwrap();
        fixtures.push((id, name, size, stamp));
    }
    let mut first_cursor = None;
    for sort in [
        "newest",
        "oldest",
        "name_asc",
        "name_desc",
        "size_asc",
        "size_desc",
    ] {
        let mut expected = fixtures.clone();
        expected.sort_by(|a, b| {
            let order = match sort {
                "newest" | "oldest" => a.3.cmp(&b.3),
                "name_asc" | "name_desc" => a.1.cmp(&b.1),
                _ => a.2.cmp(&b.2),
            }
            .then(a.0.cmp(&b.0));
            if matches!(sort, "newest" | "name_desc" | "size_desc") {
                order.reverse()
            } else {
                order
            }
        });
        let mut url = format!("/api/files?folder={folder}&sort={sort}");
        let mut seen = Vec::new();
        loop {
            let response = b.call(Method::GET, &url, c, None, None).await;
            assert_eq!(response.headers()["cache-control"], "private, no-store");
            let page = json_body(response, StatusCode::OK).await;
            for item in page["items"].as_array().unwrap() {
                assert_eq!(item["folder_id"], folder.to_string());
                seen.push(item["id"].as_str().unwrap().parse::<Uuid>().unwrap());
            }
            let Some(cursor) = page["next_cursor"].as_str() else {
                break;
            };
            if first_cursor.is_none() {
                first_cursor = Some(cursor.to_owned());
            }
            url = format!("/api/files?folder={folder}&sort={sort}&cursor={cursor}");
        }
        assert_eq!(
            seen,
            expected.iter().map(|f| f.0).collect::<Vec<_>>(),
            "{sort}"
        );
    }
    let cursor = first_cursor.unwrap();
    for url in [
        format!("/api/files?folder=root&cursor={cursor}"),
        format!("/api/files?folder={folder}&sort=size_asc&cursor={cursor}"),
    ] {
        assert_eq!(
            b.call(Method::GET, &url, c, None, None).await.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    sqlx::query("DELETE FROM app.files WHERE id=ANY($1)")
        .bind(fixtures.iter().map(|f| f.0).collect::<Vec<_>>())
        .execute(db)
        .await
        .unwrap();
}
async fn verify_runtime(browser: &Browser, db: &PgPool, c: &str, owner: Uuid) {
    let role = format!("cloud_folder_test_{}", Uuid::new_v4().simple());
    for statement in [
        format!("CREATE ROLE {role} NOLOGIN"),
        format!("GRANT USAGE ON SCHEMA app TO {role}"),
        format!("GRANT SELECT ON app.users,app.sessions TO {role}"),
        format!("GRANT UPDATE(storage_limit_bytes,storage_limit_version) ON app.users TO {role}"),
        format!("GRANT SELECT,INSERT,UPDATE ON app.files,app.uploads TO {role}"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(db)
            .await
            .unwrap();
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(
        include_str!("../../../deploy/folder-grants.sql").replace("cloud_stage_api", &role),
    ))
    .execute(db)
    .await
    .unwrap();
    let setter = format!("SET ROLE {role}");
    let runtime = PgPoolOptions::new()
        .max_connections(2)
        .after_connect(move |conn, _| {
            let s = setter.clone();
            Box::pin(async move {
                sqlx::query(sqlx::AssertSqlSafe(s)).execute(conn).await?;
                Ok(())
            })
        })
        .connect(&std::env::var("TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let low = Browser {
        app: router(AppState {
            db: runtime.clone(),
            auth: Auth::new(ORIGIN.into()).unwrap(),
            tus: None,
            briefings: None,
        }),
        provider: browser.provider.clone(),
    };
    let mut board = get(&low, c).await;
    board = change(
        &low,
        c,
        &board,
        json!({"type":"create","parent_id":null,"name":"runtime"}),
    )
    .await;
    let folder = id_named(&board, "runtime");
    let value = json_body(
        reserve(&low, c, Uuid::new_v4(), folder.clone()).await,
        StatusCode::CREATED,
    )
    .await;
    assert_eq!(value["folder_id"], folder);
    board = change(
        &low,
        c,
        &board,
        json!({"type":"move_file","id":value["file_id"],"folder_id":null,"from_folder_id":folder}),
    )
    .await;
    change(&low, c, &board, json!({"type":"delete","id":folder})).await;
    assert!(
        sqlx::query("DELETE FROM app.file_folder_requests WHERE owner_id=$1")
            .bind(owner)
            .execute(&runtime)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE app.users SET is_admin=true WHERE id=$1")
            .bind(owner)
            .execute(&runtime)
            .await
            .is_err()
    );
    runtime.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP OWNED BY {role}")))
        .execute(db)
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP ROLE {role}")))
        .execute(db)
        .await
        .unwrap();
}
