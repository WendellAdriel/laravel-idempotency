// Package idempotency makes retried POST, PUT, and PATCH requests safe in a
// Laravel Go application. A client sends a key in the Idempotency-Key header.
// The first response for that key is stored, and every retry with the same key
// gets the stored response back instead of running the handler again.
//
// Install the package, then add [Idempotent] to the routes it protects:
//
//	laravel.Options{
//		Packages: []laravel.Package{idempotency.New()},
//	}
//
//	route.Post("/orders", orders.Store).Middleware(idempotency.Idempotent{})
package idempotency

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"html/template"
	"strconv"
	"time"

	laravel "go.laravel.com"
)

// Config is the package's settings. [Idempotent] uses them for every field it
// leaves unset.
type Config struct {
	// TTL is how long a stored response is replayed. IDEMPOTENCY_TTL sets it in
	// seconds, and it is one hour unless set.
	TTL time.Duration
	// Required answers requests without a key with a 400. IDEMPOTENCY_REQUIRED
	// sets it, and it is on unless set. When it is off, requests without a key
	// run as usual.
	Required bool
	// Scope decides whose requests share keys. IDEMPOTENCY_SCOPE sets it, and
	// it is [ScopeUser] unless set.
	Scope Scope
	// Header is the request header that carries the key. IDEMPOTENCY_HEADER
	// sets it, and it is Idempotency-Key unless set.
	Header string
	// Input is the form or JSON field read when the header is missing, such
	// as the field that the idempotencyField view function renders.
	// IDEMPOTENCY_INPUT sets it, and it is _idempotency_key unless set.
	Input string
	// LockTimeout is how long a request holds its key while it runs. A retry
	// with the same key in that time gets a 409. IDEMPOTENCY_LOCK_TIMEOUT sets
	// it in seconds, and it is ten seconds unless set.
	LockTimeout time.Duration
	// DontCache lists the response categories that aren't stored, so a client
	// may retry after them instead of getting the same response back. It is
	// empty unless set, so every response is stored.
	DontCache []Category
}

// Manager holds the package's [Config]. Install it with
// laravel.Options.Packages and reach it with [From].
type Manager struct {
	configure []func(cfg *Config)
	config    Config
}

// New returns the package. Each configure function changes the settings that
// the package read from the environment:
//
//	idempotency.New(func(cfg *idempotency.Config) {
//		cfg.DontCache = []idempotency.Category{idempotency.ServerError}
//	})
func New(configure ...func(cfg *Config)) *Manager {
	m := &Manager{configure: configure}
	m.config = m.apply(defaults())

	return m
}

// From returns the Manager installed on ctx's application. It panics when the
// application didn't install the package.
func From(ctx context.Context) *Manager {
	return laravel.ServicesOf[*Manager](ctx)
}

// Register installs the package in an application. It refuses to start the
// application when a setting is invalid.
func (m *Manager) Register(app *laravel.Registrar) error {
	env := app.Env()
	fallback := defaults()
	m.config = m.apply(Config{
		TTL:         env.Value("IDEMPOTENCY_TTL", fallback.TTL, parseSeconds),
		Required:    env.Bool("IDEMPOTENCY_REQUIRED", fallback.Required),
		Scope:       env.Value("IDEMPOTENCY_SCOPE", fallback.Scope, ParseScope),
		Header:      env.String("IDEMPOTENCY_HEADER", fallback.Header),
		Input:       env.String("IDEMPOTENCY_INPUT", fallback.Input),
		LockTimeout: env.Value("IDEMPOTENCY_LOCK_TIMEOUT", fallback.LockTimeout, parseSeconds),
	})

	if err := m.config.validate(); err != nil {
		return err
	}

	app.Services(m)
	app.Commands(&listCommand{}, &forgetCommand{})
	app.ViewFuncs(func(context.Context) template.FuncMap {
		return template.FuncMap{"idempotencyField": m.Field}
	})

	return nil
}

// Config returns the package's settings.
func (m *Manager) Config() Config {
	return m.config
}

// Field returns a hidden form input that carries an idempotency key, so a form
// submitted twice is processed once. It uses key when given, or a new [Key].
// Views call it as idempotencyField:
//
//	<form method="POST" action="/orders">
//		{{idempotencyField}}
//	</form>
func (m *Manager) Field(key ...string) template.HTML {
	value := Key()
	if len(key) > 0 && key[0] != "" {
		value = key[0]
	}

	return template.HTML(fmt.Sprintf( //nolint:gosec // Both values are escaped.
		`<input type="hidden" name="%s" value="%s" autocomplete="off">`,
		template.HTMLEscapeString(m.config.Input),
		template.HTMLEscapeString(value),
	))
}

// Key returns a new random idempotency key for a client to send.
func Key() string {
	return rand.Text() + rand.Text()
}

func (m *Manager) apply(cfg Config) Config {
	for _, change := range m.configure {
		change(&cfg)
	}

	return cfg
}

func defaults() Config {
	return Config{
		TTL:         time.Hour,
		Required:    true,
		Scope:       ScopeUser,
		Header:      "Idempotency-Key",
		Input:       "_idempotency_key",
		LockTimeout: 10 * time.Second,
	}
}

func (c Config) validate() error {
	var errs []error
	if c.TTL < time.Second {
		errs = append(errs, errors.New("idempotency: the TTL must be at least one second: set IDEMPOTENCY_TTL or Config.TTL"))
	}
	if c.LockTimeout < time.Second {
		errs = append(errs, errors.New("idempotency: the lock timeout must be at least one second: set IDEMPOTENCY_LOCK_TIMEOUT or Config.LockTimeout"))
	}
	if !c.Scope.valid() {
		errs = append(errs, fmt.Errorf("idempotency: %q isn't a scope: set IDEMPOTENCY_SCOPE or Config.Scope to user, ip, or global", c.Scope))
	}
	if c.Header == "" {
		errs = append(errs, errors.New("idempotency: the header is empty: set IDEMPOTENCY_HEADER or Config.Header"))
	}
	for _, category := range c.DontCache {
		if !category.valid() {
			errs = append(errs, fmt.Errorf("idempotency: %q isn't a response category: use one of the Category constants in Config.DontCache", category))
		}
	}

	return errors.Join(errs...)
}

func parseSeconds(value string) (time.Duration, error) {
	seconds, err := strconv.Atoi(value)
	if err != nil {
		return 0, fmt.Errorf("%q isn't a whole number of seconds", value)
	}

	return time.Duration(seconds) * time.Second, nil
}
