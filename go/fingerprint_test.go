package idempotency_test

import (
	"net/http"
	"testing"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/laraveltest"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	idempotency "github.com/WendellAdriel/laravel-idempotency/go"
)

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

func TestJSONWithTrailingValuesKeepsItsOwnFingerprint(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{})
	keyed := client.WithHeader("Idempotency-Key", "trailing")

	keyed.PostBody("/api/orders", "application/json", []byte(`{"amount":1}`)).AssertCreated()
	keyed.PostBody("/api/orders", "application/json", []byte(`{"amount":1}{"amount":2}`)).AssertUnprocessable()

	if got := created.Load(); got != 1 {
		t.Errorf("the handler ran %d times, want 1", got)
	}
}
