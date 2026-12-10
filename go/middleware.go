package idempotency

import (
	"context"
	"net/http"
	"slices"
	"time"

	"go.laravel.com/auth"
	"go.laravel.com/cache"
	"go.laravel.com/date"
	"go.laravel.com/web"
)

// Requirement decides whether a route needs an idempotency key.
type Requirement int

const (
	// DefaultKey follows [Config.Required].
	DefaultKey Requirement = iota
	// RequireKey answers requests without a key with a 400.
	RequireKey
	// OptionalKey lets requests without a key run as usual.
	OptionalKey
)

// Idempotent stores the first response for each idempotency key and replays
// it for every retry with the same key. It only acts on POST, PUT, and PATCH
// requests. Each zero field uses the package's [Config], so the zero value
// applies the application's settings:
//
//	route.Post("/orders", orders.Store).Middleware(idempotency.Idempotent{})
//	route.Post("/payments", payments.Store).Middleware(idempotency.Idempotent{
//		TTL:       24 * time.Hour,
//		DontCache: []idempotency.Category{idempotency.ServerError},
//	})
//
// A retry whose payload differs from the first request's gets a 422, and a
// retry that arrives while the first request still runs gets a 409 with a
// Retry-After header. Replayed responses carry Idempotency-Replayed: true.
//
// Only buffered responses are stored. Streams, files, and downloads run again
// on every retry, as does any response other than a 1xx, 204, or 3xx that has
// no body.
//
// The middleware locks each key through the application's cache, so servers
// that share keys must share a cache store, such as database or redis.
type Idempotent struct {
	// TTL replaces [Config.TTL] for the route.
	TTL time.Duration
	// KeyRequirement replaces [Config.Required] for the route.
	KeyRequirement Requirement
	// Scope replaces [Config.Scope] for the route.
	Scope Scope
	// Header replaces [Config.Header] for the route.
	Header string
	// LockTimeout replaces [Config.LockTimeout] for the route.
	LockTimeout time.Duration
	// DontCache replaces [Config.DontCache] for the route when it isn't nil.
	// An empty, non-nil slice, DontCache: []idempotency.Category{}, stores
	// every response even when the config skips some.
	DontCache []Category
}

// Handle runs the request once per idempotency key.
func (m Idempotent) Handle(r *web.Request, next web.Next) *web.Response {
	if !slices.Contains([]string{http.MethodPost, http.MethodPut, http.MethodPatch}, r.Method) {
		return next(r)
	}

	manager := From(r)
	cfg := m.resolve(manager.Config())
	if err := cfg.validate(); err != nil {
		return web.Fail(err)
	}

	clientKey := r.Header.Get(cfg.Header)
	if clientKey == "" {
		key, err := inputKey(r, cfg.Input)
		if err != nil {
			return web.Fail(err)
		}
		clientKey = key
	}
	if clientKey == "" {
		if !cfg.Required {
			return next(r)
		}

		return web.Fail(&web.Error{Status: http.StatusBadRequest, Message: "Missing required header: " + cfg.Header})
	}

	who := ownerOf(r, cfg.Scope)
	storageKey := storageKeyOf(r, who, cfg.Header, clientKey)
	signature, err := fingerprint(r, cfg.Input)
	if err != nil {
		return web.Fail(err)
	}

	store := cache.From(r)
	if res := replay(r, store, storageKey, signature); res != nil {
		return res
	}

	lock := store.Lock(lockKey(storageKey), cfg.LockTimeout)
	acquired, err := lock.Acquire(r)
	if err != nil {
		return web.Fail(err)
	}
	if !acquired {
		return web.Fail(&web.Error{
			Status:  http.StatusConflict,
			Message: "A request with this idempotency key is currently being processed.",
			Header:  http.Header{"Retry-After": {"1"}},
		})
	}
	defer func() { _, _ = lock.Release(r) }() // The lock expires on its own if the release fails.

	// A retry may have missed the cache just before the first request stored
	// its response and released the lock.
	if res := replay(r, store, storageKey, signature); res != nil {
		return res
	}

	res := next(r)
	if !storable(res, cfg.DontCache) {
		return res
	}

	// A client that disconnects cancels r, but its retry still needs the
	// response, so the writes outlive the request.
	ctx := context.WithoutCancel(r)
	if err := store.Put(ctx, responseKey(storageKey), newStoredResponse(res, signature), cfg.TTL); err != nil {
		r.Report(err)

		return res
	}

	now := date.Now(r)
	err = manager.remember(ctx, who, Entry{
		Scope:      who.scope,
		Identifier: who.identifier,
		Key:        clientKey,
		Route:      routeOf(r),
		Method:     r.Method,
		Status:     statusOf(res),
		CreatedAt:  now,
		ExpiresAt:  now.Add(cfg.TTL),
		storageKey: storageKey,
	})
	if err != nil {
		r.Report(err)
	}

	return res
}

