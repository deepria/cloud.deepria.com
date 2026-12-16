use crate::{
    AppState,
    auth::User,
    error::{Context, Error, ResultResponse},
};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderValue, StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/folders", get(read))
        .route(
            "/api/folders/actions",
            post(change).layer(DefaultBodyLimit::max(8192)),
        )
        .layer(middleware::map_response(private_response))
}
async fn private_response(mut r: Response) -> Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    r
}
#[derive(Serialize, sqlx::FromRow)]
struct Folder {
    id: Uuid,
    parent_id: Option<Uuid>,
    name: String,
}
#[derive(Serialize)]
struct Snapshot {
    version: i64,
    items: Vec<Folder>,
}
async fn snapshot(db: &mut PgConnection, owner: Uuid) -> Result<Snapshot, Error> {
    let version = sqlx::query_scalar::<_, i64>(
        "SELECT version FROM app.file_folder_boards WHERE owner_id=$1",
    )
    .bind(owner)
    .fetch_optional(&mut *db)
    .await?
    .unwrap_or(1);
    let items=sqlx::query_as::<_,Folder>("SELECT id,parent_id,name FROM app.file_folders WHERE owner_id=$1 ORDER BY name COLLATE \"C\",id").bind(owner).fetch_all(db).await?;
    Ok(Snapshot { version, items })
}
pub(crate) async fn lock(db: &mut PgConnection, owner: Uuid) -> Result<i64, Error> {
    sqlx::query("INSERT INTO app.file_folder_boards(owner_id) VALUES($1) ON CONFLICT DO NOTHING")
        .bind(owner)
        .execute(&mut *db)
        .await?;
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT version FROM app.file_folder_boards WHERE owner_id=$1 FOR UPDATE",
    )
    .bind(owner)
    .fetch_one(db)
    .await?)
}
pub(crate) async fn ensure(
    db: &mut PgConnection,
    owner: Uuid,
    id: Option<Uuid>,
) -> Result<(), Error> {
    if let Some(id) = id
        && !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM app.file_folders WHERE owner_id=$1 AND id=$2)",
        )
        .bind(owner)
        .bind(id)
        .fetch_one(db)
        .await?
    {
        return Err(Error::FolderMissing);
    }
    Ok(())
}
async fn read(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
) -> ResultResponse {
    let mut tx = state.db.begin().await.map_err(|e| ctx.fail(e))?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(|e| ctx.fail(e))?;
    let value = snapshot(&mut tx, user.id).await.map_err(|e| ctx.fail(e))?;
    tx.commit().await.map_err(|e| ctx.fail(e))?;
    Ok(Json(value).into_response())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Command {
    request_key: Uuid,
    version: i64,
    action: Action,
}
#[derive(Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Create {
        name: String,
        parent_id: Option<Uuid>,
    },
    Rename {
        id: Uuid,
        name: String,
    },
    Delete {
        id: Uuid,
    },
    MoveFile {
        id: Uuid,
        folder_id: Option<Uuid>,
        from_folder_id: Option<Uuid>,
    },
}
fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 100
        && !matches!(name.trim(), "." | "..")
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
}
async fn name_available(
    db: &mut PgConnection,
    owner: Uuid,
    parent: Option<Uuid>,
    name: &str,
    except: Option<Uuid>,
) -> Result<(), Error> {
    let exists=sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM app.file_folders WHERE owner_id=$1 AND parent_id IS NOT DISTINCT FROM $2 AND name=$3 AND ($4::uuid IS NULL OR id<>$4))").bind(owner).bind(parent).bind(name.trim()).bind(except).fetch_one(db).await?;
    if exists {
        Err(Error::FolderNameConflict)
    } else {
        Ok(())
    }
}
async fn apply(
    tx: &mut Transaction<'_, Postgres>,
    owner: Uuid,
    action: &Action,
) -> Result<(), Error> {
    match action {
        Action::Create { name, parent_id } => {
            ensure(tx, owner, *parent_id).await?;
            let count = sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM app.file_folders WHERE owner_id=$1",
            )
            .bind(owner)
            .fetch_one(&mut **tx)
            .await?;
            if count >= 500 {
                return Err(Error::FolderCapacity);
            }
            if let Some(parent) = parent_id {
                let depth=sqlx::query_scalar::<_,i64>("WITH RECURSIVE chain AS (SELECT id,parent_id,1 AS depth FROM app.file_folders WHERE owner_id=$1 AND id=$2 UNION ALL SELECT p.id,p.parent_id,c.depth+1 FROM app.file_folders p JOIN chain c ON p.id=c.parent_id WHERE p.owner_id=$1 AND c.depth<16) SELECT coalesce(max(depth),0)::bigint FROM chain").bind(owner).bind(parent).fetch_one(&mut **tx).await?;
                if depth >= 16 {
                    return Err(Error::FolderDepth);
                }
            }
            name_available(tx, owner, *parent_id, name, None).await?;
            sqlx::query(
                "INSERT INTO app.file_folders(id,owner_id,parent_id,name) VALUES($1,$2,$3,$4)",
            )
            .bind(Uuid::new_v4())
            .bind(owner)
            .bind(parent_id)
            .bind(name.trim())
            .execute(&mut **tx)
            .await?;
        }
        Action::Rename { id, name } => {
            let parent = sqlx::query_scalar::<_, Option<Uuid>>(
                "SELECT parent_id FROM app.file_folders WHERE owner_id=$1 AND id=$2",
            )
            .bind(owner)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?
            .ok_or(Error::FolderMissing)?;
            name_available(tx, owner, parent, name, Some(*id)).await?;
            sqlx::query("UPDATE app.file_folders SET name=$3 WHERE owner_id=$1 AND id=$2")
                .bind(owner)
                .bind(id)
                .bind(name.trim())
                .execute(&mut **tx)
                .await?;
        }
        Action::Delete { id } => {
            let parent = sqlx::query_scalar::<_, Option<Uuid>>(
                "SELECT parent_id FROM app.file_folders WHERE owner_id=$1 AND id=$2",
            )
            .bind(owner)
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?
            .ok_or(Error::FolderMissing)?;
            let conflict=sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM app.file_folders child JOIN app.file_folders sibling ON sibling.owner_id=child.owner_id AND sibling.name=child.name AND sibling.parent_id IS NOT DISTINCT FROM $3 AND sibling.id<>$2 WHERE child.owner_id=$1 AND child.parent_id=$2)").bind(owner).bind(id).bind(parent).fetch_one(&mut **tx).await?;
            if conflict {
                return Err(Error::FolderChildConflict);
            }
            sqlx::query("UPDATE app.files SET folder_id=$3 WHERE owner_id=$1 AND folder_id=$2")
                .bind(owner)
                .bind(id)
                .bind(parent)
                .execute(&mut **tx)
                .await?;
            sqlx::query(
                "UPDATE app.file_folders SET parent_id=$3 WHERE owner_id=$1 AND parent_id=$2",
            )
            .bind(owner)
            .bind(id)
            .bind(parent)
            .execute(&mut **tx)
            .await?;
            sqlx::query("DELETE FROM app.file_folders WHERE owner_id=$1 AND id=$2")
                .bind(owner)
                .bind(id)
                .execute(&mut **tx)
                .await?;
        }
        Action::MoveFile {
            id,
            folder_id,
            from_folder_id,
        } => {
            ensure(tx, owner, *folder_id).await?;
            let (current,status)=sqlx::query_as::<_,(Option<Uuid>,String)>("SELECT folder_id,status FROM app.files WHERE owner_id=$1 AND id=$2 AND status<>'cancelled' FOR UPDATE").bind(owner).bind(id).fetch_optional(&mut **tx).await?.ok_or(Error::FileMissing)?;
            if status == "deleting" {
                return Err(Error::FolderFileUnavailable);
            }
            if current != *from_folder_id {
                return Err(Error::FolderConflict);
            }
            sqlx::query("UPDATE app.files SET folder_id=$3 WHERE owner_id=$1 AND id=$2")
                .bind(owner)
                .bind(id)
                .bind(folder_id)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}
