package idempotency_test

import (
	"context"
	"net/http"
	"sync/atomic"
	"testing"
	"time"

	laravel "go.laravel.com"
	"go.laravel.com/cache"
	"go.laravel.com/config"
	"go.laravel.com/db"
	"go.laravel.com/db/sqlite"
	"go.laravel.com/laraveltest"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	idempotency "github.com/WendellAdriel/laravel-idempotency/go"
)

func TestAResponseIsStoredWhenTheClientDisconnects(t *testing.T) {
	var created atomic.Int64
	var disconnect context.CancelFunc
	client := laraveltest.New(t, laravel.Options{
		Drivers:    []db.Driver{sqlite.Driver},
		Migrations: []db.Migration{{Name: "create_cache_table", Run: cache.CreateTables}},
		Packages:   []laravel.Package{idempotency.New()},
		Routes: laravel.Routes{API: func(route *routing.Router, _ *config.Config) {
			route.Post("/orders", func(*web.Request) *web.Response {
				created.Add(1)
				if disconnect != nil {
					disconnect()
				}

				return web.Created(map[string]int{"order": 1})
			}).Middleware(idempotency.Idempotent{})
		}},
	}, laraveltest.Env(map[string]string{"DATABASE_URL": "sqlite::memory:", "CACHE_STORE": "database"}), laraveltest.RefreshDatabase)
	keyed := client.WithHeader("Idempotency-Key", "disconnect")

	keyed.WithContext(func(ctx context.Context) context.Context {
		ctx, cancel := context.WithCancel(ctx)
		t.Cleanup(cancel)
		disconnect = cancel

		return ctx
	}).PostJSON("/api/orders", map[string]any{})
	disconnect = nil

	keyed.PostJSON("/api/orders", map[string]any{}).AssertCreated().AssertHeader("Idempotency-Replayed", "true")

	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}

func TestBodylessCreatedResponsesAreNotStored(t *testing.T) {
	var created atomic.Int64
	client := laraveltest.New(t, laravel.Options{
		Packages: []laravel.Package{idempotency.New()},
		Routes: laravel.Routes{API: func(route *routing.Router, _ *config.Config) {
			route.Post("/accepted", func(*web.Request) *web.Response {
				created.Add(1)

				return &web.Response{Status: http.StatusAccepted}
			}).Middleware(idempotency.Idempotent{})
		}},
	})
	keyed := client.WithHeader("Idempotency-Key", "accepted")

	keyed.PostJSON("/api/accepted", map[string]any{}).AssertAccepted()
	keyed.PostJSON("/api/accepted", map[string]any{}).AssertAccepted().AssertHeaderMissing("Idempotency-Replayed")

	if got := created.Load(); got != 2 {
		t.Errorf("the handler ran %d times, want 2", got)
	}
}

func TestKeyReturnsDistinctKeys(t *testing.T) {
	first, second := idempotency.Key(), idempotency.Key()

	if len(first) != 52 || first == second {
		t.Errorf("Key() = %q then %q, want two different 52-character keys", first, second)
	}
}

func TestABusyIndexStillStoresTheResponse(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	lock := cache.From(client.Context()).Lock("idempotent-index-lock", time.Minute)
	if acquired, err := lock.Acquire(client.Context()); !acquired || err != nil {
		t.Fatalf("Acquire() = %v, %v, want true, nil", acquired, err)
	}

	storeOrder(client, "busy")
	client.WithHeader("Idempotency-Key", "busy").
		PostJSON("/api/orders", map[string]any{"item": "busy"}).
		AssertCreated().
		AssertHeader("Idempotency-Replayed", "true")

	client.AssertNothingReported()
	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}
