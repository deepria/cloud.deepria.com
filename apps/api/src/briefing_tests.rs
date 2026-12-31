use super::{Browser, ORIGIN, change, command, get, json_body, send, task};
use crate::{AppState, auth::Auth, briefings::Integration, router};
use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
    response::Response,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const PATH: &str = "/api/integrations/briefings";
const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const ACTION_URL: &str = "https://zenless.hoyoverse.com/redemption?code=WITHCECILIA";

fn app(browser: &Browser, db: &PgPool, owner: Uuid, group: &Value) -> Browser {
    Browser {
        app: router(AppState {
            db: db.clone(),
            auth: Auth::new(ORIGIN.into()).unwrap(),
            tus: None,
            briefings: Some(
                Integration::new(owner, group.as_str().unwrap().parse().unwrap(), KEY).unwrap(),
            ),
        }),
        provider: browser.provider.clone(),
    }
}

fn item(id: &str) -> Value {
    json!({
        "external_id": id,
        "game": "젠존제",
        "title": "리딤코드",
        "details": "<img src=x onerror=alert(1)>\n두 번째 줄",
        "due_date": "2028-02-29",
        "source_url": "https://zenless.hoyoverse.com/",
        "action_url": ACTION_URL,
        "action_label": "젠존제 리딤코드 등록하기"
    })
}

async fn request(
    browser: &Browser,
    method: Method,
    path: &str,
    keys: &[&str],
    body: Value,
) -> Response {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, super::super::HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/json");
    for key in keys {
        request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
    }
    browser
        .app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap()
}

async fn post(browser: &Browser, body: Value) -> Response {
    request(browser, Method::POST, PATH, &[KEY], body).await
}

async fn counts(browser: &Browser, batch: Value, created: usize, skipped: usize) {
    let response = post(browser, batch).await;
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        json_body(response, StatusCode::OK).await,
        json!({"created":created,"skipped":skipped})
    );
}

