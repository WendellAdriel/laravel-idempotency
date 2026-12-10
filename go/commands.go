package idempotency

import (
	"cmp"
	"context"
	"flag"
	"slices"
	"strconv"
	"time"

	"go.laravel.com/console"
	"go.laravel.com/date"
)

// listCommand prints the stored responses, newest first.
type listCommand struct {
	scope      string
	identifier string
	limit      int
}

func (*listCommand) Name() string        { return "idempotency:list" }
func (*listCommand) Description() string { return "List the stored idempotent responses" }

func (l *listCommand) Flags(flags *flag.FlagSet) {
	flags.StringVar(&l.scope, "scope", "", "Show one `scope`: user, ip, or global")
	flags.StringVar(&l.identifier, "id", "", "Show one user ID or IP address within --scope")
	flags.IntVar(&l.limit, "limit", 50, "Show at most this many `rows`")
}

func (l *listCommand) Run(ctx context.Context, c *console.Console) error {
	entries, err := l.entries(ctx)
	if err != nil {
		return err
	}
	if len(entries) == 0 {
		c.Line("No idempotent entries cached.")

		return nil
	}
	if l.limit <= 0 {
		c.Line("Nothing to display.")

		return nil
	}

	slices.SortFunc(entries, func(a, b Entry) int { return b.CreatedAt.Compare(a.CreatedAt) })
	shown := entries[:min(l.limit, len(entries))]
	now := date.Now(ctx)
	rows := make([][]string, 0, len(shown))
	for _, entry := range shown {
		rows = append(rows, []string{
			string(entry.Scope),
			cmp.Or(entry.Identifier, "-"),
			entry.Key,
			entry.Route,
			entry.Method,
			strconv.Itoa(entry.Status),
			entry.CreatedAt.Local().Format(time.DateTime),
			max(entry.ExpiresAt.Sub(now), 0).Round(time.Second).String(),
		})
	}

	c.Table([]string{"Scope", "Identifier", "Idempotency Key", "Route", "Method", "Status", "Created At", "Expires In"}, rows)
	c.Linef("Showing %d of %d entries.", len(rows), len(entries))

	return nil
}

func (l *listCommand) entries(ctx context.Context) ([]Entry, error) {
	manager := From(ctx)
	if l.scope == "" {
		return manager.Entries(ctx)
	}
	scope, err := ParseScope(l.scope)
	if err != nil {
		return nil, console.Usagef("%v", err)
	}
	if scope == ScopeGlobal || l.identifier != "" {
		return manager.EntriesFor(ctx, scope, l.identifier)
	}

	all, err := manager.Entries(ctx)

	return slices.DeleteFunc(all, func(entry Entry) bool { return entry.Scope != scope }), err
}

// forgetCommand removes stored responses, so their keys run again.
type forgetCommand struct {
	all        bool
	scope      string
	identifier string
	key        string
	force      bool
}

func (*forgetCommand) Name() string { return "idempotency:forget" }
func (*forgetCommand) Description() string {
	return "Remove stored idempotent responses by scope, client key, or all at once"
}

func (f *forgetCommand) Flags(flags *flag.FlagSet) {
	flags.BoolVar(&f.all, "all", false, "Remove every stored response")
	flags.StringVar(&f.scope, "scope", "", "Remove one `scope`'s responses: user, ip, or global")
	flags.StringVar(&f.identifier, "id", "", "The user ID or IP address whose responses --scope removes")
	flags.StringVar(&f.key, "key", "", "Remove the responses for this idempotency `key` in every scope")
	flags.BoolVar(&f.force, "force", false, "Remove every response without asking first")
}

func (f *forgetCommand) Run(ctx context.Context, c *console.Console) error {
	var modes int
	for _, set := range []bool{f.all, f.scope != "", f.key != ""} {
		if set {
			modes++
		}
	}
	if modes != 1 {
		return console.Usagef("pass exactly one of --all, --scope, or --key")
	}

	manager := From(ctx)
	var removed int
	var err error
	switch {
	case f.key != "":
		removed, err = manager.ForgetKey(ctx, f.key)
	case f.scope != "":
		scope, parseErr := ParseScope(f.scope)
		if parseErr != nil {
			return console.Usagef("%v", parseErr)
		}
		if scope != ScopeGlobal && f.identifier == "" {
			return console.Usagef("pass --id with --scope=%s", scope)
		}
		removed, err = manager.Forget(ctx, scope, f.identifier)
	default:
		if !f.force {
			confirmed, confirmErr := c.Confirm(ctx, "Remove every stored idempotent response?", false)
			if confirmErr != nil || !confirmed {
				c.Line("Aborted.")

				return confirmErr
			}
		}
		removed, err = manager.Flush(ctx)
	}
	if err != nil {
		return err
	}

	c.Successf("Removed %d idempotent entries.", removed)

	return nil
}
