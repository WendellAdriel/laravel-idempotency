//! The `Idempotent` middleware, through HTTP requests to a test application.

mod common;

use common::{create, orders};
use laravel::http::client::Attachment;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel_idempotency::Scope;
use serde_json::json;

#[laravel::test(app = create)]
async fn a_retry_replays_the_first_response(app: Application) {
    let first = app
        .post("/api/orders")
        .header("Idempotency-Key", "order-1")
        .json(json!({ "item": "book", "qty": 1 }))
        .await;
    first.assert_created().assert_header_missing("idempotency-replayed");

    let retry = app
        .post("/api/orders")
        .header("Idempotency-Key", "order-1")
        .json(json!({ "qty": 1, "item": "book" }))
        .await;
    retry.assert_created().assert_header("idempotency-replayed", "true");

    assert_eq!(number(&retry), number(&first));
    assert_eq!(orders().await, 1);
}

#[laravel::test(app = create)]
async fn reusing_a_key_with_another_payload_is_refused(app: Application) {
    let keyed = |path: &'static str, item: &'static str| {
        app.post(path)
            .header("Idempotency-Key", "order-1")
            .json(json!({ "item": item }))
    };

    keyed("/api/orders", "book").await.assert_created();
    keyed("/api/orders", "pen")
        .await
        .assert_unprocessable()
        .assert_see("Idempotency key already used with different request parameters.");
    keyed("/api/orders?coupon=X", "book").await.assert_unprocessable();

    assert_eq!(orders().await, 1);
}

#[laravel::test(app = create)]
async fn a_missing_key_is_refused_unless_the_route_makes_it_optional(app: Application) {
    app.post("/api/orders")
        .json(json!({}))
        .await
        .assert_bad_request()
        .assert_see("Missing required header: Idempotency-Key");
    app.post("/api/optional").json(json!({})).await.assert_created();
    app.post("/api/optional").json(json!({})).await.assert_created();

    assert_eq!(orders().await, 2);
}

#[laravel::test(app = create)]
async fn a_key_still_running_gets_a_conflict(app: Application) {
    let send = || app.post("/api/slow").header("Idempotency-Key", "busy").json(json!({}));

    let (first, second) = laravel::task::join!(send(), send());
    let mut statuses = [first.status().as_u16(), second.status().as_u16()];
    statuses.sort_unstable();

    assert_eq!(statuses, [201, 409]);
    let conflict = if first.status() == 409 { &first } else { &second };
    conflict.assert_header("retry-after", "1");
}

#[laravel::test(app = create)]
async fn excluded_categories_run_again(app: Application) {
    for _ in 0..2 {
        app.post("/api/failing")
            .header("Idempotency-Key", "fail")
            .json(json!({}))
            .await
            .assert_status(503);
    }
    assert_eq!(orders().await, 2);

    for _ in 0..2 {
        app.post("/api/failing-stored")
            .header("Idempotency-Key", "fail")
            .json(json!({}))
            .await
            .assert_status(503);
    }
    assert_eq!(orders().await, 3);
}

#[laravel::test(app = create)]
async fn scopes_decide_who_shares_a_key(app: Application) {
    for path in ["/api/ip-orders", "/api/orders"] {
        for ip in [[10, 0, 0, 1], [10, 0, 0, 2]] {
            app.post(path)
                .with_ip(ip)
                .header("Idempotency-Key", "shared")
                .json(json!({}))
                .await
                .assert_created()
                .assert_header_missing("idempotency-replayed");
        }
    }

    for ip in [[10, 0, 0, 1], [10, 0, 0, 2]] {
        app.post("/api/global-orders")
            .with_ip(ip)
            .header("Idempotency-Key", "shared")
            .json(json!({}))
            .await
            .assert_created();
    }

    // Guests in the user scope fall back to their IP address, and the global scope runs once...
    assert_eq!(orders().await, 5);
}

#[laravel::test(app = create)]
async fn the_key_may_come_from_a_form_field_or_another_header(app: Application) {
    let submit = || {
        app.post("/api/orders")
            .form([("item", "book"), ("_idempotency_key", "form-1")])
    };
    submit().await.assert_created();
    submit().await.assert_header("idempotency-replayed", "true");

    let resubmit = app
        .post("/api/orders")
        .form([("_idempotency_key", "form-1"), ("item", "book")])
        .await;
    resubmit.assert_header("idempotency-replayed", "true");

    for _ in 0..2 {
        app.post("/api/custom-header")
            .header("X-Request-Key", "custom")
            .json(json!({}))
            .await
            .assert_created();
    }

    assert_eq!(orders().await, 2);
}

#[laravel::test(app = create)]
async fn the_key_in_the_query_string_is_left_out_of_the_fingerprint(app: Application) {
    app.post("/api/orders?_idempotency_key=query-1")
        .json(json!({ "item": "book" }))
        .await
        .assert_created();
    app.post("/api/orders")
        .header("Idempotency-Key", "query-1")
        .json(json!({ "item": "book" }))
        .await
        .assert_header("idempotency-replayed", "true");

    assert_eq!(orders().await, 1);
}

