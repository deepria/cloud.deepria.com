use super::*;
use crate::admin;
use sqlx::postgres::PgPoolOptions;

const USERS: &str = "/api/admin/users";

async fn change(
    browser: &Browser,
    cookie: &str,
    user: Uuid,
    limit: Value,
    version: i64,
) -> Response {
    browser
        .call(
            Method::PATCH,
            &format!("{USERS}/{user}/storage-limit"),
            cookie,
            Some(ORIGIN),
            Some(json!({"storage_limit_bytes": limit, "version": version})),
        )
        .await
}

async fn reserve_bytes(browser: &Browser, cookie: &str, key: Uuid, size: i64) -> Response {
    browser
        .call(
            Method::POST,
            "/api/files/uploads",
            cookie,
            Some(ORIGIN),
            Some(
                json!({"request_key": key, "original_name": "quota-test.bin", "size_bytes": size}),
            ),
        )
        .await
}

pub(super) async fn verify_admin_storage(
    browser: &Browser,
    db: &PgPool,
    a: &str,
    owner_a: Uuid,
    b: &str,
    owner_b: Uuid,
) {
    // Only the synthetic accounts in this fresh cloud_test database are reset.
    sqlx::query("DELETE FROM app.files WHERE owner_id IN ($1,$2)")
        .bind(owner_a)
        .bind(owner_b)
        .execute(db)
        .await
        .unwrap();
    assert_eq!(
        browser
            .call(Method::GET, USERS, "", None, None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        browser
            .call(Method::GET, USERS, a, None, None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        change(browser, b, owner_b, Value::Null, 1).await.status(),
        StatusCode::FORBIDDEN
    );
    assert!(admin::set_admin(db, "0", true).await.is_err());
    assert!(admin::set_admin(db, "99999999", true).await.is_err());
    assert_eq!(admin::set_admin(db, "1101", true).await.unwrap(), owner_a);
    let me = json_body(
        browser.call(Method::GET, "/api/me", a, None, None).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(me["is_admin"], true);
    let response = browser.call(Method::GET, USERS, a, None, None).await;
    assert_eq!(
        response.headers()[header::CACHE_CONTROL],
        "private, no-store"
    );
    let listed = json_body(response, StatusCode::OK).await;
    assert_eq!(listed["items"].as_array().unwrap().len(), 2);
    assert!(
        listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|u| u["storage_limit_bytes"].is_null())
    );

    let initial = json_body(
        change(browser, a, owner_b, json!(10), 1).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(initial["storage_limit_bytes"], 10);
    assert_eq!(initial["storage_limit_version"], 2);
    let stale = json_body(
        change(browser, a, owner_b, json!(20), 1).await,
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(stale["error"]["code"], "storage_limit_conflict");
    let absent = Uuid::new_v4();
    assert_eq!(
        change(browser, a, absent, Value::Null, 1).await.status(),
        StatusCode::NOT_FOUND
    );
    for value in [
        json!(-1),
        json!(1.5),
        json!("10"),
        json!(true),
        json!(9_007_199_254_740_992_i64),
    ] {
        assert_eq!(
            change(browser, a, owner_b, value, 2).await.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        change(browser, a, owner_b, json!(10), 0).await.status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    for body in [
        json!({"version":2}),
        json!({"version":2,"storage_limit_bytes":10,"is_admin":true}),
    ] {
        assert_eq!(
            browser
                .call(
                    Method::PATCH,
                    &format!("{USERS}/{owner_b}/storage-limit"),
                    a,
                    Some(ORIGIN),
                    Some(body)
                )
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    assert_eq!(
        browser
            .call(
                Method::PATCH,
                &format!("{USERS}/{owner_b}/storage-limit"),
                a,
                Some("https://wrong.example.invalid"),
                Some(json!({"version":2,"storage_limit_bytes":20}))
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        browser
            .call(
                Method::GET,
                "/api/admin/storage-limit-changes",
                b,
                None,
                None
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );

    let first_key = Uuid::new_v4();
    let first = json_body(
        reserve_bytes(browser, b, first_key, 6).await,
        StatusCode::CREATED,
    )
    .await;
    let lower = json_body(
        change(browser, a, owner_b, json!(4), 2).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(lower["reserved_bytes"], 6);
    let retry = json_body(
        reserve_bytes(browser, b, first_key, 6).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(retry["file_id"], first["file_id"]);
    let exceeded = json_body(
        reserve_bytes(browser, b, Uuid::new_v4(), 1).await,
        StatusCode::CONFLICT,
    )
    .await;
    assert_eq!(exceeded["error"]["code"], "storage_quota_exceeded");
    json_body(
        change(browser, a, owner_b, json!(10), 3).await,
        StatusCode::OK,
    )
    .await;
    let keys = [Uuid::new_v4(), Uuid::new_v4()];
    let (one, two) = tokio::join!(
        reserve_bytes(browser, b, keys[0], 4),
        reserve_bytes(browser, b, keys[1], 4)
    );
    let (success, rejected, winning_key) = if one.status() == StatusCode::CREATED {
        (one, two, keys[0])
    } else {
        (two, one, keys[1])
    };
    let winner = json_body(success, StatusCode::CREATED).await;
    assert_eq!(rejected.status(), StatusCode::CONFLICT);
    let total = sqlx::query_scalar::<_, i64>(
        "SELECT sum(size_bytes)::bigint FROM app.files WHERE owner_id=$1",
    )
    .bind(owner_b)
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(
        total, 10,
        "concurrent reservations must not overcommit quota"
    );
    // Reservations made by another owner do not consume B's quota.
    json_body(
        reserve_bytes(browser, a, Uuid::new_v4(), 20).await,
        StatusCode::CREATED,
    )
    .await;
    // Mimic a confirmed cancellation; failed files still consume space until removed.
    let first_id = Uuid::parse_str(first["file_id"].as_str().unwrap()).unwrap();
    let winner_id = Uuid::parse_str(winner["file_id"].as_str().unwrap()).unwrap();
    sqlx::query("UPDATE app.files SET status='cancelled' WHERE id=$1")
        .bind(first_id)
        .execute(db)
        .await
        .unwrap();
    let failed = json_body(
        reserve_bytes(browser, b, Uuid::new_v4(), 6).await,
        StatusCode::CREATED,
    )
    .await;
    sqlx::query("UPDATE app.files SET status='failed' WHERE id=$1")
        .bind(Uuid::parse_str(failed["file_id"].as_str().unwrap()).unwrap())
        .execute(db)
        .await
        .unwrap();
    assert_eq!(
        reserve_bytes(browser, b, Uuid::new_v4(), 1).await.status(),
        StatusCode::CONFLICT
    );
    sqlx::query(
        "UPDATE app.files SET status='ready',sha256=decode(repeat('aa',32),'hex') WHERE id=$1",
    )
    .bind(winner_id)
    .execute(db)
    .await
    .unwrap();
    let paused = json_body(
        change(browser, a, owner_b, json!(0), 4).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(paused["reserved_bytes"], 10);
    assert_eq!(paused["used_bytes"], 4);
    assert_eq!(paused["file_count"], 2);
    assert_eq!(
        reserve_bytes(browser, b, Uuid::new_v4(), 0).await.status(),
        StatusCode::CONFLICT
    );
    json_body(
        reserve_bytes(browser, b, winning_key, 4).await,
        StatusCode::OK,
    )
    .await;
    let unlimited = json_body(
        change(browser, a, owner_b, Value::Null, 5).await,
        StatusCode::OK,
    )
    .await;
    assert!(unlimited["storage_limit_bytes"].is_null());
    json_body(
        reserve_bytes(browser, b, Uuid::new_v4(), crate::uploads::MAX_FILE_SIZE).await,
        StatusCode::CREATED,
    )
    .await;
    assert_eq!(
        reserve_bytes(
            browser,
            b,
            Uuid::new_v4(),
            crate::uploads::MAX_FILE_SIZE + 1
        )
        .await
        .status(),
        StatusCode::PAYLOAD_TOO_LARGE
    );
    // Unchanged saves do not create history or advance the version.
    let unchanged = json_body(
        change(browser, a, owner_b, Value::Null, 6).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(unchanged["storage_limit_version"], 6);
    let history = json_body(
        browser
            .call(
                Method::GET,
                "/api/admin/storage-limit-changes",
                a,
                None,
                None,
            )
            .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(history["items"].as_array().unwrap().len(), 5);
    assert_eq!(history["items"][0]["actor_name"], "Account A");
    assert_eq!(history["items"][0]["user_name"], "Account B");
    let (one, two) = tokio::join!(
        change(browser, a, owner_b, json!(1000), 6),
        change(browser, a, owner_b, json!(2000), 6)
    );
    let mut statuses = [one.status().as_u16(), two.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 409]);

    sqlx::query("DELETE FROM app.files WHERE owner_id IN ($1,$2)")
        .bind(owner_a)
        .bind(owner_b)
        .execute(db)
        .await
        .unwrap();
    sqlx::query("UPDATE app.users SET storage_limit_bytes=NULL WHERE id=$1")
        .bind(owner_b)
        .execute(db)
        .await
        .unwrap();
    verify_runtime_grants(browser, db, a, owner_a, b, owner_b).await;
    assert_eq!(admin::set_admin(db, "1101", false).await.unwrap(), owner_a);
    assert_eq!(
        browser
            .call(Method::GET, USERS, a, None, None)
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    sqlx::query("DELETE FROM app.files WHERE owner_id=$1")
        .bind(owner_b)
        .execute(db)
        .await
        .unwrap();
    sqlx::query("UPDATE app.users SET storage_limit_bytes=NULL WHERE id=$1")
        .bind(owner_b)
        .execute(db)
        .await
        .unwrap();
}

async fn verify_runtime_grants(
    browser: &Browser,
    db: &PgPool,
    a: &str,
    owner_a: Uuid,
    b: &str,
    owner_b: Uuid,
) {
    // This identifier is generated solely from a UUID, never request data.
    let role = format!("cloud_storage_test_{}", Uuid::new_v4().simple());
    for query in [
        format!("CREATE ROLE {role} NOLOGIN"),
        format!("GRANT USAGE ON SCHEMA app,public TO {role}"),
        format!("GRANT SELECT ON app.users,public._sqlx_migrations TO {role}"),
        format!("GRANT UPDATE(storage_limit_bytes,storage_limit_version) ON app.users TO {role}"),
        format!(
            "GRANT SELECT,INSERT,UPDATE ON app.files,app.uploads,app.file_folder_boards TO {role}"
        ),
        format!("GRANT SELECT ON app.file_folders TO {role}"),
        format!("GRANT SELECT,INSERT,UPDATE,DELETE ON app.sessions TO {role}"),
        format!("GRANT SELECT,INSERT ON app.storage_limit_changes TO {role}"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(query))
            .execute(db)
            .await
            .unwrap();
    }
    let set_role = format!("SET ROLE {role}");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .after_connect(move |connection, _| {
            let query = set_role.clone();
            Box::pin(async move {
                sqlx::query(sqlx::AssertSqlSafe(query))
                    .execute(&mut *connection)
                    .await?;
                Ok(())
            })
        })
        .connect(&std::env::var("TEST_DATABASE_URL").unwrap())
        .await
        .unwrap();
    let low = Browser {
        app: router(AppState {
            db: pool.clone(),
            auth: Auth::new(ORIGIN.into()).unwrap(),
            tus: None,
            briefings: None,
        }),
        provider: browser.provider.clone(),
    };
    let listed = json_body(
        low.call(Method::GET, USERS, a, None, None).await,
        StatusCode::OK,
    )
    .await;
    let target = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == owner_b.to_string())
        .unwrap();
    let version = target["storage_limit_version"].as_i64().unwrap();
    json_body(
        change(&low, a, owner_b, json!(1024), version).await,
        StatusCode::OK,
    )
    .await;
    let reserved = json_body(
        reserve_bytes(&low, b, Uuid::new_v4(), 512).await,
        StatusCode::CREATED,
    )
    .await;
    super::file_deletion_tests::verify_runtime_deletion(&low, db, &pool, b, reserved).await;
    assert!(
        sqlx::query("UPDATE app.users SET is_admin=true WHERE id=$1")
            .bind(owner_b)
            .execute(&pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE app.users SET active=false WHERE id=$1")
            .bind(owner_b)
            .execute(&pool)
            .await
            .is_err()
    );
    admin::set_admin(db, "1101", false).await.unwrap();
    assert_eq!(
        low.call(Method::GET, USERS, a, None, None).await.status(),
        StatusCode::FORBIDDEN
    );
    admin::set_admin(db, "1101", true).await.unwrap();
    assert_eq!(
        json_body(
            low.call(Method::GET, "/api/me", a, None, None).await,
            StatusCode::OK
        )
        .await["id"],
        owner_a.to_string()
    );
    pool.close().await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP OWNED BY {role}")))
        .execute(db)
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP ROLE {role}")))
        .execute(db)
        .await
        .unwrap();
}
