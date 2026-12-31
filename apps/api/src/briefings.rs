use crate::{
    AppState,
    error::{Context, Error, ResultResponse},
    tasks::{
        MAX_TASKS, NewTask, advance_board, https_url_valid, insert_task, lock_board,
        parse_due_date, task_count, task_valid, title_valid,
    },
};
use axum::{
    Extension, Json, Router,
    extract::{DefaultBodyLimit, Request, State, rejection::JsonRejection},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::IntoResponse,
    routing::post,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use subtle::ConstantTimeEq;
use time::Date;
use uuid::Uuid;

const MAX_ITEMS: usize = 50;
const MAX_BODY: usize = 256 * 1024;

#[derive(Clone)]
pub(crate) struct Integration {
    owner: Uuid,
    group: Uuid,
    key_digest: [u8; 32],
}

impl Integration {
    pub(crate) fn from_env() -> Result<Option<Self>, &'static str> {
        let key = match std::env::var("BRIEFING_API_KEY") {
            Ok(key) if !key.is_empty() => key,
            Ok(_) | Err(std::env::VarError::NotPresent) => return Ok(None),
            Err(_) => return Err("invalid BRIEFING_API_KEY configuration"),
        };
        fn id(name: &str) -> Option<Uuid> {
            Uuid::parse_str(&std::env::var(name).ok()?)
                .ok()
                .filter(|id| !id.is_nil())
        }
        Ok(Some(Self::new(
            id("BRIEFING_OWNER_ID").ok_or("invalid BRIEFING_OWNER_ID configuration")?,
            id("BRIEFING_GROUP_ID").ok_or("invalid BRIEFING_GROUP_ID configuration")?,
            &key,
        )?))
    }

    pub(crate) fn new(owner: Uuid, group: Uuid, key: &str) -> Result<Self, &'static str> {
        if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("BRIEFING_API_KEY requires 64 hex characters");
        }
        Ok(Self {
            owner,
            group,
            key_digest: Sha256::digest(key.as_bytes()).into(),
        })
    }
}

pub(crate) fn routes(state: &AppState) -> Router<AppState> {
    Router::new().route(
        "/api/integrations/briefings",
        post(create)
            .layer(DefaultBodyLimit::max(MAX_BODY))
            .layer(middleware::from_fn_with_state(state.clone(), authenticate)),
    )
}

async fn authenticate(
    State(state): State<AppState>,
    ctx: Context,
    mut request: Request,
    next: Next,
) -> ResultResponse {
    let Some(integration) = state.briefings else {
        return Err(ctx.fail(Error::BriefingDisabled));
    };
    let mut values = request.headers().get_all(header::AUTHORIZATION).iter();
    let token = values
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, token)| scheme.eq_ignore_ascii_case("bearer") && token.len() == 64)
        .map(|(_, token)| token)
        .ok_or_else(|| ctx.fail(Error::BriefingUnauthorized))?;
    let digest = Sha256::digest(token.as_bytes());
    if values.next().is_some() || !bool::from(integration.key_digest.ct_eq(digest.as_slice())) {
        return Err(ctx.fail(Error::BriefingUnauthorized));
    }
    request.extensions_mut().insert(integration);
    Ok(next.run(request).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    items: Vec<Item>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    external_id: String,
    game: String,
    title: String,
    details: String,
    due_date: Option<String>,
    source_url: String,
    action_url: String,
    action_label: String,
}

impl Item {
    fn validate<'a>(&'a self, title: &'a str, group: Uuid) -> Result<NewTask<'a>, Error> {
        let mut id = self.external_id.bytes();
        if self.external_id.len() > 128
            || !id.next().is_some_and(|b| b.is_ascii_alphanumeric())
            || !id.all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
            || !title_valid(&self.game, 40)
            || self.game.contains(['[', ']'])
            || !title_valid(&self.title, 200)
            || self.details.trim().is_empty()
            || !task_valid(title, &self.details, 0)
            || !https_url_valid(&self.source_url)
            || !https_url_valid(&self.action_url)
            || !title_valid(&self.action_label, 100)
        {
            return Err(Error::Invalid);
        }
        let due_date: Option<Date> = match &self.due_date {
            Some(value) => Some(parse_due_date(value).ok_or(Error::Invalid)?),
            None => None,
        };
        Ok(NewTask {
            title,
            notes: &self.details,
            group_id: Some(group),
            priority: 0,
            due_date,
            action_url: Some(&self.action_url),
            action_label: Some(&self.action_label),
            source_url: Some(&self.source_url),
        })
    }
}

#[derive(Serialize)]
struct BatchResult {
    created: usize,
    skipped: usize,
}

async fn create(
    State(state): State<AppState>,
    Extension(integration): Extension<Integration>,
    ctx: Context,
    input: Result<Json<Batch>, JsonRejection>,
) -> ResultResponse {
    let Json(batch) = input.map_err(|e| {
        ctx.fail(if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Error::RequestTooLarge
        } else {
            Error::Invalid
        })
    })?;
    if !(1..=MAX_ITEMS).contains(&batch.items.len()) {
        return Err(ctx.fail(Error::Invalid));
    }
    let titles: Vec<_> = batch
        .items
        .iter()
        .map(|item| format!("[{}] {}", item.game.trim(), item.title.trim()))
        .collect();
    let mut items = Vec::with_capacity(batch.items.len());
    for (item, title) in batch.items.iter().zip(&titles) {
        let task = item
            .validate(title, integration.group)
            .map_err(|e| ctx.fail(e))?;
        items.push((item.external_id.as_str(), task));
    }
    let result = register(&state.db, integration, items)
        .await
        .map_err(|e| ctx.fail(e))?;
    Ok(Json(result).into_response())
}

async fn register(
    db: &PgPool,
    integration: Integration,
    items: Vec<(&str, NewTask<'_>)>,
) -> Result<BatchResult, Error> {
    let mut tx = db.begin().await?;
    let owner = integration.owner;
    let active: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM app.users WHERE id=$1 AND active)")
            .bind(owner)
            .fetch_one(&mut *tx)
            .await?;
    if !active {
        return Err(Error::BriefingTargetMissing);
    }
    lock_board(&mut tx, owner).await?;

    let mut result = BatchResult {
        created: 0,
        skipped: 0,
    };
    let mut new_tasks = Vec::with_capacity(items.len());
    for (external_id, task) in items {
        let inserted = sqlx::query(
            "INSERT INTO app.briefing_receipts(owner_id,external_id) VALUES($1,$2)
             ON CONFLICT DO NOTHING",
        )
        .bind(owner)
        .bind(external_id)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() == 0 {
            result.skipped += 1;
        } else {
            new_tasks.push(task);
        }
    }

    if !new_tasks.is_empty() {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM app.task_groups g JOIN app.users u ON u.id=g.owner_id
             WHERE g.owner_id=$1 AND g.id=$2 AND u.active)",
        )
        .bind(owner)
        .bind(integration.group)
        .fetch_one(&mut *tx)
        .await?;
        if !exists {
            return Err(Error::BriefingTargetMissing);
        }
        let count = task_count(&mut tx, owner).await?;
        if count + new_tasks.len() as i64 > MAX_TASKS as i64 {
            return Err(Error::TaskCapacity);
        }
        for (index, task) in new_tasks.into_iter().enumerate() {
            insert_task(&mut tx, owner, count + index as i64, task).await?;
            result.created += 1;
        }
        advance_board(&mut tx, owner).await?;
    }
    tx.commit().await?;
    Ok(result)
}