#[laravel::test(app = create)]
async fn json_with_trailing_values_keeps_its_own_fingerprint(app: Application) {
    let send = |body: &'static str| {
        app.post("/api/orders")
            .header("Idempotency-Key", "trailing")
            .header("content-type", "application/json")
            .body(body)
    };

    send(r#"{"amount":1}"#).await.assert_created();
    send(r#"{"amount":1}{"amount":2}"#).await.assert_status(400);

    assert_eq!(orders().await, 1);
}

#[laravel::test(app = create)]
async fn put_is_idempotent_and_get_is_left_alone(app: Application) {
    for _ in 0..2 {
        app.put("/api/orders")
            .header("Idempotency-Key", "put")
            .json(json!({}))
            .await
            .assert_created();
    }
    for _ in 0..2 {
        app.get("/api/orders").header("Idempotency-Key", "get").await;
    }

    assert_eq!(orders().await, 3);
}

#[laravel::test(app = create)]
async fn stored_responses_expire_after_their_ttl(app: Application) {
    let send = || app.post("/api/short").header("Idempotency-Key", "ttl").json(json!({}));

    send().await.assert_created();
    app.travel(30.seconds());
    send().await.assert_header("idempotency-replayed", "true");
    app.travel(2.minutes());
    send().await.assert_header_missing("idempotency-replayed");

    assert_eq!(orders().await, 2);
}

#[laravel::test(app = create)]
fn keys_are_random_and_fields_carry_them() {
    let (first, second) = (laravel_idempotency::key(), laravel_idempotency::key());
    assert_eq!(first.len(), 64);
    assert_ne!(first, second);

    assert_eq!(
        laravel_idempotency::field(Some("a\"b")),
        r#"<input type="hidden" name="_idempotency_key" value="a&quot;b" autocomplete="off">"#
    );
}

#[cfg(feature = "minijinja")]
fn create_with_views() -> Application {
    Application::configure()
        .for_testing(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
        .with_providers(|providers| {
            providers.add(laravel_idempotency::IdempotencyServiceProvider);
        })
        .create()
}

#[cfg(feature = "minijinja")]
#[laravel::test(app = create_with_views)]
fn views_render_the_field_with_idempotency_field() {
    let html = laravel::view::view("form", ()).render().expect("the view renders");

    assert_eq!(
        html.as_str().trim(),
        r#"<input type="hidden" name="_idempotency_key" value="a&quot;b" autocomplete="off">"#
    );
}

/// Returns the number of the order a response describes.
fn number(response: &TestResponse) -> i64 {
    response.json()["number"]
        .as_i64()
        .expect("the handlers answer with an order number")
}

#[laravel::test(app = create)]
async fn integers_past_u64_keep_their_own_fingerprint(app: Application) {
    let send = |body: &'static str| {
        app.post("/api/orders")
            .header("Idempotency-Key", "huge")
            .header("content-type", "application/json")
            .body(body)
    };

    send(r#"{"amount":18446744073709551617}"#).await.assert_created();
    send(r#"{"amount":18446744073709551616}"#).await.assert_unprocessable();

    assert_eq!(orders().await, 1);
}

#[laravel::test(app = create)]
async fn uploads_are_fingerprinted_by_their_contents(app: Application) {
    let upload = |contents: &'static str| {
        app.post("/api/orders")
            .header("Idempotency-Key", "upload")
            .attach(
                "receipt",
                Attachment::from_data(contents.as_bytes().to_vec(), "receipt.txt"),
            )
            .form([("item", "book")])
    };

    upload("paid").await.assert_created();
    upload("paid").await.assert_header("idempotency-replayed", "true");
    upload("void").await.assert_unprocessable();

    app.post("/api/orders")
        .attach("receipt", Attachment::from_data(b"paid".to_vec(), "receipt.txt"))
        .form([("item", "book"), ("_idempotency_key", "upload")])
        .await
        .assert_header("idempotency-replayed", "true");

    assert_eq!(orders().await, 1);
}

#[laravel::test(app = create)]
async fn forms_read_by_an_earlier_middleware_are_fingerprinted_by_their_fields(app: Application) {
    let send = |item: &'static str| {
        app.post("/api/read-orders")
            .header("Idempotency-Key", "read")
            .attach("receipt", Attachment::from_data(b"paid".to_vec(), "receipt.txt"))
            .form([("item", item)])
    };

    laravel::task::timeout(5.seconds(), send("book"))
        .await
        .expect("the request finishes")
        .assert_created();
    send("book").await.assert_header("idempotency-replayed", "true");
    send("pen").await.assert_unprocessable();

    assert_eq!(orders().await, 1);
}

#[laravel::test(app = create)]
async fn logged_in_users_share_keys_across_addresses_but_not_with_each_other(app: Application) {
    let send = |user: &'static str, ip: [u8; 4]| {
        app.post("/api/user-orders")
            .with_ip(ip)
            .header("X-User", user)
            .header("Idempotency-Key", "shared")
            .json(json!({}))
    };

    send("1", [10, 0, 0, 1]).await.assert_created();
    send("1", [10, 0, 0, 2])
        .await
        .assert_header("idempotency-replayed", "true");
    send("2", [10, 0, 0, 1])
        .await
        .assert_header_missing("idempotency-replayed");

    assert_eq!(orders().await, 2);
    let entries = laravel_idempotency::entries_for(Scope::User, "1")
        .await
        .expect("the index is readable");
    assert_eq!(entries.len(), 1);
}
