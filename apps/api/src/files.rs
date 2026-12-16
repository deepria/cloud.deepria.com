use axum::{
    Extension, Json, Router,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::{HeaderValue, StatusCode, header},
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
        .route("/api/files/{id}", get(read).delete(delete))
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
    delete_error: bool,
    folder_id: Option<Uuid>,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Sort {
    #[default]
    Newest,
    Oldest,
    NameAsc,
    NameDesc,
    SizeAsc,
    SizeDesc,
}
impl Sort {
    fn field(self) -> &'static str {
        match self {
            Self::Newest | Self::Oldest => "f.created_at",
            Self::NameAsc | Self::NameDesc => "f.original_name COLLATE \"C\"",
            Self::SizeAsc | Self::SizeDesc => "f.size_bytes",
        }
    }
    fn ascending(self) -> bool {
        matches!(self, Self::Oldest | Self::NameAsc | Self::SizeAsc)
    }
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PageQuery {
    cursor: Option<String>,
    folder: Option<String>,
    #[serde(default)]
    sort: Sort,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    v: u8,
    scope: String,
    sort: Sort,
    key: String,
    id: Uuid,
}
impl Cursor {
    fn encode(file: &File, scope: &str, sort: Sort) -> String {
        let key = match sort {
            Sort::Newest | Sort::Oldest => {
                (file.created_at.unix_timestamp_nanos() / 1000).to_string()
            }
            Sort::NameAsc | Sort::NameDesc => file.original_name.clone(),
            Sort::SizeAsc | Sort::SizeDesc => file.size_bytes.to_string(),
        };
        URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&Self {
                v: 1,
                scope: scope.into(),
                sort,
                key,
                id: file.id,
            })
            .expect("serializable cursor"),
        )
    }
    fn decode(raw: &str, scope: &str, sort: Sort) -> Option<Self> {
        if raw.len() > 4096 {
            return None;
        }
        let value: Self = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(raw).ok()?).ok()?;
        (value.v == 1 && value.scope == scope && value.sort == sort && value.key.len() <= 1024)
            .then_some(value)
    }
}
async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
    query: Result<Query<PageQuery>, QueryRejection>,
) -> ResultResponse {
    let Query(query) = query.map_err(|_| ctx.fail(Error::Invalid))?;
    let scope = query.folder.as_deref().unwrap_or("all");
    let folder = match scope {
        "all" | "root" => None,
        _ => Some(
            scope
                .parse::<Uuid>()
                .map_err(|_| ctx.fail(Error::Invalid))?,
        ),
    };
    let normalized = folder.map_or_else(|| scope.to_owned(), |id| id.to_string());
    let cursor = query
        .cursor
        .as_deref()
        .map(|raw| {
            Cursor::decode(raw, &normalized, query.sort).ok_or_else(|| ctx.fail(Error::Invalid))
        })
        .transpose()?;
    let mut tx = state.db.begin().await.map_err(|e| ctx.fail(e))?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(|e| ctx.fail(e))?;
    crate::folders::ensure(&mut tx, user.id, folder)
        .await
        .map_err(|e| ctx.fail(e))?;
    let mut sql = sqlx::QueryBuilder::<sqlx::Postgres>::new(
        "SELECT f.id,u.id AS upload_id,f.original_name,f.size_bytes,f.status,f.delete_error,f.folder_id,f.created_at FROM app.files f JOIN app.uploads u ON u.file_id=f.id WHERE f.status<>'cancelled' AND f.owner_id=",
    );
    sql.push_bind(user.id);
    if scope == "root" {
        sql.push(" AND f.folder_id IS NULL");
    } else if let Some(id) = folder {
        sql.push(" AND f.folder_id=").push_bind(id);
    }
    if let Some(cursor) = cursor {
        sql.push(" AND (")
            .push(query.sort.field())
            .push(",f.id)")
            .push(if query.sort.ascending() {
                " > ("
            } else {
                " < ("
            });
        match query.sort {
            Sort::Newest | Sort::Oldest => {
                let micros = cursor
                    .key
                    .parse::<i64>()
                    .map_err(|_| ctx.fail(Error::Invalid))?;
                let timestamp =
                    OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * 1000)
                        .map_err(|_| ctx.fail(Error::Invalid))?;
                sql.push_bind(timestamp);
            }
            Sort::NameAsc | Sort::NameDesc => {
                sql.push_bind(cursor.key).push(" COLLATE \"C\"");
            }
            Sort::SizeAsc | Sort::SizeDesc => {
                let size = cursor
                    .key
                    .parse::<i64>()
                    .ok()
                    .filter(|n| *n >= 0)
                    .ok_or_else(|| ctx.fail(Error::Invalid))?;
                sql.push_bind(size);
            }
        }
        sql.push(",").push_bind(cursor.id).push(")");
    }
    sql.push(" ORDER BY ")
        .push(query.sort.field())
        .push(if query.sort.ascending() {
            " ASC,f.id ASC"
        } else {
            " DESC,f.id DESC"
        })
        .push(" LIMIT 31");
    let mut items = sql
        .build_query_as::<File>()
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| ctx.fail(e))?;
    let next_cursor = if items.len() > 30 {
        items.pop();
        items
            .last()
            .map(|f| Cursor::encode(f, &normalized, query.sort))
    } else {
        None
    };
    tx.commit().await.map_err(|e| ctx.fail(e))?;
    Ok(Json(serde_json::json!({"items":items,"next_cursor":next_cursor})).into_response())
}

