use laravel::auth::{Authenticatable, Authenticate, RequestGuard};
use laravel::cache;
use laravel::foundation::ApplicationBuilder;
use laravel::hash::PasswordHash;
use laravel::http::{Json, Middleware, Next, Request, Response, StatusCode};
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

/// Reads the input before the idempotency middleware, as the CSRF check may.
#[derive(Clone)]
struct ReadInput;

impl Middleware for ReadInput {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        request.load_input().await?;
        Ok(next.run(request).await)
    }
}

/// A user the test guard finds by the `X-User` header.
#[derive(Debug, Clone)]
struct User(i64);

impl Authenticatable for User {
    type Id = i64;

    fn auth_id(&self) -> i64 {
        self.0
    }

    fn auth_password(&self) -> Option<&PasswordHash> {
        None
    }

    fn remember_token(&self) -> Option<&str> {
        None
    }
}

struct HeaderGuard;

impl RequestGuard for HeaderGuard {
    type User = User;

    fn user(&self, request: &mut Request) -> impl Future<Output = laravel::Result<Option<User>>> + Send {
        std::future::ready(Ok(request.header("x-user").and_then(|id| id.parse().ok()).map(User)))
    }
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(IdempotencyServiceProvider);
        })
        .with_services(|app| {
            app.instance(HeaderGuard);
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
                route
                    .post("/user-orders", create_order)
                    .middleware((Authenticate::via::<HeaderGuard>(), Idempotent::new()));
                route.post("/slow", create_slowly).middleware(Idempotent::new());
                route.post("/failing-stored", fail).middleware(Idempotent::new());
                route
                    .post("/read-orders", create_order)
                    .middleware((ReadInput, Idempotent::new()));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}

/// Returns how many times the handlers ran.
pub async fn orders() -> i64 {
    cache::get::<i64>("orders")
        .await
        .expect("the test cache store is in memory")
        .unwrap_or_default()
}
