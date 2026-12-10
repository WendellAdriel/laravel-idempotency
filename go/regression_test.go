package idempotency_test

import (
	"context"
	"net/http"
	"sync/atomic"
	"testing"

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

func TestLargeIntegersKeepTheirOwnFingerprint(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	keyed := client.WithHeader("Idempotency-Key", "amount")

	keyed.PostBody("/api/orders", "application/json", []byte(`{"amount":9007199254740993}`)).AssertCreated()
	keyed.PostBody("/api/orders", "application/json", []byte(`{"amount":9007199254740992}`)).AssertUnprocessable()

	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}

func TestMalformedJSONWithoutAHeaderIsNotReportedAsAMissingKey(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})

	res := client.PostBody("/api/orders", "application/json", []byte(`{"item":`))

	if res.Status == http.StatusCreated || created.Load() != 0 {
		t.Fatalf("malformed JSON ran the handler, status %d", res.Status)
	}
	res.AssertDontSee("Missing required header")
}

func TestHandlersStillReadTheirInput(t *testing.T) {
	type input struct {
		Item string `json:"item"`
	}
	var got []string
	client := laraveltest.New(t, laravel.Options{
		Packages: []laravel.Package{idempotency.New()},
		Routes: laravel.Routes{API: func(route *routing.Router, _ *config.Config) {
			route.Post("/orders", func(r *web.Request) *web.Response {
				in, err := r.Bind[input]()
				if err != nil {
					return web.Fail(err)
				}
				got = append(got, in.Item)

				return web.Created(in)
			}).Middleware(idempotency.Idempotent{})
		}},
	})

	client.WithHeader("Idempotency-Key", "json").PostJSON("/api/orders", map[string]any{"item": "book"}).AssertCreated()
	client.Post("/api/orders", map[string][]string{"item": {"pen"}, "_idempotency_key": {"form"}}).AssertCreated()

	if len(got) != 2 || got[0] != "book" || got[1] != "pen" {
		t.Errorf("handlers read %v, want [book pen]", got)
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
