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
use time::OffsetDateTime;
use uuid::Uuid;

const MAX_TASKS: usize = 1000;
const MAX_GROUPS: usize = 100;
pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/tasks", get(read))
        .route(
            "/api/tasks/actions",
            post(change).layer(DefaultBodyLimit::max(128 * 1024)),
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
struct Task {
    id: Uuid,
    group_id: Option<Uuid>,
    title: String,
    notes: String,
    priority: i16,
    completed: bool,
    position: i32,
    #[serde(with = "time::serde::rfc3339")]
    created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    updated_at: OffsetDateTime,
}
#[derive(Serialize, sqlx::FromRow)]
struct Group {
    id: Uuid,
    name: String,
    position: i32,
}
#[derive(Serialize)]
struct Workspace {
    version: i64,
    tasks: Vec<Task>,
    groups: Vec<Group>,
}
async fn snapshot(db: &mut PgConnection, owner: Uuid) -> Result<Workspace, Error> {
    let version =
        sqlx::query_scalar::<_, i64>("SELECT version FROM app.task_boards WHERE owner_id=$1")
            .bind(owner)
            .fetch_optional(&mut *db)
            .await?
            .unwrap_or(1);
    let tasks=sqlx::query_as::<_,Task>("SELECT id,group_id,title,notes,priority,completed,position,created_at,updated_at FROM app.tasks WHERE owner_id=$1 ORDER BY position,id").bind(owner).fetch_all(&mut *db).await?;
    let groups = sqlx::query_as::<_, Group>(
        "SELECT id,name,position FROM app.task_groups WHERE owner_id=$1 ORDER BY position,id",
    )
    .bind(owner)
    .fetch_all(&mut *db)
    .await?;
    Ok(Workspace {
        version,
        tasks,
        groups,
    })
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
    let board = snapshot(&mut tx, user.id).await.map_err(|e| ctx.fail(e))?;
    tx.commit().await.map_err(|e| ctx.fail(e))?;
    Ok(Json(board).into_response())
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
    CreateTask {
        title: String,
        notes: String,
        group_id: Option<Uuid>,
        priority: i16,
    },
    EditTask {
        id: Uuid,
        title: String,
        notes: String,
        group_id: Option<Uuid>,
        priority: i16,
        completed: bool,
    },
    CompleteTask {
        id: Uuid,
        completed: bool,
    },
    DeleteTask {
        id: Uuid,
    },
    CreateGroup {
        name: String,
    },
    RenameGroup {
        id: Uuid,
        name: String,
    },
    DeleteGroup {
        id: Uuid,
    },
    OrderTasks {
        ids: Vec<Uuid>,
    },
    OrderGroups {
        ids: Vec<Uuid>,
    },
}
fn title_valid(s: &str, max: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control)
}
fn task_valid(title: &str, notes: &str, priority: i16) -> bool {
    title_valid(title, 200)
        && notes.chars().count() <= 2000
        && !notes
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        && (0..=3).contains(&priority)
}
fn valid(action: &Action) -> bool {
    match action {
        Action::CreateTask {
            title,
            notes,
            priority,
            ..
        }
        | Action::EditTask {
            title,
            notes,
            priority,
            ..
        } => task_valid(title, notes, *priority),
        Action::CreateGroup { name } | Action::RenameGroup { name, .. } => title_valid(name, 100),
        Action::OrderTasks { ids } => ids.len() <= MAX_TASKS,
        Action::OrderGroups { ids } => ids.len() <= MAX_GROUPS,
        _ => true,
    }
}
async fn group_exists(tx: &mut PgConnection, owner: Uuid, id: Option<Uuid>) -> Result<(), Error> {
    if let Some(id) = id {
        let exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM app.task_groups WHERE owner_id=$1 AND id=$2)",
        )
        .bind(owner)
        .bind(id)
        .fetch_one(tx)
        .await?;
        if !exists {
            return Err(Error::TaskGroupMissing);
        }
    }
    Ok(())
}
fn found(rows: u64) -> Result<(), Error> {
    if rows == 1 {
        Ok(())
    } else {
        Err(Error::TaskMissing)
    }
}
async fn apply(
    tx: &mut Transaction<'_, Postgres>,
    owner: Uuid,
    action: &Action,
) -> Result<(), Error> {
    match action {
        Action::CreateTask {
            title,
            notes,
            group_id,
            priority,
        } => {
            group_exists(tx, owner, *group_id).await?;
            let count =
                sqlx::query_scalar::<_, i64>("SELECT count(*) FROM app.tasks WHERE owner_id=$1")
                    .bind(owner)
                    .fetch_one(&mut **tx)
                    .await?;
            if count >= MAX_TASKS as i64 {
                return Err(Error::TaskCapacity);
            }
            sqlx::query("INSERT INTO app.tasks(id,owner_id,title,notes,group_id,priority,position) VALUES($1,$2,$3,$4,$5,$6,$7)")
   .bind(Uuid::new_v4()).bind(owner).bind(title.trim()).bind(notes).bind(group_id).bind(priority).bind(count as i32).execute(&mut **tx).await?;
        }
        Action::EditTask {
            id,
            title,
            notes,
            group_id,
            priority,
            completed,
        } => {
            group_exists(tx, owner, *group_id).await?;
            found(sqlx::query("UPDATE app.tasks SET title=$3,notes=$4,group_id=$5,priority=$6,completed=$7,updated_at=clock_timestamp() WHERE owner_id=$1 AND id=$2")
   .bind(owner).bind(id).bind(title.trim()).bind(notes).bind(group_id).bind(priority).bind(completed).execute(&mut **tx).await?.rows_affected())?;
        }
        Action::CompleteTask { id, completed } => {
            found(sqlx::query("UPDATE app.tasks SET completed=$3,updated_at=clock_timestamp() WHERE owner_id=$1 AND id=$2")
   .bind(owner).bind(id).bind(completed).execute(&mut **tx).await?.rows_affected())?;
        }
        Action::DeleteTask { id } => {
            found(
                sqlx::query("DELETE FROM app.tasks WHERE owner_id=$1 AND id=$2")
                    .bind(owner)
                    .bind(id)
                    .execute(&mut **tx)
                    .await?
                    .rows_affected(),
            )?;
            sqlx::query("WITH ranked AS (SELECT id,(row_number() OVER(ORDER BY position,id)-1)::integer AS pos FROM app.tasks WHERE owner_id=$1) UPDATE app.tasks t SET position=r.pos FROM ranked r WHERE t.id=r.id AND t.owner_id=$1").bind(owner).execute(&mut **tx).await?;
        }
        Action::CreateGroup { name } => {
            let count = sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM app.task_groups WHERE owner_id=$1",
            )
            .bind(owner)
            .fetch_one(&mut **tx)
            .await?;
            if count >= MAX_GROUPS as i64 {
                return Err(Error::TaskCapacity);
            }
            sqlx::query(
                "INSERT INTO app.task_groups(id,owner_id,name,position) VALUES($1,$2,$3,$4)",
            )
            .bind(Uuid::new_v4())
            .bind(owner)
            .bind(name.trim())
            .bind(count as i32)
            .execute(&mut **tx)
            .await?;
        }
        Action::RenameGroup { id, name } => {
            let n = sqlx::query("UPDATE app.task_groups SET name=$3 WHERE owner_id=$1 AND id=$2")
                .bind(owner)
                .bind(id)
                .bind(name.trim())
                .execute(&mut **tx)
                .await?
                .rows_affected();
            if n != 1 {
                return Err(Error::TaskGroupMissing);
            }
        }
        Action::DeleteGroup { id } => {
            group_exists(tx, owner, Some(*id)).await?;
            sqlx::query("UPDATE app.tasks SET group_id=NULL,updated_at=clock_timestamp() WHERE owner_id=$1 AND group_id=$2").bind(owner).bind(id).execute(&mut **tx).await?;
            sqlx::query("DELETE FROM app.task_groups WHERE owner_id=$1 AND id=$2")
                .bind(owner)
                .bind(id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("WITH ranked AS (SELECT id,(row_number() OVER(ORDER BY position,id)-1)::integer AS pos FROM app.task_groups WHERE owner_id=$1) UPDATE app.task_groups g SET position=r.pos FROM ranked r WHERE g.id=r.id AND g.owner_id=$1").bind(owner).execute(&mut **tx).await?;
        }
        Action::OrderTasks { ids } => {
            let current =
                sqlx::query_scalar::<_, Uuid>("SELECT id FROM app.tasks WHERE owner_id=$1")
                    .bind(owner)
                    .fetch_all(&mut **tx)
                    .await?;
            same_ids(&current, ids)?;
            sqlx::query("UPDATE app.tasks t SET position=(r.pos-1)::integer FROM unnest($2::uuid[]) WITH ORDINALITY r(id,pos) WHERE t.owner_id=$1 AND t.id=r.id").bind(owner).bind(ids).execute(&mut **tx).await?;
        }
        Action::OrderGroups { ids } => {
            let current =
                sqlx::query_scalar::<_, Uuid>("SELECT id FROM app.task_groups WHERE owner_id=$1")
                    .bind(owner)
                    .fetch_all(&mut **tx)
                    .await?;
            same_ids(&current, ids)?;
            sqlx::query("UPDATE app.task_groups g SET position=(r.pos-1)::integer FROM unnest($2::uuid[]) WITH ORDINALITY r(id,pos) WHERE g.owner_id=$1 AND g.id=r.id").bind(owner).bind(ids).execute(&mut **tx).await?;
        }
    }
    Ok(())
}
fn same_ids(current: &[Uuid], ids: &[Uuid]) -> Result<(), Error> {
    let mut current = current.to_vec();
    let mut input = ids.to_vec();
    current.sort();
    input.sort();
    if current == input {
        Ok(())
    } else {
        Err(Error::Invalid)
    }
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
    if input.request_key.is_nil()
        || !(1..=9_007_199_254_740_991).contains(&input.version)
        || !valid(&input.action)
    {
        return Err(ctx.fail(Error::Invalid));
    }
    let signature = Sha256::digest(
        serde_json::to_vec(&(input.version, &input.action)).expect("serializable task command"),
    );
    let mut tx = state.db.begin().await.map_err(|e| ctx.fail(e))?;
    sqlx::query("INSERT INTO app.task_boards(owner_id) VALUES($1) ON CONFLICT DO NOTHING")
        .bind(user.id)
        .execute(&mut *tx)
        .await
        .map_err(|e| ctx.fail(e))?;
    let version = sqlx::query_scalar::<_, i64>(
        "SELECT version FROM app.task_boards WHERE owner_id=$1 FOR UPDATE",
    )
    .bind(user.id)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| ctx.fail(e))?;
    let previous = sqlx::query_scalar::<_, Vec<u8>>(
        "SELECT signature FROM app.task_requests WHERE owner_id=$1 AND request_key=$2",
    )
    .bind(user.id)
    .bind(input.request_key)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| ctx.fail(e))?;
    if let Some(previous) = previous {
        if previous.as_slice() != signature.as_slice() {
            return Err(ctx.fail(Error::TaskRequestConflict));
        }
    } else {
        if version != input.version {
            return Err(ctx.fail(Error::TaskConflict));
        }
        apply(&mut tx, user.id, &input.action)
            .await
            .map_err(|e| ctx.fail(e))?;
        sqlx::query("UPDATE app.task_boards SET version=version+1 WHERE owner_id=$1")
            .bind(user.id)
            .execute(&mut *tx)
            .await
            .map_err(|e| ctx.fail(e))?;
        sqlx::query(
            "INSERT INTO app.task_requests(owner_id,request_key,signature) VALUES($1,$2,$3)",
        )
        .bind(user.id)
        .bind(input.request_key)
        .bind(signature.as_slice())
        .execute(&mut *tx)
        .await
        .map_err(|e| ctx.fail(e))?;
    }
    let board = snapshot(&mut tx, user.id).await.map_err(|e| ctx.fail(e))?;
    tx.commit().await.map_err(|e| ctx.fail(e))?;
    Ok(Json(board).into_response())
}
