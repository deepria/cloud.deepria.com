use super::{Browser, ORIGIN, json_body};
use axum::http::{Method, StatusCode};
use serde_json::json;
use sqlx::PgPool;
use std::{fs, path::PathBuf};
use uuid::Uuid;
struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("cloud-delete-db-{}", Uuid::new_v4()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
async fn state(db: &PgPool, id: Uuid) -> (String, bool) {
    sqlx::query_as("SELECT status,delete_error FROM app.files WHERE id=$1")
        .bind(id)
        .fetch_one(db)
        .await
        .unwrap()
}
async fn charge(browser: &Browser, a: &str) -> (i64, i64) {
    let j = json_body(
        browser
            .call(Method::GET, "/api/files/usage", a, None, None)
            .await,
        StatusCode::OK,
    )
    .await;
    (
        j["used_bytes"].as_i64().unwrap(),
        j["reserved_bytes"].as_i64().unwrap(),
    )
}
pub(super) async fn verify_deletion(
    browser: &Browser,
    db: &PgPool,
    a: &str,
    owner_a: Uuid,
    b: &str,
    owner_b: Uuid,
) {
    let root = Fixture::new();
    let ready = Uuid::new_v4();
    let failed = Uuid::new_v4();
    let other = Uuid::new_v4();
    let pending = Uuid::new_v4();
    let mut uploads = Vec::new();
    for (id, owner, status, size) in [
        (ready, owner_a, "ready", 12),
        (failed, owner_a, "failed", 8),
        (other, owner_b, "ready", 7),
        (pending, owner_a, "pending", 0),
    ] {
        let upload = Uuid::new_v4();
        uploads.push(upload);
        sqlx::query("INSERT INTO app.files(id,owner_id,reservation_key,original_name,size_bytes,status,sha256) VALUES($1,$2,$3,'delete fixture',$4,$5,$6)").bind(id).bind(owner).bind(Uuid::new_v4()).bind(size as i64).bind(status).bind(if status=="ready"{Some(vec![3u8;32])}else{None}).execute(db).await.unwrap();
        sqlx::query("INSERT INTO app.uploads(id,file_id) VALUES($1,$2)")
            .bind(upload)
            .bind(id)
            .execute(db)
            .await
            .unwrap();
        fs::write(root.0.join(upload.to_string()), vec![1u8; size]).unwrap();
        if status != "failed" {
            fs::write(root.0.join(format!("{upload}.info")), b"fixture metadata").unwrap();
        }
    }
    sqlx::query("UPDATE app.users SET storage_limit_bytes=20 WHERE id=$1")
        .bind(owner_a)
        .execute(db)
        .await
        .unwrap();
    let path = format!("/api/files/{ready}");
    assert_eq!(
        browser
            .call(Method::DELETE, &path, "", Some(ORIGIN), None)
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        browser
            .call(Method::DELETE, &path, b, Some(ORIGIN), None)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        browser
            .call(
                Method::DELETE,
                &path,
                a,
                Some("https://elsewhere.invalid"),
                None
            )
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        browser
            .call(Method::DELETE, &path, a, Some(ORIGIN), Some(json!({})))
            .await
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        browser
            .call(
                Method::DELETE,
                &format!("/api/files/{pending}"),
                a,
                Some(ORIGIN),
                None
            )
            .await
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(charge(browser, a).await, (12, 20));
    let (one, two) = tokio::join!(
        browser.call(Method::DELETE, &path, a, Some(ORIGIN), None),
        browser.call(Method::DELETE, &path, a, Some(ORIGIN), None)
    );
    assert_eq!(one.status(), StatusCode::ACCEPTED);
    assert_eq!(two.status(), StatusCode::ACCEPTED);
    assert_eq!(charge(browser, a).await, (12, 20));
    assert_eq!(state(db, ready).await, ("deleting".into(), false));
    assert_eq!(
        browser
            .call(Method::GET, &format!("{path}/content"), a, None, None)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    let quota = browser
        .call(
            Method::POST,
            "/api/files/uploads",
            a,
            Some(ORIGIN),
            Some(json!({"request_key":Uuid::new_v4(),"original_name":"blocked","size_bytes":1})),
        )
        .await;
    assert_eq!(quota.status(), StatusCode::CONFLICT);
    // Bad metadata is not traversed or recursively deleted; no early quota release.
    let info = root.0.join(format!("{}.info", uploads[0]));
    fs::remove_file(&info).unwrap();
    fs::create_dir(&info).unwrap();
    crate::file_deletion::scan(db, &root.0).await.unwrap();
    assert_eq!(state(db, ready).await, ("deleting".into(), true));
    assert!(root.0.join(uploads[0].to_string()).exists());
    assert_eq!(charge(browser, a).await, (12, 20));
    fs::remove_dir(&info).unwrap();
    fs::write(&info, b"recovered").unwrap();
    assert_eq!(
        browser
            .call(Method::DELETE, &path, a, Some(ORIGIN), None)
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    // Simulate DB failure after both unlinks: charge remains until a later commit.
    sqlx::query("CREATE FUNCTION app.fail_fixture_delete() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN IF OLD.status='deleting' AND NEW.status='cancelled' THEN RAISE EXCEPTION 'fixture commit failure'; END IF; RETURN NEW; END $$").execute(db).await.unwrap();
    sqlx::query("CREATE TRIGGER fail_fixture_delete BEFORE UPDATE ON app.files FOR EACH ROW EXECUTE FUNCTION app.fail_fixture_delete()").execute(db).await.unwrap();
    assert!(crate::file_deletion::scan(db, &root.0).await.is_err());
    assert!(!root.0.join(uploads[0].to_string()).exists());
    assert!(!info.exists());
    assert_eq!(charge(browser, a).await, (12, 20));
    assert_eq!(state(db, ready).await.0, "deleting");
    sqlx::query("DROP TRIGGER fail_fixture_delete ON app.files")
        .execute(db)
        .await
        .unwrap();
    sqlx::query("DROP FUNCTION app.fail_fixture_delete()")
        .execute(db)
        .await
        .unwrap();
    let (first, second) = tokio::join!(
        crate::file_deletion::scan(db, &root.0),
        crate::file_deletion::scan(db, &root.0)
    );
    first.unwrap();
    second.unwrap();
    assert_eq!(state(db, ready).await, ("cancelled".into(), false));
    assert_eq!(charge(browser, a).await, (0, 8));
    assert_eq!(
        browser
            .call(Method::DELETE, &path, a, Some(ORIGIN), None)
            .await
            .status(),
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        browser
            .call(Method::DELETE, &path, b, Some(ORIGIN), None)
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    // Worker can remove an orphaned failed body even if tusd metadata is missing.
    assert_eq!(
        browser
            .call(
                Method::DELETE,
                &format!("/api/files/{failed}"),
                a,
                Some(ORIGIN),
                None
            )
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    crate::file_deletion::scan(db, &root.0).await.unwrap();
    assert_eq!(charge(browser, a).await, (0, 0));
    assert!(!root.0.join(uploads[1].to_string()).exists());
    assert!(root.0.join(uploads[2].to_string()).exists());
    assert_eq!(state(db, other).await.0, "ready");
    let capacity = browser
        .call(
            Method::POST,
            "/api/files/uploads",
            a,
            Some(ORIGIN),
            Some(json!({"request_key":Uuid::new_v4(),"original_name":"reclaimed","size_bytes":20})),
        )
        .await;
    let created = json_body(capacity, StatusCode::CREATED).await;
    let new_id: Uuid = created["file_id"].as_str().unwrap().parse().unwrap();
    sqlx::query("DELETE FROM app.files WHERE id=ANY($1)")
        .bind(&[ready, failed, other, pending, new_id][..])
        .execute(db)
        .await
        .unwrap();
    sqlx::query("UPDATE app.users SET storage_limit_bytes=NULL WHERE id=$1")
        .bind(owner_a)
        .execute(db)
        .await
        .unwrap();
}

pub(super) async fn verify_runtime_deletion(
    browser: &Browser,
    root_db: &PgPool,
    runtime: &PgPool,
    cookie: &str,
    reserved: serde_json::Value,
) {
    let file: Uuid = reserved["file_id"].as_str().unwrap().parse().unwrap();
    let upload: Uuid = reserved["upload_id"].as_str().unwrap().parse().unwrap();
    sqlx::query("UPDATE app.files SET status='ready',sha256=$2 WHERE id=$1")
        .bind(file)
        .bind(vec![4u8; 32])
        .execute(root_db)
        .await
        .unwrap();
    let root = Fixture::new();
    fs::write(root.0.join(upload.to_string()), b"synthetic runtime file").unwrap();
    assert_eq!(
        browser
            .call(
                Method::DELETE,
                &format!("/api/files/{file}"),
                cookie,
                Some(ORIGIN),
                None
            )
            .await
            .status(),
        StatusCode::ACCEPTED
    );
    crate::file_deletion::scan(runtime, &root.0).await.unwrap();
    assert_eq!(state(root_db, file).await.0, "cancelled");
    assert!(!root.0.join(upload.to_string()).exists());
}
