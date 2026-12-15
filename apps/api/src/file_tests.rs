use super::{Browser, ORIGIN, json_body};
use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

pub(super) async fn verify_file_listing(
    browser: &Browser,
    db: &PgPool,
    a: &str,
    owner_a: Uuid,
    b: &str,
    owner_b: Uuid,
) {
    for path in ["/api/files", "/api/files/usage"] {
        assert_eq!(
            browser
                .call(Method::GET, path, "", None, None)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let mut ids = Vec::new();
    for i in 0..34 {
        let id = Uuid::new_v4();
        ids.push(id);
        sqlx::query("INSERT INTO app.files (id,owner_id,reservation_key,original_name,size_bytes,status,sha256,created_at) VALUES ($1,$2,$3,$4,12,$5,$6,'2026-12-15T00:00:00Z')")
            .bind(id).bind(owner_a).bind(Uuid::new_v4()).bind(format!("목록 시험 {i}.bin"))
            .bind(if i==0 {"cancelled"} else if i==1 {"ready"} else {"pending"})
            .bind(if i==1 {Some(vec![7_u8;32])} else {None})
            .execute(db).await.unwrap();
        sqlx::query("INSERT INTO app.uploads (id,file_id) VALUES ($1,$2)")
            .bind(Uuid::new_v4())
            .bind(id)
            .execute(db)
            .await
            .unwrap();
    }
    let mut seen = Vec::new();
    let mut path = "/api/files".to_owned();
    loop {
        let response = browser.call(Method::GET, &path, a, None, None).await;
        assert_eq!(response.headers()["cache-control"], "private, no-store");
        let body = json_body(response, StatusCode::OK).await;
        assert!(body["items"].as_array().unwrap().len() <= 30);
        for item in body["items"].as_array().unwrap() {
            let id: Uuid = item["id"].as_str().unwrap().parse().unwrap();
            assert!(!seen.contains(&id));
            assert_ne!(id, ids[0]);
            assert!(item["upload_id"].is_string());
            assert!(item["created_at"].is_string());
            seen.push(id);
        }
        let Some(cursor) = body["next_cursor"].as_str() else {
            break;
        };
        path = format!("/api/files?cursor={cursor}");
    }
    for id in &ids[1..] {
        assert!(seen.contains(id));
    }
    let list_b = json_body(
        browser.call(Method::GET, "/api/files", b, None, None).await,
        StatusCode::OK,
    )
    .await;
    assert!(
        !list_b["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| ids.iter().any(|id| f["id"] == id.to_string()))
    );
    for id in [ids[0], Uuid::new_v4()] {
        assert_eq!(
            browser
                .call(Method::GET, &format!("/api/files/{id}"), a, None, None)
                .await
                .status(),
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        browser
            .call(
                Method::GET,
                &format!("/api/files/{}", ids[1]),
                b,
                None,
                None
            )
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let detail = json_body(
        browser
            .call(
                Method::GET,
                &format!("/api/files/{}", ids[1]),
                a,
                None,
                None,
            )
            .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(detail["status"], "ready");
    for invalid in [
        "/api/files?cursor=invalid",
        "/api/files?owner_id=another",
        "/api/files?cursor=%%",
    ] {
        assert_eq!(
            browser
                .call(Method::GET, invalid, a, None, None)
                .await
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
    }
    let usage = json_body(
        browser
            .call(Method::GET, "/api/files/usage", a, None, None)
            .await,
        StatusCode::OK,
    )
    .await;
    let (used,reserved,count)=sqlx::query_as::<_,(i64,i64,i64)>("SELECT coalesce(sum(size_bytes) FILTER (WHERE status='ready'),0)::bigint, coalesce(sum(size_bytes) FILTER (WHERE status<>'cancelled'),0)::bigint,count(*) FILTER (WHERE status<>'cancelled') FROM app.files WHERE owner_id=$1").bind(owner_a).fetch_one(db).await.unwrap();
    assert_eq!(usage["used_bytes"], used);
    assert_eq!(usage["reserved_bytes"], reserved);
    assert_eq!(usage["file_count"], count);
    let usage_b = json_body(
        browser
            .call(Method::GET, "/api/files/usage", b, None, None)
            .await,
        StatusCode::OK,
    )
    .await;
    let count_b = sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM app.files WHERE owner_id=$1 AND status<>'cancelled'",
    )
    .bind(owner_b)
    .fetch_one(db)
    .await
    .unwrap();
    assert_eq!(usage_b["file_count"], count_b);
    assert_eq!(
        browser
            .call(Method::POST, "/api/files", a, Some(ORIGIN), Some(json!({})))
            .await
            .status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
    sqlx::query("DELETE FROM app.files WHERE id=ANY($1)")
        .bind(&ids)
        .execute(db)
        .await
        .unwrap();
}