// replay returns the stored response for storageKey, a 422 when it was stored
// for another payload, or nil when nothing is stored.
func replay(r *web.Request, store *cache.Cache, storageKey, signature string) *web.Response {
	stored, found, err := store.Get[storedResponse](r, responseKey(storageKey))
	switch {
	case err != nil:
		return web.Fail(err)
	case !found:
		return nil
	case stored.Fingerprint != signature:
		return web.Fail(&web.Error{
			Status:  http.StatusUnprocessableEntity,
			Message: "Idempotency key already used with different request parameters.",
		})
	default:
		return stored.response()
	}
}

func (m Idempotent) resolve(cfg Config) Config {
	if m.TTL != 0 {
		cfg.TTL = m.TTL
	}
	switch m.KeyRequirement {
	case RequireKey:
		cfg.Required = true
	case OptionalKey:
		cfg.Required = false
	case DefaultKey:
	}
	if m.Scope != "" {
		cfg.Scope = m.Scope
	}
	if m.Header != "" {
		cfg.Header = m.Header
	}
	if m.LockTimeout != 0 {
		cfg.LockTimeout = m.LockTimeout
	}
	if m.DontCache != nil {
		cfg.DontCache = m.DontCache
	}

	return cfg
}

// owner is whose key a request uses: a scope and, outside the global scope,
// the user's ID or the client's IP address.
type owner struct {
	scope      Scope
	identifier string
}

func ownerOf(r *web.Request, scope Scope) owner {
	switch scope {
	case ScopeGlobal:
		return owner{scope: ScopeGlobal}
	case ScopeUser:
		if id := auth.ID(r); id != "" {
			return owner{scope: ScopeUser, identifier: id}
		}
	case ScopeIP:
	}

	return owner{scope: ScopeIP, identifier: r.IP()}
}

func (o owner) String() string {
	if o.scope == ScopeGlobal {
		return string(ScopeGlobal)
	}

	return string(o.scope) + ":" + o.identifier
}

// inputKey reads the key from the query string or the body field input, for
// forms that send it with the idempotencyField view function.
func inputKey(r *web.Request, input string) (string, error) {
	if key := r.URL.Query().Get(input); key != "" {
		return key, nil
	}

	fields, err := r.Bind[map[string]any]()
	if err != nil {
		return "", err
	}
	key, _ := fields[input].(string)

	return key, nil
}

// storable reports whether res can be replayed later. Streams and files have
// no buffered body, so a nil body is only stored for 1xx, 204, and 3xx
// responses, which have no body to lose.
func storable(res *web.Response, dontCache []Category) bool {
	status := statusOf(res)
	if slices.Contains(dontCache, CategoryOf(status)) {
		return false
	}
	if res.Body != nil {
		return true
	}

	return status < http.StatusOK || status == http.StatusNoContent || (status >= http.StatusMultipleChoices && status < http.StatusBadRequest)
}

func statusOf(res *web.Response) int {
	if res.Status == 0 {
		return http.StatusOK
	}

	return res.Status
}

func routeOf(r *web.Request) string {
	route := r.Route()
	switch {
	case route.Name != "":
		return route.Name
	case route.URI != "":
		return route.Domain + route.URI
	default:
		return r.URL.Path
	}
}
