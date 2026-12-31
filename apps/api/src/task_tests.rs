#[path = "briefing_tests.rs"]
mod briefing_tests;

use super::{AppState, Auth, Browser, ORIGIN, json_body, router};
use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;
const ACTIONS: &str = "/api/tasks/actions";
fn command(version: i64, action: Value) -> Value {
    json!({"request_key":Uuid::new_v4(),"version":version,"action":action})
}
async fn send(b: &Browser, cookie: &str, input: Value) -> axum::response::Response {
    b.call(Method::POST, ACTIONS, cookie, Some(ORIGIN), Some(input))
        .await
}
async fn get(b: &Browser, cookie: &str) -> Value {
    json_body(
        b.call(Method::GET, "/api/tasks", cookie, None, None).await,
        StatusCode::OK,
    )
    .await
}
async fn change(b: &Browser, cookie: &str, board: &Value, action: Value) -> Value {
    json_body(
        send(
            b,
            cookie,
            command(board["version"].as_i64().unwrap(), action),
        )
        .await,
        StatusCode::OK,
    )
    .await
}
fn task(title: &str, group: Value, priority: i16) -> Value {
    json!({"type":"create_task","title":title,"notes":"상세\n두 번째 줄","group_id":group,"priority":priority})
}

pub(super) async fn verify_tasks(
    browser: &Browser,
    db: &PgPool,
    a: &str,
    owner_a: Uuid,
    b: &str,
    owner_b: Uuid,
) {
    assert_eq!(
        browser
            .call(Method::GET, "/api/tasks", "", None, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(
            browser,
            "",
            command(1, json!({"type":"create_group","name":"A"}))
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        browser
            .call(
                Method::POST,
                ACTIONS,
                a,
                Some("https://unrelated.invalid"),
                Some(command(1, json!({"type":"create_group","name":"A"})))
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    let response = browser.call(Method::GET, "/api/tasks", a, None, None).await;
    assert_eq!(response.headers()["cache-control"], "private, no-store");
    let mut board = json_body(response, StatusCode::OK).await;
    assert_eq!(board, json!({"version":1,"tasks":[],"groups":[]}));
    let create_group = command(1, json!({"type":"create_group","name":"업무"}));
    board = json_body(send(browser, a, create_group.clone()).await, StatusCode::OK).await;
    let group = board["groups"][0]["id"].clone();
    assert_eq!(
        json_body(send(browser, a, create_group.clone()).await, StatusCode::OK).await["version"],
        2
    );
    let mut changed = create_group.clone();
    changed["action"]["name"] = json!("다른 입력");
    assert_eq!(
        send(browser, a, changed).await.status(),
        StatusCode::CONFLICT
    );
    let mut other = get(browser, b).await;
    other = change(
        browser,
        b,
        &other,
        json!({"type":"create_group","name":"타인 그룹"}),
    )
    .await;
    let other_group = other["groups"][0]["id"].clone();
    assert_eq!(
        send(
            browser,
            a,
            command(2, task("외부 그룹", other_group.clone(), 0))
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    let first_command = command(2, task("첫 할 일", group.clone(), 1));
    board = json_body(
        send(browser, a, first_command.clone()).await,
        StatusCode::OK,
    )
    .await;
    let first = board["tasks"][0]["id"].clone();
    board = change(browser, a, &board, task("두 번째", Value::Null, 3)).await;
    let second = board["tasks"][1]["id"].clone();
    board = change(
        browser,
        a,
        &board,
        json!({"type":"rename_group","id":group,"name":"프로젝트"}),
    )
    .await;
    board=change(browser,a,&board,json!({"type":"edit_task","id":first,"title":"수정한 제목","notes":"수정 내용","group_id":group,"priority":2,"completed":false})).await;
    assert_eq!(board["tasks"][0]["title"], "수정한 제목");
    assert_eq!(board["tasks"][0]["priority"], 2);
    let complete = command(
        board["version"].as_i64().unwrap(),
        json!({"type":"complete_task","id":first,"completed":true}),
    );
    board = json_body(send(browser, a, complete.clone()).await, StatusCode::OK).await;
    assert_eq!(board["tasks"][0]["completed"], true);
    assert_eq!(
        json_body(send(browser, a, complete.clone()).await, StatusCode::OK).await["version"],
        board["version"]
    );
    let mut stale = complete.clone();
    stale["request_key"] = json!(Uuid::new_v4());
    stale["action"]["completed"] = json!(false);
    assert_eq!(send(browser, a, stale).await.status(), StatusCode::CONFLICT);
    board = change(
        browser,
        a,
        &board,
        json!({"type":"order_tasks","ids":[second,first]}),
    )
    .await;
    assert_eq!(board["tasks"][0]["id"], second);
    for ids in [
        json!([first]),
        json!([first, first]),
        json!([first, Uuid::new_v4()]),
    ] {
        assert_eq!(
            send(
                browser,
                a,
                command(
                    board["version"].as_i64().unwrap(),
                    json!({"type":"order_tasks","ids":ids})
                )
            )
            .await
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    for action in [
        task("", Value::Null, 0),
        task("x", Value::Null, 4),
        task("x\0", Value::Null, 0),
        json!({"type":"create_group","name":" "}),
        json!({"type":"create_task","title":"x","notes":"a".repeat(2001),"priority":0}),
        json!({"type":"create_group","name":"a","owner_id":owner_b}),
    ] {
        assert_eq!(
            send(
                browser,
                a,
                command(board["version"].as_i64().unwrap(), action)
            )
            .await
            .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let mut injected = command(
        board["version"].as_i64().unwrap(),
        task("test", Value::Null, 0),
    );
    injected["owner_id"] = json!(owner_b);
    assert_eq!(
        send(browser, a, injected).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        send(browser, a, command(0, task("test", Value::Null, 0)))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let huge = command(
        board["version"].as_i64().unwrap(),
        task(&"x".repeat(140 * 1024), Value::Null, 0),
    );
    assert_eq!(
        send(browser, a, huge).await.status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    for action in [
        json!({"type":"delete_task","id":first}),
        json!({"type":"complete_task","id":first,"completed":false}),
        json!({"type":"rename_group","id":group,"name":"外部"}),
        json!({"type":"delete_group","id":group}),
    ] {
        assert_eq!(
            send(
                browser,
                b,
                command(other["version"].as_i64().unwrap(), action)
            )
            .await
            .status(),
            StatusCode::NOT_FOUND
        );
    }
    assert!(
        get(browser, b).await["tasks"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // Composite FK is a second barrier against cross-owner classification.
    let fk = sqlx::query(
        "INSERT INTO app.tasks(id,owner_id,group_id,title,position) VALUES($1,$2,$3,'blocked',0)",
    )
    .bind(Uuid::new_v4())
    .bind(owner_a)
    .bind(other_group.as_str().unwrap().parse::<Uuid>().unwrap())
    .execute(db)
    .await;
    assert!(fk.is_err());
    board = change(
        browser,
        a,
        &board,
        json!({"type":"create_group","name":"개인"}),
    )
    .await;
    let group2 = board["groups"][1]["id"].clone();
    board = change(
        browser,
        a,
        &board,
        json!({"type":"order_groups","ids":[group2,group]}),
    )
    .await;
    assert_eq!(board["groups"][0]["id"], group2);
    board = change(
        browser,
        a,
        &board,
        json!({"type":"delete_group","id":group}),
    )
    .await;
    assert_eq!(board["tasks"].as_array().unwrap().len(), 2);
    assert!(
        board["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["group_id"].is_null())
    );
    let replay = json_body(send(browser, a, create_group.clone()).await, StatusCode::OK).await;
    assert_eq!(replay["groups"].as_array().unwrap().len(), 1);
    assert_eq!(replay["groups"][0]["id"], group2);
    board = change(browser, a, &board, json!({"type":"delete_task","id":first})).await;
    let replay = json_body(send(browser, a, first_command).await, StatusCode::OK).await;
    assert_eq!(replay["tasks"].as_array().unwrap().len(), 1);
    let version = board["version"].as_i64().unwrap();
    let (one, two) = tokio::join!(
        send(browser, a, command(version, task("경쟁 A", Value::Null, 0))),
        send(browser, a, command(version, task("경쟁 B", Value::Null, 0)))
    );
    assert!(
        (one.status() == StatusCode::OK && two.status() == StatusCode::CONFLICT)
            || (one.status() == StatusCode::CONFLICT && two.status() == StatusCode::OK)
    );
    board = get(browser, a).await;
    assert_eq!(board["version"], version + 1);
    let same = command(
        board["version"].as_i64().unwrap(),
        task("중복 재시도", Value::Null, 0),
    );
    let (one, two) = tokio::join!(send(browser, a, same.clone()), send(browser, a, same));
    assert_eq!(one.status(), StatusCode::OK);
    assert_eq!(two.status(), StatusCode::OK);
    board = get(browser, a).await;
    assert_eq!(board["tasks"].as_array().unwrap().len(), 3);
    // Creation capacity is bounded before accepting data; failed requests do not bump the version.
    sqlx::query("INSERT INTO app.tasks(id,owner_id,title,position) SELECT gen_random_uuid(),$1,'capacity fixture',10000+n FROM generate_series(1,997) n").bind(owner_a).execute(db).await.unwrap();
    let denied = json_body(
        send(
            browser,
            a,
            command(
                board["version"].as_i64().unwrap(),
                task("limit", Value::Null, 0),
            ),
        )
        .await,
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    assert_eq!(denied["error"]["code"], "task_capacity");
    sqlx::query("DELETE FROM app.tasks WHERE owner_id=$1 AND title='capacity fixture'")
        .bind(owner_a)
        .execute(db)
        .await
        .unwrap();
    verify_runtime(browser, db, b, owner_b, a).await;
    // User cascade must also work with grouped tasks and request-log rows present.
    let cascade = Uuid::new_v4();
    let cascade_group = Uuid::new_v4();
    sqlx::query("INSERT INTO app.users(id,display_name) VALUES($1,'cascade fixture')")
        .bind(cascade)
        .execute(db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO app.task_groups(id,owner_id,name,position) VALUES($1,$2,'cascade',0)")
        .bind(cascade_group)
        .bind(cascade)
        .execute(db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO app.tasks(id,owner_id,group_id,title,position) VALUES($1,$2,$3,'cascade',0)",
    )
    .bind(Uuid::new_v4())
    .bind(cascade)
    .bind(cascade_group)
    .execute(db)
    .await
    .unwrap();
    sqlx::query("DELETE FROM app.users WHERE id=$1")
        .bind(cascade)
        .execute(db)
        .await
        .unwrap();
    for query in [
        "DELETE FROM app.tasks WHERE owner_id=ANY($1)",
        "DELETE FROM app.task_groups WHERE owner_id=ANY($1)",
        "DELETE FROM app.task_requests WHERE owner_id=ANY($1)",
        "DELETE FROM app.task_boards WHERE owner_id=ANY($1)",
    ] {
        sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(&[owner_a, owner_b][..])
            .execute(db)
            .await
            .unwrap();
    }
}

async fn verify_runtime(browser: &Browser, db: &PgPool, cookie: &str, owner: Uuid, other: &str) {
    let role = format!("cloud_tasks_test_{}", Uuid::new_v4().simple());
    for statement in [
        format!("CREATE ROLE {role} NOLOGIN"),
        format!("GRANT USAGE ON SCHEMA app TO {role}"),
        format!("GRANT SELECT ON app.users,app.sessions TO {role}"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(db)
            .await
            .unwrap();
    }
    let grants = include_str!("../../../deploy/task-grants.sql").replace("cloud_stage_api", &role);
    sqlx::raw_sql(sqlx::AssertSqlSafe(grants))
        .execute(db)
        .await
        .unwrap();
    let setter = format!("SET ROLE {role}");
    let runtime = PgPoolOptions::new()
        .max_connections(2)
        .after_connect(move |c, _| {
            let s = setter.clone();
            Box::pin(async move {
                sqlx::query(sqlx::AssertSqlSafe(s)).execute(c).await?;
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
    let mut board = get(&low, cookie).await;
    board = change(&low, cookie, &board, task("권한 시험", Value::Null, 1)).await;
    let id = board["tasks"][0]["id"].clone();
    board = change(
        &low,
        cookie,
        &board,
        json!({"type":"complete_task","id":id,"completed":true}),
    )
    .await;
    board = change(&low, cookie, &board, json!({"type":"delete_task","id":id})).await;
    assert!(board["tasks"].as_array().unwrap().is_empty());
    assert!(
        sqlx::query("UPDATE app.users SET is_admin=true WHERE id=$1")
            .bind(owner)
            .execute(&runtime)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM app.task_requests WHERE owner_id=$1")
            .bind(owner)
            .execute(&runtime)
            .await
            .is_err()
    );
    let grants =
        include_str!("../../../deploy/briefing-grants.sql").replace("cloud_stage_api", &role);
    sqlx::raw_sql(sqlx::AssertSqlSafe(grants))
        .execute(db)
        .await
        .unwrap();
    briefing_tests::verify_briefings(&low, db, &runtime, cookie, owner, other).await;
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