pub(super) async fn verify_briefings(
    disabled: &Browser,
    db: &PgPool,
    runtime: &PgPool,
    cookie: &str,
    owner: Uuid,
    other: &str,
) {
    let batch = json!({"items":[item("zzz:redeem:WITHCECILIA"), item("zzz:event:2028-02"), item("zzz:redeem:WITHCECILIA")]});
    assert_eq!(
        post(disabled, batch.clone()).await.status(),
        StatusCode::NOT_FOUND
    );

    let initial = get(disabled, cookie).await;
    let board = change(
        disabled,
        cookie,
        &initial,
        json!({"type":"create_group","name":"브리핑"}),
    )
    .await;
    let group = board["groups"].as_array().unwrap().last().unwrap()["id"].clone();
    let browser = app(disabled, runtime, owner, &group);
    let other_board = get(&browser, other).await;
    let other_board = change(
        &browser,
        other,
        &other_board,
        json!({"type":"create_group","name":"브리핑"}),
    )
    .await;
    let other_group = other_board["groups"].as_array().unwrap().last().unwrap()["id"].clone();
    assert_eq!(
        post(&app(disabled, runtime, owner, &other_group), batch.clone())
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(get(&browser, cookie).await, board);

    let wrong_key = "f".repeat(64);
    for keys in [
        vec![],
        vec!["wrong"],
        vec![wrong_key.as_str()],
        vec![KEY, KEY],
    ] {
        assert_eq!(
            request(&browser, Method::POST, PATH, &keys, Value::Null)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        browser
            .call(
                Method::POST,
                PATH,
                cookie,
                Some(ORIGIN),
                Some(batch.clone())
            )
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    for (method, path, status) in [
        (Method::GET, PATH, StatusCode::METHOD_NOT_ALLOWED),
        (Method::PATCH, PATH, StatusCode::METHOD_NOT_ALLOWED),
        (Method::DELETE, PATH, StatusCode::METHOD_NOT_ALLOWED),
        (Method::GET, "/api/tasks", StatusCode::UNAUTHORIZED),
        (Method::POST, "/api/tasks/actions", StatusCode::UNAUTHORIZED),
    ] {
        assert_eq!(
            request(&browser, method, path, &[KEY], Value::Null)
                .await
                .status(),
            status
        );
    }

    for invalid in [
        json!({"items":[]}),
        json!({"items":vec![item("limit"); 51]}),
        json!({"items":[item("atomic")],"owner_id":owner}),
        json!({"items":[item("atomic")],"group_id":group}),
    ] {
        assert_eq!(
            post(&browser, invalid).await.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    for (field, value) in [
        ("owner_id", json!(owner)),
        ("group_id", other_group.clone()),
        ("external_id", json!("unexpected/character")),
        ("game", json!("젠존제][니케")),
        ("title", json!("제목\n변경")),
        ("details", json!("\u{0000}")),
        ("due_date", json!("2027-02-29")),
        ("due_date", json!("0000-01-01")),
        ("action_url", json!("javascript:alert(1)")),
        ("action_url", json!("data:text/html,test")),
        (
            "action_url",
            json!("https://official.example@other.example/"),
        ),
        ("action_url", json!("https://\\\\other.example")),
        ("action_url", json!("https:///other.example")),
        ("source_url", json!("http://other.example")),
        ("source_url", json!("https://official.example/\n")),
    ] {
        let mut invalid = item("invalid");
        invalid[field] = value;
        assert_eq!(
            post(&browser, json!({"items":[item("atomic"), invalid]}))
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{field}"
        );
    }
    let mut giant = item("giant");
    giant["details"] = json!("x".repeat(256 * 1024));
    assert_eq!(
        post(&browser, json!({"items":[giant]})).await.status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    assert_eq!(get(&browser, cookie).await, board);

    let (first, second) =
        tokio::join!(post(&browser, batch.clone()), post(&browser, batch.clone()));
    let mut results = [
        json_body(first, StatusCode::OK).await["created"]
            .as_u64()
            .unwrap(),
        json_body(second, StatusCode::OK).await["created"]
            .as_u64()
            .unwrap(),
    ];
    results.sort();
    assert_eq!(results, [0, 2]);
    let stale = command(
        board["version"].as_i64().unwrap(),
        json!({"type":"create_group","name":"stale"}),
    );
    assert_eq!(
        send(&browser, cookie, stale).await.status(),
        StatusCode::CONFLICT
    );
    let mut board = get(&browser, cookie).await;
    assert_eq!(
        board["version"].as_i64().unwrap(),
        initial["version"].as_i64().unwrap() + 2
    );
    assert_eq!(get(&browser, other).await, other_board);
    let tasks = board["tasks"].as_array().unwrap();
    let first = &tasks[tasks.len() - 2];
    assert_eq!(first["title"], "[젠존제] 리딤코드");
    assert_eq!(first["notes"], item("fixture")["details"]);
    assert_eq!(first["group_id"], group);
    assert_eq!(first["action_url"], ACTION_URL);
    assert_eq!(first["action_label"], "젠존제 리딤코드 등록하기");
    assert_eq!(first["source_url"], "https://zenless.hoyoverse.com/");
    assert_eq!(first["due_date"], "2028-02-29");
    assert_eq!(first["completed"], false);
    let keep = first["id"].clone();
    let delete = tasks.last().unwrap()["id"].clone();
    board = change(
        &browser,
        cookie,
        &board,
        json!({"type":"create_group","name":"다른 분류"}),
    )
    .await;
    let moved = board["groups"].as_array().unwrap().last().unwrap()["id"].clone();
    board = change(&browser, cookie, &board, json!({"type":"edit_task","id":keep,"title":"수정됨","notes":"개인 메모","group_id":moved,"priority":3,"completed":false})).await;
    let edited = board["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == keep)
        .unwrap();
    assert_eq!(edited["due_date"], "2028-02-29");
    assert_eq!(edited["action_url"], ACTION_URL);
    assert_eq!(edited["source_url"], "https://zenless.hoyoverse.com/");
    board = change(
        &browser,
        cookie,
        &board,
        json!({"type":"complete_task","id":keep,"completed":true}),
    )
    .await;
    board = change(
        &browser,
        cookie,
        &board,
        json!({"type":"delete_task","id":delete}),
    )
    .await;

    // The browser command and external batch contend for the same board lock.
    let version = board["version"].as_i64().unwrap();
    let rename = command(
        version,
        json!({"type":"rename_group","id":moved,"name":"정리"}),
    );
    let (created, renamed) = tokio::join!(
        post(&browser, json!({"items":[item("concurrent-browser")]})),
        send(&browser, cookie, rename)
    );
    assert_eq!(json_body(created, StatusCode::OK).await["created"], 1);
    let browser_increment = match renamed.status() {
        StatusCode::OK => 1,
        StatusCode::CONFLICT => 0,
        status => panic!("unexpected browser command status {status}"),
    };
    board = get(&browser, cookie).await;
    assert_eq!(board["version"], version + 1 + browser_increment);

    let mut changed_batch = batch.clone();
    changed_batch["items"][0]["title"] = json!("발신자 수정");
    counts(&browser, changed_batch, 0, 3).await;
    assert_eq!(get(&browser, cookie).await, board);

    board = change(
        &browser,
        cookie,
        &board,
        json!({"type":"rename_group","id":group,"name":"이름 변경"}),
    )
    .await;
    let fresh = json!({"items":[item("atomic")]});
    counts(&browser, fresh.clone(), 1, 0).await;
    let renamed = get(&browser, cookie).await;
    assert_eq!(
        renamed["version"].as_i64().unwrap(),
        board["version"].as_i64().unwrap() + 1
    );
    assert_eq!(
        renamed["tasks"].as_array().unwrap().last().unwrap()["group_id"],
        group
    );

    // The last slot cannot be partially filled by a batch with two fresh IDs.
    sqlx::query(
        "INSERT INTO app.tasks(id,owner_id,title,position)
         SELECT gen_random_uuid(),$1,'briefing capacity fixture',n
         FROM generate_series((SELECT count(*)::integer FROM app.tasks WHERE owner_id=$1),998) n",
    )
    .bind(owner)
    .execute(db)
    .await
    .unwrap();
    let near_full = get(&browser, cookie).await;
    assert_eq!(near_full["tasks"].as_array().unwrap().len(), 999);
    let last_two = json!({"items":[item("capacity-1"),item("capacity-2")]});
    assert_eq!(
        post(&browser, last_two.clone()).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(get(&browser, cookie).await, near_full);
    sqlx::query("DELETE FROM app.tasks WHERE owner_id=$1 AND title='briefing capacity fixture'")
        .bind(owner)
        .execute(db)
        .await
        .unwrap();
    counts(&browser, last_two, 2, 0).await;

    board = get(&browser, cookie).await;
    board = change(
        &browser,
        cookie,
        &board,
        json!({"type":"delete_group","id":group}),
    )
    .await;
    board = change(
        &browser,
        cookie,
        &board,
        json!({"type":"create_group","name":"이름 변경"}),
    )
    .await;
    counts(&browser, batch, 0, 3).await;
    assert_eq!(
        post(&browser, json!({"items":[item("after-group-delete")]}))
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(get(&browser, cookie).await, board);
    let replacement = board["groups"].as_array().unwrap().last().unwrap()["id"].clone();
    counts(
        &app(disabled, runtime, owner, &replacement),
        json!({"items":[item("after-group-delete")]}),
        1,
        0,
    )
    .await;

    let mut ordinary = task("기존 할 일", Value::Null, 0);
    ordinary["due_date"] = json!("2029-03-02");
    ordinary["action_url"] = json!(ACTION_URL);
    board = change(&browser, cookie, &get(&browser, cookie).await, ordinary).await;
    let ordinary = board["tasks"].as_array().unwrap().last().unwrap();
    assert_eq!(ordinary["due_date"], "2029-03-02");
    assert_eq!(ordinary["action_url"], ACTION_URL);
    assert_eq!(ordinary["action_label"], Value::Null);
    assert_eq!(ordinary["source_url"], Value::Null);
    let clear = json!({"type":"edit_task","id":ordinary["id"],"title":"기존 할 일","notes":"","group_id":null,"priority":0,"completed":false,"due_date":null,"action_url":null,"action_label":null});
    board = change(&browser, cookie, &board, clear).await;
    let ordinary = board["tasks"].as_array().unwrap().last().unwrap();
    assert_eq!(ordinary["action_url"], Value::Null);
    assert_eq!(ordinary["due_date"], Value::Null);

    for statement in [
        "DELETE FROM app.briefing_receipts",
        "UPDATE app.briefing_receipts SET external_id='rewritten'",
        "TRUNCATE app.briefing_receipts",
    ] {
        assert!(
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .execute(runtime)
                .await
                .is_err()
        );
    }
}
