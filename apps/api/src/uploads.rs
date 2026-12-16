use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::StatusCode,
    response::IntoResponse,
    routing::post,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    AppState,
    auth::User,
    error::{Context, Error, ResultResponse},
};

pub(crate) const MAX_FILE_SIZE: i64 = 10 * 1024 * 1024 * 1024;

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/files/uploads",
        post(reserve).layer(DefaultBodyLimit::max(4096)),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReservationRequest {
    request_key: Uuid,
    original_name: String,
    size_bytes: i64,
    folder_id: Option<Uuid>,
}

impl ReservationRequest {
    fn validate(&self) -> Result<(), Error> {
        if self.request_key.is_nil()
            || self.size_bytes < 0
            || self.original_name.trim().is_empty()
            || self.original_name.chars().count() > 255
            || matches!(self.original_name.as_str(), "." | "..")
            || self.original_name.contains(['/', '\\'])
            || self.original_name.chars().any(char::is_control)
        {
            return Err(Error::Invalid);
        }
        if self.size_bytes > MAX_FILE_SIZE {
            return Err(Error::FileTooLarge);
        }
        Ok(())
    }
}

#[derive(Serialize, sqlx::FromRow)]
struct Reservation {
    file_id: Uuid,
    upload_id: Uuid,
    original_name: String,
    size_bytes: i64,
    folder_id: Option<Uuid>,
    status: String,
}

async fn reserve(
    State(state): State<AppState>,
    Extension(owner): Extension<User>,
    ctx: Context,
    input: Result<Json<ReservationRequest>, JsonRejection>,
) -> ResultResponse {
    let Json(input) = input.map_err(|error| {
        if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ctx.fail(Error::RequestTooLarge)
        } else {
            ctx.fail(error)
        }
    })?;
    input.validate().map_err(|error| ctx.fail(error))?;

    let mut tx = state.db.begin().await.map_err(|error| ctx.fail(error))?;
    // All reservations and administrator edits for one owner lock the same row.
    let limit = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT storage_limit_bytes FROM app.users WHERE id = $1 FOR NO KEY UPDATE",
    )
    .bind(owner.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| ctx.fail(error))?;

    // A retry of an existing reservation remains valid even after its quota is lowered.
    let existing = sqlx::query_as::<_, Reservation>(
        "SELECT f.id AS file_id, u.id AS upload_id, f.original_name, f.size_bytes, f.folder_id, f.status
         FROM app.files f JOIN app.uploads u ON u.file_id = f.id
         WHERE f.owner_id = $1 AND f.reservation_key = $2",
    )
    .bind(owner.id)
    .bind(input.request_key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|error| ctx.fail(error))?;
    if let Some(existing) = existing {
        if existing.original_name != input.original_name || existing.size_bytes != input.size_bytes
        {
            return Err(ctx.fail(Error::ReservationConflict));
        }
        tx.commit().await.map_err(|error| ctx.fail(error))?;
        return Ok(Json(existing).into_response());
    }

    crate::folders::lock(&mut tx, owner.id)
        .await
        .map_err(|e| ctx.fail(e))?;
    crate::folders::ensure(&mut tx, owner.id, input.folder_id)
        .await
        .map_err(|e| ctx.fail(e))?;

    if let Some(limit) = limit {
        // Charge declared bytes while pending/in-flight and for failed files that may
        // still occupy disk. Only confirmed cancellations release a reservation.
        let reserved = sqlx::query_scalar::<_, i64>(
            "SELECT coalesce(sum(size_bytes), 0)::bigint FROM app.files
             WHERE owner_id = $1 AND status <> 'cancelled'",
        )
        .bind(owner.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| ctx.fail(error))?;
        if limit == 0
            || reserved
                .checked_add(input.size_bytes)
                .is_none_or(|total| total > limit)
        {
            return Err(ctx.fail(Error::StorageQuotaExceeded));
        }
    }

    let reservation = sqlx::query_as::<_, Reservation>(
        "WITH new_file AS (
            INSERT INTO app.files (id, owner_id, reservation_key, original_name, size_bytes, folder_id)
            VALUES ($1, $2, $3, $4, $5, $7)
            RETURNING id, original_name, size_bytes, folder_id, status
         ), new_upload AS (
            INSERT INTO app.uploads (id, file_id)
            SELECT $6, id FROM new_file RETURNING id, file_id
         )
         SELECT f.id AS file_id, u.id AS upload_id, f.original_name, f.size_bytes, f.folder_id, f.status
         FROM new_file f JOIN new_upload u ON u.file_id = f.id",
    )
    .bind(Uuid::new_v4())
    .bind(owner.id)
    .bind(input.request_key)
    .bind(&input.original_name)
    .bind(input.size_bytes)
    .bind(Uuid::new_v4())
    .bind(input.folder_id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|error| ctx.fail(error))?;
    tx.commit().await.map_err(|error| ctx.fail(error))?;
    Ok((StatusCode::CREATED, Json(reservation)).into_response())
}
