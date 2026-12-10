package idempotency_test

import (
	"net/http"
	"net/url"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/laraveltest"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	idempotency "github.com/WendellAdriel/laravel-idempotency/go"
)

type user struct{ id string }

func (u user) AuthIdentifier() string    { return u.id }
func (u user) AuthPassword() string      { return "" }
func (u user) AuthRememberToken() string { return "" }

type order struct {
	Number int64 `json:"number"`
}

// newApp serves POST /api/orders behind middleware, numbering each order the
// handler creates, and returns how many orders it created so far.
func newApp(t *testing.T, middleware idempotency.Idempotent, with ...laraveltest.Option) (*laraveltest.Client, *atomic.Int64) {
	t.Helper()

	var created atomic.Int64
	client := laraveltest.New(t, laravel.Options{
		Packages: []laravel.Package{idempotency.New()},
		Routes: laravel.Routes{API: func(route *routing.Router, _ *config.Config) {
			route.Post("/orders", func(*web.Request) *web.Response {
				return web.Created(order{Number: created.Add(1)})
			}).Middleware(middleware)
			route.Get("/orders", func(*web.Request) *web.Response {
				return web.JSON(order{Number: created.Add(1)})
			}).Middleware(middleware)
			route.Post("/failing", func(*web.Request) *web.Response {
				created.Add(1)

				return web.Abort(http.StatusServiceUnavailable)
			}).Middleware(middleware)
		}},
	}, with...)

	return client, &created
}

func TestARetryReplaysTheFirstResponse(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	keyed := client.WithHeader("Idempotency-Key", "order-1")

	first := keyed.PostJSON("/api/orders", map[string]any{"item": "book", "qty": 1}).AssertCreated()
	first.AssertHeaderMissing("Idempotency-Replayed")

	retry := keyed.PostJSON("/api/orders", map[string]any{"qty": 1, "item": "book"}).AssertCreated()
	retry.AssertHeader("Idempotency-Replayed", "true")

	if retry.Body != first.Body {
		t.Errorf("retry body = %q, want the first body %q", retry.Body, first.Body)
	}
	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}

func TestReusingAKeyWithAnotherPayloadIsRefused(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	keyed := client.WithHeader("Idempotency-Key", "order-1")

	keyed.PostJSON("/api/orders", map[string]any{"item": "book"}).AssertCreated()
	keyed.PostJSON("/api/orders", map[string]any{"item": "pen"}).AssertUnprocessable()
	keyed.PostJSON("/api/orders?coupon=X", map[string]any{"item": "book"}).AssertUnprocessable()

	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}

func TestTheKeyRequirement(t *testing.T) {
	tests := []struct {
		name        string
		middleware  idempotency.Idempotent
		env         map[string]string
		wantStatus  int
		wantCreated int64
	}{
		{name: "required by default", wantStatus: http.StatusBadRequest},
		{name: "optional route", middleware: idempotency.Idempotent{KeyRequirement: idempotency.OptionalKey}, wantStatus: http.StatusCreated, wantCreated: 1},
		{name: "optional by config", env: map[string]string{"IDEMPOTENCY_REQUIRED": "false"}, wantStatus: http.StatusCreated, wantCreated: 1},
		{name: "route requires over config", middleware: idempotency.Idempotent{KeyRequirement: idempotency.RequireKey}, env: map[string]string{"IDEMPOTENCY_REQUIRED": "false"}, wantStatus: http.StatusBadRequest},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			client, created := newApp(t, test.middleware, laraveltest.Env(test.env))

			client.PostJSON("/api/orders", map[string]any{"item": "book"}).AssertStatus(test.wantStatus)

			if got := created.Load(); got != test.wantCreated {
				t.Errorf("the handler ran %d times, want %d", got, test.wantCreated)
			}
		})
	}
}

func TestAKeyStillRunningAnswersWithAConflict(t *testing.T) {
	var inner *laraveltest.Client
	var retryStatus int
	var retryAfter string
	client := laraveltest.New(t, laravel.Options{
		Packages: []laravel.Package{idempotency.New()},
		Routes: laravel.Routes{API: func(route *routing.Router, _ *config.Config) {
			route.Post("/orders", func(*web.Request) *web.Response {
				retry := inner.PostJSON("/api/orders", map[string]any{})
				retryStatus, retryAfter = retry.Status, retry.Header.Get("Retry-After")

				return web.Created(order{Number: 1})
			}).Middleware(idempotency.Idempotent{})
		}},
	})
	inner = client.WithHeader("Idempotency-Key", "slow")

	inner.PostJSON("/api/orders", map[string]any{}).AssertCreated()

	if retryStatus != http.StatusConflict || retryAfter != "1" {
		t.Errorf("retry while running = %d with Retry-After %q, want 409 with Retry-After 1", retryStatus, retryAfter)
	}
}

func TestDontCacheLetsClientsRetry(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{DontCache: []idempotency.Category{idempotency.ServerError}})
	keyed := client.WithHeader("Idempotency-Key", "flaky")

	keyed.PostJSON("/api/failing", map[string]any{}).AssertStatus(http.StatusServiceUnavailable)
	keyed.PostJSON("/api/failing", map[string]any{}).AssertStatus(http.StatusServiceUnavailable).AssertHeaderMissing("Idempotency-Replayed")

	if got := created.Load(); got != 2 {
		t.Errorf("the handler ran %d times, want 2", got)
	}
}

func TestErrorResponsesAreReplayedByDefault(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	keyed := client.WithHeader("Idempotency-Key", "flaky")

	keyed.PostJSON("/api/failing", map[string]any{})
	keyed.PostJSON("/api/failing", map[string]any{}).AssertStatus(http.StatusServiceUnavailable).AssertHeader("Idempotency-Replayed", "true")

	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}

