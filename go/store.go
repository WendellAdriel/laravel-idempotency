package idempotency

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"io"
	"maps"
	"mime"
	"net/http"
	"strings"

	"go.laravel.com/web"
)

const (
	responsePrefix = "idempotent-response:"
	lockPrefix     = "idempotent-lock:"
)

// storedResponse is a response kept for replay, with the fingerprint of the
// request that produced it.
type storedResponse struct {
	Fingerprint string      `json:"fingerprint"`
	Status      int         `json:"status"`
	Header      http.Header `json:"header"`
	Body        []byte      `json:"body"`
}

func newStoredResponse(res *web.Response, fingerprint string) storedResponse {
	header := res.Header.Clone()
	header.Del("Date")
	header.Del("Set-Cookie")

	return storedResponse{
		Fingerprint: fingerprint,
		Status:      statusOf(res),
		Header:      header,
		Body:        res.Body,
	}
}

func (s storedResponse) response() *web.Response {
	header := s.Header.Clone()
	if header == nil {
		header = http.Header{}
	}
	header.Set("Idempotency-Replayed", "true")

	return &web.Response{Status: s.Status, Header: header, Body: s.Body}
}

func responseKey(storageKey string) string { return responsePrefix + storageKey }

func lockKey(storageKey string) string { return lockPrefix + storageKey }

// storageKeyOf names where a key's response is stored. The route, method,
// owner, and header keep equal keys from different contexts apart.
func storageKeyOf(r *web.Request, who owner, header, clientKey string) string {
	return digest(routeOf(r), r.Method, who.String(), header, clientKey)
}

// fingerprint describes the request's payload, so a retry that reuses a key
// with other parameters is refused. It ignores JSON key order and the input
// field that carries the key.
func fingerprint(r *web.Request, input string) (string, error) {
	payload, err := payloadOf(r, input)
	if err != nil {
		return "", err
	}
	mediaType, _, _ := mime.ParseMediaType(r.Header.Get("Content-Type"))

	return digest(r.Method, routeOf(r), queryOf(r, input), payload, mediaType), nil
}

func payloadOf(r *web.Request, input string) (string, error) {
	mediaType, _, _ := mime.ParseMediaType(r.Header.Get("Content-Type"))
	switch {
	case mediaType == "application/json" || strings.HasSuffix(mediaType, "+json"):
		raw, err := readBody(r)
		if err != nil {
			return "", err
		}
		// Numbers stay as written, so integers past 2^53 don't collide.
		decoder := json.NewDecoder(bytes.NewReader(raw))
		decoder.UseNumber()
		var decoded any
		if decoder.Decode(&decoded) != nil || decoder.Decode(new(json.RawMessage)) != io.EOF {
			return digest(string(raw)), nil
		}
		if fields, ok := decoded.(map[string]any); ok {
			delete(fields, input)
		}

		return canonical(decoded)
	case mediaType == "application/x-www-form-urlencoded" || mediaType == "multipart/form-data":
		fields, err := r.Bind[map[string]any]()
		if err != nil {
			return "", err
		}
		delete(fields, input)

		return canonical(describeUploads(fields))
	default:
		raw, err := readBody(r)
		if err != nil {
			return "", err
		}

		return digest(string(raw)), nil
	}
}

// readBody reads the body and leaves it readable for the handler.
func readBody(r *web.Request) ([]byte, error) {
	if r.Body == nil || r.Body == http.NoBody {
		return nil, nil
	}
	raw, err := io.ReadAll(r.Body)
	if err != nil {
		return nil, err
	}
	r.Body = io.NopCloser(bytes.NewReader(raw))

	return raw, nil
}

func queryOf(r *web.Request, input string) string {
	query := r.URL.Query()
	if !query.Has(input) {
		return r.URL.RawQuery
	}
	query.Del(input)

	return query.Encode()
}

// describeUploads replaces each upload with its name, type, size, and content
// hash, so two uploads of the same file match.
func describeUploads(value any) any {
	switch v := value.(type) {
	case map[string]any:
		described := maps.Clone(v)
		for key, item := range v {
			described[key] = describeUploads(item)
		}

		return described
	case []any:
		described := make([]any, len(v))
		for i, item := range v {
			described[i] = describeUploads(item)
		}

		return described
	case *web.Upload:
		return map[string]any{"name": v.Name, "type": v.ContentType(), "size": v.Size, "hash": hashUpload(v)}
	default:
		return v
	}
}

func hashUpload(upload *web.Upload) string {
	file, err := upload.Open()
	if err != nil {
		return "unreadable"
	}
	defer func() { _ = file.Close() }() // Read-only, so closing can't lose data.

	hash := sha256.New()
	if _, err := io.Copy(hash, file); err != nil {
		return "unreadable"
	}

	return hex.EncodeToString(hash.Sum(nil))
}

// canonical hashes value as JSON. Encoding sorts map keys, so key order
// doesn't change the result.
func canonical(value any) (string, error) {
	encoded, err := json.Marshal(value)
	if err != nil {
		return "", err
	}

	return digest(string(encoded)), nil
}

func digest(parts ...string) string {
	sum := sha256.Sum256([]byte(strings.Join(parts, "|")))

	return hex.EncodeToString(sum[:])
}
