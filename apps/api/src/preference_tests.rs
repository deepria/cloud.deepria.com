use super::{Browser, ORIGIN, json_body};
use axum::http::{Method, StatusCode};
use serde_json::json;
use uuid::Uuid;

pub(super) async fn verify_preferences(browser: &Browser, a: &str, b: &str) {
    let second_device = browser.login(1101).await;
    let group = Uuid::new_v4();
    for (kind, value) in [
        (
            "memo-snippets",
            json!([{"id":"x","name":"회의","text":"## 회의"}]),
        ),
        ("task-collapsed-groups", json!([group, "none"])),
        (
            "task-tab-groups",
            json!([{"id":Uuid::new_v4(),"name":"업무","tabs":[group],"collapsed":true}]),
        ),
    ] {
        let path = format!("/api/preferences/{kind}");
        assert_eq!(
            browser
                .call(Method::GET, &path, "", None, None)
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
        let input = json!({"version":0,"value":value});
        assert_eq!(
            browser
                .call(
                    Method::PUT,
                    &path,
                    a,
                    Some("https://other.invalid"),
                    Some(input.clone())
                )
                .await
                .status(),
            StatusCode::FORBIDDEN
        );
        let stored = json!({"version":1,"value":value});
        let created = browser
            .call(Method::PUT, &path, a, Some(ORIGIN), Some(input.clone()))
            .await;
        assert_eq!(created.headers()["cache-control"], "no-store");
        assert_eq!(json_body(created, StatusCode::OK).await, stored);
        assert_eq!(
            json_body(
                browser
                    .call(Method::GET, &path, &second_device, None, None)
                    .await,
                StatusCode::OK
            )
            .await,
            stored
        );
        assert_eq!(
            json_body(
                browser.call(Method::GET, &path, b, None, None).await,
                StatusCode::OK
            )
            .await,
            json!({"version":0,"value":null})
        );
        assert_eq!(
            browser
                .call(Method::PUT, &path, a, Some(ORIGIN), Some(input))
                .await
                .status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            json_body(
                browser
                    .call(
                        Method::PUT,
                        &path,
                        &second_device,
                        Some(ORIGIN),
                        Some(json!({"version":1,"value":[]}))
                    )
                    .await,
                StatusCode::OK
            )
            .await,
            json!({"version":2,"value":[]})
        );
    }
}
