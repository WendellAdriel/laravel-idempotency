use laravel::cache;
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Json, StatusCode};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel_idempotency::{Category, IdempotencyServiceProvider, Idempotent, Scope};
use serde_json::{Value, json};

/// Each handler numbers the orders it creates, so a test sees how often handlers ran.
async fn create_order() -> laravel::Result<(StatusCode, Json<Value>)> {
    let number = cache::increment_or_add("orders", 1, 1.hours()).await?;

    Ok((StatusCode::CREATED, Json(json!({ "number": number }))))
}

async fn create_slowly() -> laravel::Result<(StatusCode, Json<Value>)> {
    laravel::task::sleep(300.milliseconds()).await;

    create_order().await
}

async fn fail() -> laravel::Result<()> {
    cache::increment_or_add("orders", 1, 1.hours()).await?;

    Err(laravel::abort(StatusCode::SERVICE_UNAVAILABLE))
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(IdempotencyServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/orders", create_order).middleware(Idempotent::new());
                route.put("/orders", create_order).middleware(Idempotent::new());
                route.get("/orders", create_order).middleware(Idempotent::new());
                route
                    .post("/ip-orders", create_order)
                    .middleware(Idempotent::new().scope(Scope::Ip));
                route
                    .post("/global-orders", create_order)
                    .middleware(Idempotent::new().scope(Scope::Global));
                route
                    .post("/optional", create_order)
                    .middleware(Idempotent::new().optional());
                route
                    .post("/short", create_order)
                    .middleware(Idempotent::new().ttl(1.minutes()));
                route
                    .post("/custom-header", create_order)
                    .middleware(Idempotent::new().header("X-Request-Key"));
                route
                    .post("/failing", fail)
                    .middleware(Idempotent::new().dont_cache([Category::ServerError]));
                route.post("/slow", create_slowly).middleware(Idempotent::new());
                route.post("/failing-stored", fail).middleware(Idempotent::new());
            });
        })
}

pub fn create() -> Application {
    configure().create()
}

/// Returns the number of the order a response describes.
pub fn number(response: &TestResponse) -> i64 {
    response.json()["number"]
        .as_i64()
        .expect("the handlers answer with an order number")
}

/// Returns how many times the handlers ran.
pub async fn orders() -> i64 {
    cache::get::<i64>("orders")
        .await
        .expect("the test cache store is in memory")
        .unwrap_or_default()
}
