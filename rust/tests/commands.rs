//! The `idempotency:list` and `idempotency:forget` commands and the index behind them.

mod common;

use common::{create, orders};
use laravel::testing::prelude::*;
use laravel_idempotency::Scope;
use serde_json::json;

async fn store_order(app: &Application, ip: [u8; 4], key: &str) {
    app.post("/api/ip-orders")
        .with_ip(ip)
        .header("Idempotency-Key", key)
        .json(json!({ "item": key }))
        .await
        .assert_created();
}

#[laravel::test(app = create)]
async fn list_shows_the_stored_responses(app: Application) {
    store_order(&app, [10, 0, 0, 1], "first").await;
    app.travel(1.seconds());
    store_order(&app, [10, 0, 0, 2], "second").await;

    app.command("idempotency:list")
        .await
        .assert_successful()
        .assert_output_contains("10.0.0.1")
        .assert_output_contains("second")
        .assert_output_contains("Showing 2 of 2 entries.");
    app.command("idempotency:list --scope=ip --id=10.0.0.2")
        .await
        .assert_output_contains("second")
        .assert_output_missing("first");
    app.command("idempotency:list --limit=1")
        .await
        .assert_output_contains("second")
        .assert_output_missing("first")
        .assert_output_contains("Showing 1 of 2 entries.");
    app.command("idempotency:list --limit=0")
        .await
        .assert_output_contains("Nothing to display.");
    app.command("idempotency:list --limit=-1")
        .await
        .assert_successful()
        .assert_output_contains("Nothing to display.");
    app.command("idempotency:list --id=10.0.0.2")
        .await
        .assert_successful()
        .assert_output_contains("Showing 2 of 2 entries.");
    app.command("idempotency:list --scope=user")
        .await
        .assert_output_contains("No idempotent entries cached.");
    app.command("idempotency:list --scope=team").await.assert_exit_code(2);
}

#[laravel::test(app = create)]
async fn expired_responses_leave_the_list(app: Application) -> laravel::Result<()> {
    app.post("/api/short")
        .header("Idempotency-Key", "short")
        .json(json!({}))
        .await
        .assert_created();
    app.post("/api/orders")
        .header("Idempotency-Key", "long")
        .json(json!({}))
        .await
        .assert_created();
    assert_eq!(laravel_idempotency::entries().await?.len(), 2);

    app.travel(2.minutes());

    let left = laravel_idempotency::entries().await?;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].key, "long");
    app.command("idempotency:list")
        .await
        .assert_output_missing("short")
        .assert_output_contains("Showing 1 of 1 entries.");
    Ok(())
}

#[laravel::test(app = create)]
async fn forget_by_key_lets_the_key_run_again(app: Application) {
    store_order(&app, [10, 0, 0, 1], "order").await;

    app.command("idempotency:forget --key=order")
        .await
        .assert_successful()
        .assert_error_output_contains("Removed 1 idempotent entries.");
    store_order(&app, [10, 0, 0, 1], "order").await;

    assert_eq!(orders().await, 2);
}

#[laravel::test(app = create)]
async fn forget_keeps_other_owners_responses(app: Application) -> laravel::Result<()> {
    store_order(&app, [10, 0, 0, 1], "order").await;
    store_order(&app, [10, 0, 0, 1], "other").await;
    store_order(&app, [10, 0, 0, 2], "order").await;

    app.command("idempotency:forget --key=other").await.assert_successful();
    app.command("idempotency:forget --scope=ip --id=10.0.0.2")
        .await
        .assert_successful();
    store_order(&app, [10, 0, 0, 1], "order").await;

    assert_eq!(orders().await, 3);
    let left = laravel_idempotency::entries_for(Scope::Ip, "10.0.0.1").await?;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].key, "order");
    Ok(())
}

#[laravel::test(app = create)]
async fn forget_all_removes_every_response(app: Application) -> laravel::Result<()> {
    store_order(&app, [10, 0, 0, 1], "one").await;
    store_order(&app, [10, 0, 0, 2], "two").await;

    app.command("idempotency:forget --all --force")
        .await
        .assert_successful()
        .assert_error_output_contains("Removed 2 idempotent entries.");

    assert_eq!(laravel_idempotency::entries().await?.len(), 0);
    Ok(())
}

#[laravel::test(app = create)]
async fn forget_needs_exactly_one_mode(app: Application) {
    app.command("idempotency:forget")
        .await
        .assert_exit_code(2)
        .assert_error_output_contains("--all, --scope, or --key");
    app.command("idempotency:forget --all --key=x")
        .await
        .assert_exit_code(2);
    app.command("idempotency:forget --scope=user")
        .await
        .assert_exit_code(2)
        .assert_error_output_contains("--id");
    app.command("idempotency:forget --scope=ip --id=")
        .await
        .assert_exit_code(2)
        .assert_error_output_contains("--id");
    app.command("idempotency:forget --key=")
        .await
        .assert_exit_code(2)
        .assert_error_output_contains("--all, --scope, or --key");
    app.command("idempotency:forget --all")
        .expects_confirmation("Remove every stored idempotent response?", false)
        .await
        .assert_successful()
        .assert_output_contains("Aborted.");
}
