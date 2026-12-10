use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use http_body_util::BodyExt as _;
use laravel::axum::body::Body;
use laravel::http::{HeaderMap, HeaderValue, Request, Response, StatusCode, header};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// A response kept for replay, with the fingerprint of the request that produced it.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct StoredResponse {
    pub(crate) fingerprint: String,
    pub(crate) status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl StoredResponse {
    /// Splits `response` into a copy to store and the response to send. Returns `None` for the
    /// copy when the body isn't in memory, such as a stream or a file, because it can't be
    /// replayed. A `1xx`, `204`, or `3xx` response without a body is still stored.
    pub(crate) async fn capture(response: Response, fingerprint: String) -> laravel::Result<(Response, Option<Self>)> {
        let status = response.status();
        let in_memory = http_body::Body::size_hint(response.body()).exact().is_some();
        let bodiless = status.is_informational() || status == StatusCode::NO_CONTENT || status.is_redirection();
        if !in_memory && !bodiless {
            return Ok((response, None));
        }

        let (parts, body) = response.into_http().into_parts();
        let bytes = body.collect().await?.to_bytes();
        let headers = parts
            .headers
            .iter()
            .filter(|(name, _)| *name != header::DATE && *name != header::SET_COOKIE)
            .filter_map(|(name, value)| Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned())))
            .collect();
        let stored = Self {
            fingerprint,
            status: parts.status.as_u16(),
            headers,
            body: STANDARD.encode(&bytes),
        };

        Ok((
            Response::from_http(laravel::axum::http::Response::from_parts(parts, Body::from(bytes))),
            Some(stored),
        ))
    }

    /// Rebuilds the response, marked with `Idempotency-Replayed: true`.
    pub(crate) fn replay(&self) -> laravel::Result<Response> {
        let mut headers = HeaderMap::with_capacity(self.headers.len() + 1);
        for (name, value) in &self.headers {
            headers.append(
                header::HeaderName::from_bytes(name.as_bytes())?,
                HeaderValue::from_str(value)?,
            );
        }
        headers.insert("idempotency-replayed", HeaderValue::from_static("true"));

        let mut response = Response::new(Body::from(STANDARD.decode(&self.body)?));
        *response.status_mut() = StatusCode::from_u16(self.status)?;
        *response.headers_mut() = headers;

        Ok(response)
    }
}

/// Reads the request's body into memory and puts it back, so a multipart body can be hashed
/// before the framework parses it.
pub(crate) async fn buffer_body(request: Request) -> laravel::Result<(Request, Vec<u8>)> {
    let (parts, body) = request.into_http().into_parts();
    let bytes = body.collect().await?.to_bytes();
    let raw = bytes.to_vec();

    Ok((
        Request::from_http(laravel::axum::http::Request::from_parts(parts, Body::from(bytes))),
        raw,
    ))
}

/// Describes the request's payload, so a retry that reuses a key with other parameters is
/// refused. It ignores JSON key order, form field order, the multipart boundary, and the input
/// field that carries the key. `multipart` holds a multipart body read before parsing.
pub(crate) fn fingerprint(request: &Request, input: &str, multipart: Option<&[u8]>) -> laravel::Result<String> {
    let media_type = media_type(request);
    let payload = if let Some(raw) = multipart {
        digest(&[&without_boundary(request, raw)])
    } else if media_type == "application/json" || media_type.ends_with("+json") {
        let raw = request.content().map_or_default(AsRef::as_ref);
        match serde_json::from_slice::<Value>(raw) {
            Ok(mut value) => {
                if let Value::Object(fields) = &mut value {
                    fields.remove(input);
                }
                canonical(&value)
            }
            Err(_) => digest(&[raw]),
        }
    } else if media_type == "application/x-www-form-urlencoded" {
        let mut fields: Map<String, Value> = request.parse()?;
        fields.remove(input);
        canonical(&Value::Object(fields))
    } else {
        digest(&[request.content().map_or_default(AsRef::as_ref)])
    };

    Ok(digest(&[
        request.method().as_str().as_bytes(),
        route_of(request).as_bytes(),
        query_without(request, input).as_bytes(),
        payload.as_bytes(),
        media_type.as_bytes(),
    ]))
}

/// Names where a key's response is stored. The route, method, owner, and header keep equal keys
/// from different contexts apart.
pub(crate) fn storage_key(request: &Request, owner: &str, header: &str, key: &str) -> String {
    digest(&[
        route_of(request).as_bytes(),
        request.method().as_str().as_bytes(),
        owner.as_bytes(),
        header.as_bytes(),
        key.as_bytes(),
    ])
}

/// The route's domain and URI pattern, or the path when no route matched.
pub(crate) fn route_of(request: &Request) -> String {
    request.current_route().map_or_else(
        || request.path().to_owned(),
        |route| format!("{}{}", route.domain().unwrap_or_default(), route.uri()),
    )
}

pub(crate) fn media_type(request: &Request) -> String {
    request
        .header(header::CONTENT_TYPE)
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase()
}

/// The query string's pairs without the input field, sorted so their order doesn't matter.
pub(crate) fn query_pairs(request: &Request) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = request
        .uri()
        .query()
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode(name), decode(value))
        })
        .collect();
    pairs.sort();
    pairs
}

fn query_without(request: &Request, input: &str) -> String {
    let mut query = String::new();
    for (name, value) in query_pairs(request).iter().filter(|(name, _)| name != input) {
        let _ = write!(query, "{name}={value}&");
    }
    query
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => decoded.push(b' '),
            b'%' if index + 2 < bytes.len() => {
                let hex = |byte: u8| char::from(byte).to_digit(16);
                match (hex(bytes[index + 1]), hex(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        decoded.push(u8::try_from(high * 16 + low).unwrap_or(b'%'));
                        index += 2;
                    }
                    _ => decoded.push(b'%'),
                }
            }
            byte => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// Replaces the multipart boundary, which clients pick at random for each request.
fn without_boundary(request: &Request, raw: &[u8]) -> Vec<u8> {
    let boundary = request
        .header(header::CONTENT_TYPE)
        .and_then(|value| value.split(';').find_map(|part| part.trim().strip_prefix("boundary=")))
        .map(|boundary| boundary.trim_matches('"').to_owned());
    let Some(boundary) = boundary.filter(|boundary| !boundary.is_empty()) else {
        return raw.to_vec();
    };

    let needle = boundary.as_bytes();
    let mut normalized = Vec::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(position) = rest.windows(needle.len()).position(|window| window == needle) {
        normalized.extend_from_slice(&rest[..position]);
        normalized.extend_from_slice(b"boundary");
        rest = &rest[position + needle.len()..];
    }
    normalized.extend_from_slice(rest);
    normalized
}

/// Hashes `value` as JSON with every object's keys sorted, so key order doesn't change it.
fn canonical(value: &Value) -> String {
    fn write_sorted(value: &Value, out: &mut String) {
        match value {
            Value::Object(fields) => {
                let mut keys: Vec<&String> = fields.keys().collect();
                keys.sort();
                out.push('{');
                for (index, key) in keys.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::String(key.clone()).to_string());
                    out.push(':');
                    write_sorted(&fields[key], out);
                }
                out.push('}');
            }
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write_sorted(item, out);
                }
                out.push(']');
            }
            other => out.push_str(&other.to_string()),
        }
    }

    let mut encoded = String::new();
    write_sorted(value, &mut encoded);
    digest(&[encoded.as_bytes()])
}

pub(crate) fn digest(parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            hash.update(b"|");
        }
        hash.update(part);
    }
    hex::encode(hash.finalize())
}
