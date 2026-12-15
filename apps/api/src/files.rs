use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{HeaderValue, header},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    AppState,
    auth::User,
    error::{Context, Error, ResultResponse},
};

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/files", get(list))
        .route("/api/files/usage", get(usage))
        .route("/api/files/{id}", get(read))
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
struct File {
    id: Uuid,
    upload_id: Uuid,
    original_name: String,
    size_bytes: i64,
    status: String,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PageQuery {
    cursor: Option<String>,
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> ResultResponse {
    let Query(query) = query.map_err(|_| ctx.fail(Error::Invalid))?;
    let cursor = if let Some(cursor) = query.cursor {
        Some(
            (|| {
                if cursor.len() > 80 {
                    return None;
                }
                let decoded = URL_SAFE_NO_PAD.decode(cursor).ok()?;
                let (stamp, id) = std::str::from_utf8(&decoded).ok()?.split_once(':')?;
                Some((
                    OffsetDateTime::from_unix_timestamp_nanos(
                        i128::from(stamp.parse::<i64>().ok()?) * 1000,
                    )
                    .ok()?,
                    id.parse::<Uuid>().ok()?,
                ))
            })()
            .ok_or_else(|| ctx.fail(Error::Invalid))?,
        )
    } else {
        None
    };
    let mut items = sqlx::query_as::<_, File>("SELECT f.id, u.id AS upload_id, f.original_name, f.size_bytes, f.status, f.created_at FROM app.files f JOIN app.uploads u ON u.file_id = f.id WHERE f.owner_id = $1 AND f.status <> 'cancelled' AND ($2::timestamptz IS NULL OR (f.created_at, f.id) < ($2, $3)) ORDER BY f.created_at DESC, f.id DESC LIMIT 31")
        .bind(user.id).bind(cursor.map(|c| c.0)).bind(cursor.map(|c| c.1))
        .fetch_all(&state.db).await.map_err(|e| ctx.fail(e))?;
    let next_cursor = if items.len() > 30 {
        items.pop();
        items.last().map(|f| {
            URL_SAFE_NO_PAD.encode(format!(
                "{}:{}",
                f.created_at.unix_timestamp_nanos() / 1000,
                f.id
            ))
        })
    } else {
        None
    };
    Ok(Json(serde_json::json!({"items":items,"next_cursor":next_cursor})).into_response())
}

async fn read(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
    Path(id): Path<Uuid>,
) -> ResultResponse {
    let file = sqlx::query_as::<_, File>("SELECT f.id, u.id AS upload_id, f.original_name, f.size_bytes, f.status, f.created_at FROM app.files f JOIN app.uploads u ON u.file_id = f.id WHERE f.id = $1 AND f.owner_id = $2 AND f.status <> 'cancelled'")
    .bind(id)
    .bind(user.id)
    .fetch_optional(&state.db)
    .await
    .map_err(|e| ctx.fail(e))?
    .ok_or_else(|| ctx.fail(Error::FileMissing))?;
    Ok(Json(file).into_response())
}

#[derive(Serialize, sqlx::FromRow)]
struct Usage {
    storage_limit_bytes: Option<i64>,
    used_bytes: i64,
    reserved_bytes: i64,
    file_count: i64,
}

async fn usage(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
) -> ResultResponse {
    let usage = sqlx::query_as::<_, Usage>("SELECT u.storage_limit_bytes, coalesce(sum(f.size_bytes) FILTER (WHERE f.status = 'ready'),0)::bigint AS used_bytes, coalesce(sum(f.size_bytes) FILTER (WHERE f.status <> 'cancelled'),0)::bigint AS reserved_bytes, count(f.id) FILTER (WHERE f.status <> 'cancelled') AS file_count FROM app.users u LEFT JOIN app.files f ON f.owner_id = u.id WHERE u.id = $1 GROUP BY u.id")
        .bind(user.id).fetch_one(&state.db).await.map_err(|e| ctx.fail(e))?;
    Ok(Json(usage).into_response())
}
