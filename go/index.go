package idempotency

import (
	"context"
	"errors"
	"maps"
	"slices"
	"strings"
	"time"

	"go.laravel.com/cache"
	"go.laravel.com/date"
)

// The index lists stored responses by owner, so they can be listed and
// forgotten. Each owner's entries live under one key, and a registry records
// every owner with its latest expiration. Writers take the owner's lock before
// the registry's.
const (
	registryKey     = "idempotent-index:scopes"
	entryPrefix     = "idempotent-index:"
	registryLock    = "idempotent-index-lock"
	ownerLockPrefix = registryLock + ":scope:"
	lockLease       = time.Minute
	lockWait        = 5 * time.Second
)

// Entry describes a stored response.
type Entry struct {
	// Scope and Identifier name whose key it is. Identifier is empty in the
	// global scope.
	Scope      Scope  `json:"scope"`
	Identifier string `json:"identifier"`
	// Key is the idempotency key the client sent.
	Key string `json:"key"`
	// Route is the route's name, or its URI when it has none.
	Route  string `json:"route"`
	Method string `json:"method"`
	Status int    `json:"status"`
	// CreatedAt is when the response was stored, and ExpiresAt when it
	// stops being replayed.
	CreatedAt time.Time `json:"created_at"`
	ExpiresAt time.Time `json:"expires_at"`

	storageKey string
}

// Entries returns every stored response that hasn't expired.
func (m *Manager) Entries(ctx context.Context) ([]Entry, error) {
	owners, err := m.owners(ctx)
	if err != nil {
		return nil, err
	}

	var all []Entry
	for _, who := range owners {
		entries, err := m.EntriesFor(ctx, who.scope, who.identifier)
		if err != nil {
			return nil, err
		}
		all = append(all, entries...)
	}

	return all, nil
}

// EntriesFor returns the stored responses of one owner: a user ID in
// [ScopeUser], an IP address in [ScopeIP], or any identifier in [ScopeGlobal].
func (m *Manager) EntriesFor(ctx context.Context, scope Scope, identifier string) ([]Entry, error) {
	who := ownerFor(scope, identifier)
	var active map[string]Entry
	err := withLock(ctx, ownerLockPrefix+who.String(), func(ctx context.Context) error {
		entries, err := loadEntries(ctx, who)
		if err != nil {
			return err
		}
		active = unexpired(ctx, entries)
		if len(active) == len(entries) {
			return nil
		}

		return withLock(ctx, registryLock, func(ctx context.Context) error {
			return saveEntries(ctx, who, active)
		})
	})

	return slices.Collect(maps.Values(active)), err
}

// Forget removes the stored responses of one owner, so their keys run again,
// and returns how many it removed.
func (m *Manager) Forget(ctx context.Context, scope Scope, identifier string) (int, error) {
	return forgetWhere(ctx, ownerFor(scope, identifier), func(Entry) bool { return true })
}

// ForgetKey removes the stored responses for an idempotency key in every
// scope, and returns how many it removed.
func (m *Manager) ForgetKey(ctx context.Context, key string) (int, error) {
	return m.forgetEach(ctx, func(entry Entry) bool { return entry.Key == key })
}

// Flush removes every stored response, and returns how many it removed.
func (m *Manager) Flush(ctx context.Context) (int, error) {
	return m.forgetEach(ctx, func(Entry) bool { return true })
}

func (m *Manager) forgetEach(ctx context.Context, match func(Entry) bool) (int, error) {
	owners, err := m.owners(ctx)
	if err != nil {
		return 0, err
	}

	removed := 0
	for _, who := range owners {
		count, err := forgetWhere(ctx, who, match)
		removed += count
		if err != nil {
			return removed, err
		}
	}

	return removed, nil
}

// remember adds an entry to the index. Indexing is bookkeeping, so when a lock
// stays busy it skips the entry: the response is still replayed, but the
// commands don't see it.
func (m *Manager) remember(ctx context.Context, who owner, entry Entry) error {
	err := withLock(ctx, ownerLockPrefix+who.String(), func(ctx context.Context) error {
		return withLock(ctx, registryLock, func(ctx context.Context) error {
			entries, err := loadEntries(ctx, who)
			if err != nil {
				return err
			}
			entries = unexpired(ctx, entries)
			entries[entry.storageKey] = entry

			return saveEntries(ctx, who, entries)
		})
	})
	if _, busy := errors.AsType[*cache.LockTimeoutError](err); busy {
		return nil
	}

	return err
}

