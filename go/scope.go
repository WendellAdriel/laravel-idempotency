package idempotency

import (
	"fmt"
	"net/http"
	"slices"
)

// Scope decides whose requests share idempotency keys.
type Scope string

const (
	// ScopeUser keys requests by the signed-in user, and by IP address for
	// guests.
	ScopeUser Scope = "user"
	// ScopeIP keys requests by the client's IP address.
	ScopeIP Scope = "ip"
	// ScopeGlobal shares keys between every client.
	ScopeGlobal Scope = "global"
)

// ParseScope returns the scope named by value: user, ip, or global.
func ParseScope(value string) (Scope, error) {
	scope := Scope(value)
	if !scope.valid() {
		return "", fmt.Errorf("%q isn't a scope: use user, ip, or global", value)
	}

	return scope, nil
}

func (s Scope) valid() bool {
	return s == ScopeUser || s == ScopeIP || s == ScopeGlobal
}

// Category groups response status codes, so [Config.DontCache] can skip
// storing a whole class of responses.
type Category string

const (
	// Informational is a 1xx response.
	Informational Category = "informational"
	// Success is a 2xx response.
	Success Category = "success"
	// Redirection is a 3xx response.
	Redirection Category = "redirection"
	// ClientError is a 4xx response.
	ClientError Category = "client_error"
	// ServerError is a 5xx response.
	ServerError Category = "server_error"
)

// CategoryOf returns the category of an HTTP status code.
func CategoryOf(status int) Category {
	switch {
	case status >= http.StatusInternalServerError:
		return ServerError
	case status >= http.StatusBadRequest:
		return ClientError
	case status >= http.StatusMultipleChoices:
		return Redirection
	case status >= http.StatusOK:
		return Success
	default:
		return Informational
	}
}

func (c Category) valid() bool {
	return slices.Contains([]Category{Informational, Success, Redirection, ClientError, ServerError}, c)
}
