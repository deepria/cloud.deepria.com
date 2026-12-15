use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{HeaderValue, header},
    middleware,
    response::Response,
    routing::{get, patch},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    AppState,
    auth::User,
    error::{Context, Error, ResultResponse},
};

const MAX_SAFE_BYTES: i64 = 9_007_199_254_740_991;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/admin/users", get(list_users))
        .route(
            "/api/admin/users/{id}/storage-limit",
            patch(update_limit).layer(DefaultBodyLimit::max(4096)),
        )
        .route("/api/admin/storage-limit-changes", get(list_changes))
        .layer(middleware::map_response(private_response))
}

async fn private_response(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    response
}

#[derive(Serialize, sqlx::FromRow)]
struct ManagedUser {
    id: Uuid,
    display_name: String,
    active: bool,
    is_admin: bool,
    storage_limit_bytes: Option<i64>,
    storage_limit_version: i64,
    used_bytes: i64,
    reserved_bytes: i64,
    file_count: i64,
}

const USERS_QUERY: &str = "SELECT u.id, u.display_name, u.active, u.is_admin,
    u.storage_limit_bytes, u.storage_limit_version,
    coalesce(sum(f.size_bytes) FILTER (WHERE (f.status = 'ready' OR (f.status = 'deleting' AND f.sha256 IS NOT NULL))), 0)::bigint AS used_bytes,
    coalesce(sum(f.size_bytes) FILTER (WHERE f.status <> 'cancelled'), 0)::bigint AS reserved_bytes,
    count(f.id) FILTER (WHERE f.status <> 'cancelled') AS file_count
    FROM app.users u LEFT JOIN app.files f ON f.owner_id = u.id
    WHERE ($1::uuid IS NULL OR u.id = $1) GROUP BY u.id ORDER BY u.display_name, u.id";

async fn list_users(
    State(state): State<AppState>,
    Extension(actor): Extension<User>,
    ctx: Context,
) -> ResultResponse {
    require_admin(&actor).map_err(|e| ctx.fail(e))?;
    let items = sqlx::query_as::<_, ManagedUser>(USERS_QUERY)
        .bind(None::<Uuid>)
        .fetch_all(&state.db)
        .await
        .map_err(|e| ctx.fail(e))?;
    Ok(Json(serde_json::json!({ "items": items })).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LimitChange {
    // Value is deliberately required: omitted is not equivalent to explicit null (unlimited).
    storage_limit_bytes: Value,
    version: i64,
}

impl LimitChange {
    fn limit(&self) -> Result<Option<i64>, Error> {
        if self.version < 1 {
            return Err(Error::Invalid);
        }
        if self.storage_limit_bytes.is_null() {
            return Ok(None);
        }
        self.storage_limit_bytes
            .as_i64()
            .filter(|n| (0..=MAX_SAFE_BYTES).contains(n))
            .map(Some)
            .ok_or(Error::Invalid)
    }
}

async fn update_limit(
    State(state): State<AppState>,
    Extension(actor): Extension<User>,
    Path(id): Path<Uuid>,
    ctx: Context,
    input: Result<Json<LimitChange>, JsonRejection>,
) -> ResultResponse {
    require_admin(&actor).map_err(|e| ctx.fail(e))?;
    let Json(input) = input.map_err(|e| ctx.fail(e))?;
    let limit = input.limit().map_err(|e| ctx.fail(e))?;
    let mut tx = state.db.begin().await.map_err(|e| ctx.fail(e))?;
    // Upload reservations lock the same user row, so quota edits and new uploads serialize.
    let current = sqlx::query_as::<_, (Option<i64>, i64)>(
        "SELECT storage_limit_bytes, storage_limit_version FROM app.users WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| ctx.fail(e))?
    .ok_or_else(|| ctx.fail(Error::UserMissing))?;
    if current.1 != input.version {
        return Err(ctx.fail(Error::StorageLimitConflict));
    }
    if current.0 != limit {
        sqlx::query("UPDATE app.users SET storage_limit_bytes = $2, storage_limit_version = storage_limit_version + 1 WHERE id = $1")
            .bind(id).bind(limit).execute(&mut *tx).await.map_err(|e| ctx.fail(e))?;
        sqlx::query("INSERT INTO app.storage_limit_changes (id, actor_id, user_id, previous_limit_bytes, new_limit_bytes, user_version) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(actor.id).bind(id).bind(current.0).bind(limit).bind(current.1 + 1)
            .execute(&mut *tx).await.map_err(|e| ctx.fail(e))?;
    }
    let user = sqlx::query_as::<_, ManagedUser>(USERS_QUERY)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| ctx.fail(e))?;
    tx.commit().await.map_err(|e| ctx.fail(e))?;
    Ok(Json(user).into_response())
}

#[derive(Serialize, sqlx::FromRow)]
struct Change {
    id: Uuid,
    actor_name: String,
    user_name: String,
    previous_limit_bytes: Option<i64>,
    new_limit_bytes: Option<i64>,
    user_version: i64,
    #[serde(with = "time::serde::rfc3339")]
    changed_at: OffsetDateTime,
}

async fn list_changes(
    State(state): State<AppState>,
    Extension(actor): Extension<User>,
    ctx: Context,
) -> ResultResponse {
    require_admin(&actor).map_err(|e| ctx.fail(e))?;
    let items = sqlx::query_as::<_, Change>(
        "SELECT c.id, a.display_name AS actor_name, u.display_name AS user_name,
         c.previous_limit_bytes, c.new_limit_bytes, c.user_version, c.changed_at
         FROM app.storage_limit_changes c JOIN app.users a ON a.id = c.actor_id
         JOIN app.users u ON u.id = c.user_id ORDER BY c.changed_at DESC, c.id DESC LIMIT 50",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|e| ctx.fail(e))?;
    Ok(Json(serde_json::json!({ "items": items })).into_response())
}

fn require_admin(user: &User) -> Result<(), Error> {
    if user.is_admin {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

pub(crate) async fn set_admin(
    db: &PgPool,
    subject: &str,
    enabled: bool,
) -> Result<Uuid, &'static str> {
    if subject.parse::<u64>().ok().filter(|id| *id > 0).is_none() {
        return Err("GitHub numeric ID is required");
    }
    sqlx::query_scalar::<_, Uuid>(
        "UPDATE app.users u SET is_admin = $2 FROM app.oauth_accounts a
         WHERE a.user_id = u.id AND a.provider = 'github' AND a.issuer = 'https://github.com'
         AND a.subject = $1 AND (NOT $2 OR u.active) RETURNING u.id",
    )
    .bind(subject)
    .bind(enabled)
    .fetch_optional(db)
    .await
    .map_err(|_| "administrator change failed")?
    .ok_or("approved GitHub account not found")
}

use axum::response::IntoResponse;