async fn read(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
    Path(id): Path<Uuid>,
) -> ResultResponse {
    let file = sqlx::query_as::<_, File>("SELECT f.id, u.id AS upload_id, f.original_name, f.size_bytes, f.status, f.delete_error, f.folder_id, f.created_at FROM app.files f JOIN app.uploads u ON u.file_id = f.id WHERE f.id = $1 AND f.owner_id = $2 AND f.status <> 'cancelled'")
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
    let usage = sqlx::query_as::<_, Usage>("SELECT u.storage_limit_bytes, coalesce(sum(f.size_bytes) FILTER (WHERE (f.status = 'ready' OR (f.status = 'deleting' AND f.sha256 IS NOT NULL))),0)::bigint AS used_bytes, coalesce(sum(f.size_bytes) FILTER (WHERE f.status <> 'cancelled'),0)::bigint AS reserved_bytes, count(f.id) FILTER (WHERE f.status <> 'cancelled') AS file_count FROM app.users u LEFT JOIN app.files f ON f.owner_id = u.id WHERE u.id = $1 GROUP BY u.id")
        .bind(user.id).fetch_one(&state.db).await.map_err(|e| ctx.fail(e))?;
    Ok(Json(usage).into_response())
}

async fn delete(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
    Path(id): Path<Uuid>,
    request: axum::extract::Request,
) -> ResultResponse {
    tokio::time::timeout(
        std::time::Duration::from_secs(3),
        axum::body::to_bytes(request.into_body(), 0),
    )
    .await
    .map_err(|_| ctx.fail(Error::Invalid))?
    .map_err(|_| ctx.fail(Error::Invalid))?;
    let mut tx = state.db.begin().await.map_err(|e| ctx.fail(e))?;
    let status = sqlx::query_scalar::<_, String>(
        "SELECT status FROM app.files WHERE id = $1 AND owner_id = $2 FOR UPDATE",
    )
    .bind(id)
    .bind(user.id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| ctx.fail(e))?
    .ok_or_else(|| ctx.fail(Error::FileMissing))?;
    if status == "cancelled" {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    if !matches!(status.as_str(), "ready" | "failed" | "deleting") {
        return Err(ctx.fail(Error::FileNotDeletable));
    }
    sqlx::query("UPDATE app.files SET status = 'deleting', delete_error = false, delete_retry_at = now() WHERE id = $1")
        .bind(id).execute(&mut *tx).await.map_err(|e| ctx.fail(e))?;
    tx.commit().await.map_err(|e| ctx.fail(e))?;
    Ok((
        StatusCode::ACCEPTED,
        Json(serde_json::json!({"status":"deleting"})),
    )
        .into_response())
}
