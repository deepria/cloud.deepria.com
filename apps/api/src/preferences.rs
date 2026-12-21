use std::collections::HashSet;

use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    response::IntoResponse,
    routing::get,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::types::Json as DbJson;
use uuid::Uuid;

use crate::{
    AppState,
    auth::User,
    error::{Context, Error, ResultResponse},
};

pub(crate) fn routes() -> Router<AppState> {
    Router::new().route(
        "/api/preferences/{kind}",
        get(read)
            .put(write)
            .layer(DefaultBodyLimit::max(12 * 1024 * 1024)),
    )
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Kind {
    MemoSnippets,
    TaskCollapsedGroups,
    TaskTabGroups,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::MemoSnippets => "memo-snippets",
            Self::TaskCollapsedGroups => "task-collapsed-groups",
            Self::TaskTabGroups => "task-tab-groups",
        }
    }

    fn valid(self, value: &Value) -> bool {
        match self {
            Self::MemoSnippets => {
                let Ok(items) = Vec::<Snippet>::deserialize(value) else {
                    return false;
                };
                let mut ids = HashSet::new();
                items.len() <= 500
                    && items.iter().all(|item| {
                        !item.id.is_empty()
                            && item.id.len() <= 128
                            && !item.name.trim().is_empty()
                            && item.name.encode_utf16().count() <= 80
                            && !item.text.trim().is_empty()
                            && item.text.encode_utf16().count() <= 10_000
                            && ids.insert(&item.id)
                    })
            }
            Self::TaskCollapsedGroups => {
                let Ok(ids) = Vec::<String>::deserialize(value) else {
                    return false;
                };
                let mut unique = HashSet::new();
                ids.len() <= 1000
                    && ids.iter().all(|id| {
                        (id == "none" || Uuid::parse_str(id).is_ok()) && unique.insert(id)
                    })
            }
            Self::TaskTabGroups => {
                let Ok(groups) = Vec::<TabGroup>::deserialize(value) else {
                    return false;
                };
                let mut group_ids = HashSet::new();
                let mut tabs = HashSet::new();
                groups.len() <= 100
                    && groups.iter().all(|group| {
                        group_ids.insert(group.id)
                            && !group.name.trim().is_empty()
                            && group.name.encode_utf16().count() <= 60
                            && !group.tabs.is_empty()
                            && group.tabs.len() <= 100
                            && group.tabs.iter().all(|tab| tabs.insert(*tab))
                    })
                    && tabs.len() <= 100
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snippet {
    id: String,
    name: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TabGroup {
    id: Uuid,
    name: String,
    tabs: Vec<Uuid>,
    #[serde(rename = "collapsed")]
    _collapsed: bool,
}

#[derive(Serialize)]
struct Preference {
    version: i64,
    value: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Write {
    version: i64,
    value: Value,
}

async fn read(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(kind): Path<Kind>,
    ctx: Context,
) -> ResultResponse {
    let row = sqlx::query_as::<_, (i64, DbJson<Value>)>(
        "SELECT version, value FROM app.account_preferences WHERE owner_id=$1 AND kind=$2",
    )
    .bind(user.id)
    .bind(kind.key())
    .fetch_optional(&state.db)
    .await
    .map_err(|error| ctx.fail(error))?;
    let preference = match row {
        Some((version, DbJson(value))) => Preference {
            version,
            value: Some(value),
        },
        None => Preference {
            version: 0,
            value: None,
        },
    };
    Ok(Json(preference).into_response())
}

async fn write(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    Path(kind): Path<Kind>,
    ctx: Context,
    body: Result<Json<Write>, JsonRejection>,
) -> ResultResponse {
    let Json(input) = body.map_err(|error| ctx.fail(error))?;
    if !(0..9_007_199_254_740_991).contains(&input.version) || !kind.valid(&input.value) {
        return Err(ctx.fail(Error::Invalid));
    }
    let version = if input.version == 0 {
        sqlx::query_scalar::<_, i64>(
            "INSERT INTO app.account_preferences (owner_id, kind, value) VALUES ($1,$2,$3)
             ON CONFLICT (owner_id,kind) DO NOTHING RETURNING version",
        )
        .bind(user.id)
        .bind(kind.key())
        .bind(DbJson(&input.value))
        .fetch_optional(&state.db)
        .await
    } else {
        sqlx::query_scalar::<_, i64>(
            "UPDATE app.account_preferences SET value=$3, version=version+1
             WHERE owner_id=$1 AND kind=$2 AND version=$4 RETURNING version",
        )
        .bind(user.id)
        .bind(kind.key())
        .bind(DbJson(&input.value))
        .bind(input.version)
        .fetch_optional(&state.db)
        .await
    }
    .map_err(|error| ctx.fail(error))?
    .ok_or_else(|| ctx.fail(Error::PreferenceConflict))?;
    Ok(Json(Preference {
        version,
        value: Some(input.value),
    })
    .into_response())
}
