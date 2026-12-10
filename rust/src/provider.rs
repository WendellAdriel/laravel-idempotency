use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::IdempotencyConfig;

/// Installs the package: its [`IdempotencyConfig`] section, the `idempotency:list` and
/// `idempotency:forget` commands, and, with the `minijinja` feature, the `idempotency_field()`
/// view function. The application refuses to start when a setting is invalid.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdempotencyServiceProvider;

impl ServiceProvider for IdempotencyServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));

        #[cfg(feature = "minijinja")]
        app.views().minijinja(|environment| {
            environment.add_function("idempotency_field", |key: Option<String>| {
                laravel::view::minijinja::Value::from_safe_string(crate::field(key.as_deref()))
            });
        });
    }

    fn boot(&self, app: &Container) -> impl Future<Output = laravel::Result<()>> + Send {
        let problems = app.config().section::<IdempotencyConfig>().problems();
        let checked = if problems.is_empty() {
            Ok(())
        } else {
            Err(laravel::Error::msg(format!(
                "the idempotency settings are invalid: {}",
                problems.join("; ")
            )))
        };

        std::future::ready(checked)
    }
}
