package idempotency_test

import (
	"testing"
	"time"

	"go.laravel.com/laraveltest"

	idempotency "github.com/WendellAdriel/laravel-idempotency/go"
)

func storeOrder(client *laraveltest.Client, key string) {
	client.WithHeader("Idempotency-Key", key).PostJSON("/api/orders", map[string]any{"item": key}).AssertCreated()
}

func TestListShowsTheStoredResponses(t *testing.T) {
	client, _ := newApp(t, idempotency.Idempotent{Scope: idempotency.ScopeIP})
	storeOrder(client.WithIP("10.0.0.1"), "first")
	client.Travel(time.Second)
	storeOrder(client.WithIP("10.0.0.2"), "second")

	client.Command("idempotency:list").
		AssertSuccessful().
		AssertOutputContains("10.0.0.1").
		AssertOutputContains("second").
		AssertOutputContains("Showing 2 of 2 entries.")
	client.Command("idempotency:list --scope=ip --id=10.0.0.2").
		AssertSuccessful().
		AssertOutputContains("second").
		AssertOutputMissing("first")
	client.Command("idempotency:list --limit=1").
		AssertOutputContains("second").
		AssertOutputMissing("first").
		AssertOutputContains("Showing 1 of 2 entries.")
	client.Command("idempotency:list --limit=0").AssertOutputContains("Nothing to display.")
	client.Command("idempotency:list --scope=user").AssertOutputContains("No idempotent entries cached.")
	client.Command("idempotency:list --scope=team").AssertExitCode(2)
}

func TestExpiredResponsesLeaveTheList(t *testing.T) {
	client, _ := newApp(t, idempotency.Idempotent{TTL: time.Minute})
	storeOrder(client, "older")
	client.Travel(40 * time.Second)
	storeOrder(client, "newer")
	client.Travel(30 * time.Second)

	client.Command("idempotency:list").AssertOutputContains("newer").AssertOutputMissing("older")
	client.Travel(time.Minute)
	client.Command("idempotency:list").AssertOutputContains("No idempotent entries cached.")
}

func TestForgetLetsAKeyRunAgain(t *testing.T) {
	tests := []struct {
		name string
		line string
	}{
		{name: "by key", line: "idempotency:forget --key=order"},
		{name: "by scope", line: "idempotency:forget --scope=ip --id=10.0.0.1"},
		{name: "everything", line: "idempotency:forget --all --force"},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			client, created := newApp(t, idempotency.Idempotent{Scope: idempotency.ScopeIP})
			guest := client.WithIP("10.0.0.1")
			storeOrder(guest, "order")

			client.Command(test.line).AssertSuccessful().AssertErrorOutputContains("Removed 1 idempotent entries.")
			storeOrder(guest, "order")

			if got := created.Load(); got != 2 {
				t.Errorf("the handler ran %d times, want 2", got)
			}
		})
	}
}

func TestForgetKeepsOtherOwnersResponses(t *testing.T) {
	client, created := newApp(t, idempotency.Idempotent{Scope: idempotency.ScopeIP})
	storeOrder(client.WithIP("10.0.0.1"), "order")
	storeOrder(client.WithIP("10.0.0.1"), "other")
	storeOrder(client.WithIP("10.0.0.2"), "order")

	client.Command("idempotency:forget --key=other").AssertSuccessful()
	client.Command("idempotency:forget --scope=ip --id=10.0.0.2").AssertSuccessful()
	storeOrder(client.WithIP("10.0.0.1"), "order")

	if got := created.Load(); got != 3 {
		t.Errorf("the handler ran %d times, want 3", got)
	}
}

func TestForgetNeedsOneMode(t *testing.T) {
	client, _ := newApp(t, idempotency.Idempotent{})

	client.Command("idempotency:forget").AssertExitCode(2).AssertErrorOutputContains("--all, --scope, or --key")
	client.Command("idempotency:forget --all --key=x").AssertExitCode(2)
	client.Command("idempotency:forget --scope=user").AssertExitCode(2).AssertErrorOutputContains("--id")
	client.Command("idempotency:forget --all", laraveltest.Answer("Remove every stored idempotent response?", "no")).
		AssertSuccessful().
		AssertOutputContains("Aborted.")
}