func TestScopesDecideWhoSharesAKey(t *testing.T) {
	tests := []struct {
		name        string
		scope       idempotency.Scope
		first       func(c *laraveltest.Client) *laraveltest.Client
		second      func(c *laraveltest.Client) *laraveltest.Client
		wantCreated int64
	}{
		{
			name:  "users keep their own keys",
			scope: idempotency.ScopeUser,
			first: func(c *laraveltest.Client) *laraveltest.Client { return c.ActingAs(&user{id: "1"}) },
			second: func(c *laraveltest.Client) *laraveltest.Client {
				return c.ActingAs(&user{id: "2"})
			},
			wantCreated: 2,
		},
		{
			name:        "the same user shares keys across addresses",
			scope:       idempotency.ScopeUser,
			first:       func(c *laraveltest.Client) *laraveltest.Client { return c.ActingAs(&user{id: "1"}).WithIP("10.0.0.1") },
			second:      func(c *laraveltest.Client) *laraveltest.Client { return c.ActingAs(&user{id: "1"}).WithIP("10.0.0.2") },
			wantCreated: 1,
		},
		{
			name:        "guests fall back to their address",
			scope:       idempotency.ScopeUser,
			first:       func(c *laraveltest.Client) *laraveltest.Client { return c.WithIP("10.0.0.1") },
			second:      func(c *laraveltest.Client) *laraveltest.Client { return c.WithIP("10.0.0.2") },
			wantCreated: 2,
		},
		{
			name:        "the global scope shares keys between everyone",
			scope:       idempotency.ScopeGlobal,
			first:       func(c *laraveltest.Client) *laraveltest.Client { return c.WithIP("10.0.0.1") },
			second:      func(c *laraveltest.Client) *laraveltest.Client { return c.ActingAs(&user{id: "2"}).WithIP("10.0.0.2") },
			wantCreated: 1,
		},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			client, created := newApp(t, idempotency.Idempotent{Scope: test.scope})
			keyed := client.WithHeader("Idempotency-Key", "shared")

			test.first(keyed).PostJSON("/api/orders", map[string]any{"item": "book"}).AssertCreated()
			test.second(keyed).PostJSON("/api/orders", map[string]any{"item": "book"}).AssertCreated()

			if got := created.Load(); got != test.wantCreated {
				t.Errorf("the handler ran %d times, want %d", got, test.wantCreated)
			}
		})
	}
}

func TestFormsSendTheKeyInAField(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})

	first := client.Post("/api/orders", url.Values{"item": {"book"}, "_idempotency_key": {"form-1"}}).AssertCreated()
	retry := client.Post("/api/orders", url.Values{"_idempotency_key": {"form-1"}, "item": {"book"}}).AssertCreated()

	if retry.Body != first.Body || created.Load() != 1 {
		t.Errorf("the form retry ran the handler again: created %d orders", created.Load())
	}
}

func TestTheKeyFieldIsLeftOutOfTheFingerprint(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	keyed := client.WithHeader("Idempotency-Key", "header-1")

	keyed.Post("/api/orders", url.Values{"item": {"book"}, "_idempotency_key": {"rendered-1"}}).AssertCreated()
	keyed.Post("/api/orders", url.Values{"item": {"book"}, "_idempotency_key": {"rendered-2"}}).AssertCreated().AssertHeader("Idempotency-Replayed", "true")
	keyed.PostJSON("/api/orders", map[string]any{"item": "book", "_idempotency_key": "rendered-3"}).AssertUnprocessable()

	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}

func TestReadsAreNeverIntercepted(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	keyed := client.WithHeader("Idempotency-Key", "read")

	keyed.Get("/api/orders").AssertOK()
	keyed.Get("/api/orders").AssertOK().AssertHeaderMissing("Idempotency-Replayed")

	if got := created.Load(); got != 2 {
		t.Errorf("the handler ran %d times, want 2", got)
	}
}

func TestStoredResponsesExpireAfterTheTTL(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{TTL: time.Minute})
	keyed := client.WithHeader("Idempotency-Key", "short")

	keyed.PostJSON("/api/orders", map[string]any{}).AssertCreated()
	client.Travel(time.Minute + time.Second)
	keyed.PostJSON("/api/orders", map[string]any{}).AssertCreated().AssertHeaderMissing("Idempotency-Replayed")

	if got := created.Load(); got != 2 {
		t.Errorf("the handler ran %d times, want 2", got)
	}
}

func TestInvalidSettingsStopTheApplication(t *testing.T) {
	_, err := laravel.New(laravel.Options{
		Config:   laraveltest.Config(),
		Env:      config.NewEnv(map[string]string{"IDEMPOTENCY_SCOPE": "team", "IDEMPOTENCY_TTL": "0"}),
		Packages: []laravel.Package{idempotency.New()},
	})

	if err == nil || !strings.Contains(err.Error(), "IDEMPOTENCY_SCOPE") || !strings.Contains(err.Error(), "IDEMPOTENCY_TTL") {
		t.Errorf("laravel.New() error = %v, want errors naming IDEMPOTENCY_SCOPE and IDEMPOTENCY_TTL", err)
	}
}

func TestFieldRendersAHiddenInput(t *testing.T) {
	field := string(idempotency.New().Field(`a"b`))

	if field != `<input type="hidden" name="_idempotency_key" value="a&#34;b" autocomplete="off">` {
		t.Errorf("Field() = %s, want an escaped hidden input", field)
	}
	if len(idempotency.Key()) != 52 {
		t.Errorf("Key() has %d characters, want 52", len(idempotency.Key()))
	}
}