async fn change(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    ctx: Context,
    input: Result<Json<Command>, JsonRejection>,
) -> ResultResponse {
    let Json(input) = input.map_err(|e| {
        ctx.fail(if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Error::RequestTooLarge
        } else {
            Error::Invalid
        })
    })?;
    if input.request_key.is_nil() || !(1..=9_007_199_254_740_991).contains(&input.version) {
        return Err(ctx.fail(Error::Invalid));
    }
    if let Action::Create { name, .. } | Action::Rename { name, .. } = &input.action
        && !valid_name(name)
    {
        return Err(ctx.fail(Error::Invalid));
    }
    let signature = Sha256::digest(
        serde_json::to_vec(&(input.version, &input.action))
            .expect("folder command is serializable"),
    );
    let mut tx = state.db.begin().await.map_err(|e| ctx.fail(e))?;
    let version = lock(&mut tx, user.id).await.map_err(|e| ctx.fail(e))?;
    let prior = sqlx::query_scalar::<_, Vec<u8>>(
        "SELECT signature FROM app.file_folder_requests WHERE owner_id=$1 AND request_key=$2",
    )
    .bind(user.id)
    .bind(input.request_key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| ctx.fail(e))?;
    if let Some(prior) = prior {
        if prior.as_slice() != signature.as_slice() {
            return Err(ctx.fail(Error::FolderRequestConflict));
        }
    } else {
        if version != input.version {
            return Err(ctx.fail(Error::FolderConflict));
        }
        apply(&mut tx, user.id, &input.action)
            .await
            .map_err(|e| ctx.fail(e))?;
        sqlx::query("UPDATE app.file_folder_boards SET version=version+1 WHERE owner_id=$1")
            .bind(user.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| ctx.fail(e))?;
        sqlx::query(
            "INSERT INTO app.file_folder_requests(owner_id,request_key,signature) VALUES($1,$2,$3)",
        )
        .bind(user.id)
        .bind(input.request_key)
        .bind(signature.as_slice())
        .execute(&mut *tx)
        .await
        .map_err(|e| ctx.fail(e))?;
    }
    let result = snapshot(&mut tx, user.id).await.map_err(|e| ctx.fail(e))?;
    tx.commit().await.map_err(|e| ctx.fail(e))?;
    Ok(Json(result).into_response())
}