func (m *Manager) owners(ctx context.Context) ([]owner, error) {
	var registry map[string]time.Time
	err := withLock(ctx, registryLock, func(ctx context.Context) error {
		var err error
		registry, err = loadRegistry(ctx)

		return err
	})
	if err != nil {
		return nil, err
	}

	owners := make([]owner, 0, len(registry))
	for _, member := range slices.Sorted(maps.Keys(registry)) {
		if who, ok := parseOwner(member); ok {
			owners = append(owners, who)
		}
	}

	return owners, nil
}

// forgetWhere removes an owner's matching entries and their responses. It
// deletes each response before dropping its entry, so a failed delete leaves
// the entry listed for another try.
func forgetWhere(ctx context.Context, who owner, match func(Entry) bool) (int, error) {
	removed := 0
	err := withLock(ctx, ownerLockPrefix+who.String(), func(ctx context.Context) error {
		entries, err := loadEntries(ctx, who)
		if err != nil {
			return err
		}

		store := cache.From(ctx)
		var failed error
		for storageKey, entry := range entries {
			if !match(entry) {
				continue
			}
			if failed = errors.Join(store.Forget(ctx, responseKey(storageKey)), store.ForceReleaseLock(ctx, lockKey(storageKey))); failed != nil {
				break
			}
			delete(entries, storageKey)
			removed++
		}
		if removed == 0 && len(entries) > 0 {
			return failed
		}

		return errors.Join(failed, withLock(ctx, registryLock, func(ctx context.Context) error {
			return saveEntries(ctx, who, entries)
		}))
	})

	return removed, err
}

func withLock(ctx context.Context, name string, fn func(ctx context.Context) error) error {
	return cache.From(ctx).Lock(name, lockLease).BlockRun(ctx, lockWait, fn)
}

func ownerFor(scope Scope, identifier string) owner {
	if scope == ScopeGlobal {
		return owner{scope: ScopeGlobal}
	}

	return owner{scope: scope, identifier: identifier}
}

func parseOwner(member string) (owner, bool) {
	if member == string(ScopeGlobal) {
		return owner{scope: ScopeGlobal}, true
	}
	scope, identifier, found := strings.Cut(member, ":")
	if !found || !Scope(scope).valid() {
		return owner{}, false
	}

	return owner{scope: Scope(scope), identifier: identifier}, true
}

func loadEntries(ctx context.Context, who owner) (map[string]Entry, error) {
	stored, _, err := cache.From(ctx).Get[map[string]Entry](ctx, entryPrefix+who.String())
	if err != nil {
		return nil, err
	}
	entries := make(map[string]Entry, len(stored))
	for storageKey, entry := range stored {
		entry.storageKey = storageKey
		entries[storageKey] = entry
	}

	return entries, nil
}

// saveEntries stores an owner's entries until the last one expires and keeps
// the registry in step. The caller holds both locks.
func saveEntries(ctx context.Context, who owner, entries map[string]Entry) error {
	store := cache.From(ctx)
	key := entryPrefix + who.String()
	registry, err := loadRegistry(ctx)
	if err != nil {
		return err
	}

	if len(entries) == 0 {
		delete(registry, who.String())
		if err := store.Forget(ctx, key); err != nil {
			return err
		}

		return saveRegistry(ctx, registry)
	}

	latest := latestExpiry(entries)
	if err := store.Put(ctx, key, entries, max(latest.Sub(date.Now(ctx)), time.Second)); err != nil {
		return err
	}
	registry[who.String()] = latest

	return saveRegistry(ctx, registry)
}

func loadRegistry(ctx context.Context) (map[string]time.Time, error) {
	registry, _, err := cache.From(ctx).Get[map[string]time.Time](ctx, registryKey)
	if registry == nil {
		registry = map[string]time.Time{}
	}

	return registry, err
}

func saveRegistry(ctx context.Context, registry map[string]time.Time) error {
	now := date.Now(ctx)
	maps.DeleteFunc(registry, func(_ string, expiresAt time.Time) bool { return !expiresAt.After(now) })
	if len(registry) == 0 {
		return cache.From(ctx).Forget(ctx, registryKey)
	}

	latest := slices.MaxFunc(slices.Collect(maps.Values(registry)), time.Time.Compare)

	return cache.From(ctx).Put(ctx, registryKey, registry, latest.Sub(now))
}

func unexpired(ctx context.Context, entries map[string]Entry) map[string]Entry {
	now := date.Now(ctx)
	active := maps.Clone(entries)
	maps.DeleteFunc(active, func(_ string, entry Entry) bool { return !entry.ExpiresAt.After(now) })

	return active
}

func latestExpiry(entries map[string]Entry) time.Time {
	var latest time.Time
	for _, entry := range entries {
		if entry.ExpiresAt.After(latest) {
			latest = entry.ExpiresAt
		}
	}

	return latest
}
