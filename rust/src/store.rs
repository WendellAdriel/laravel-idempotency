use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fmt::Write as _;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures_channel::mpsc;
use http_body_util::BodyExt as _;
use laravel::axum::body::Body;
use laravel::http::{HeaderMap, HeaderValue, Request, Response, StatusCode, header};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};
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

/// Reads the request's input. A multipart body is also described as the framework reads it, so
/// its files are hashed without holding the body in memory, under the framework's upload limits.
/// Returns the request and, for a multipart body, the digest of its description.
pub(crate) async fn load_input(request: Request, input: &str) -> laravel::Result<(Request, Option<String>)> {
    let boundary = (media_type(&request) == "multipart/form-data")
        .then(|| request.header(header::CONTENT_TYPE).map(multer::parse_boundary))
        .flatten()
        .and_then(Result::ok);
    let Some(boundary) = boundary else {
        let mut request = request;
        request.load_input().await?;
        return Ok((request, None));
    };

    let (sender, receiver) = mpsc::unbounded();
    let closer = sender.clone();
    let read = Arc::new(AtomicBool::new(false));
    let (parts, body) = request.into_http().into_parts();
    let tee = Tee {
        body,
        sender: Some(sender),
        read: Arc::clone(&read),
    };
    let mut request = Request::from_http(laravel::axum::http::Request::from_parts(parts, Body::new(tee)));

    let load = async {
        let loaded = request.load_input().await;
        // The framework may stop reading early, or not read at all, so the channel ends here.
        closer.close_channel();
        loaded
    };
    let (loaded, described) = laravel::task::join!(load, describe_multipart(receiver, boundary, input));
    loaded?;

    if !read.load(Ordering::Acquire) {
        // An earlier middleware read the body, so only the text fields the framework kept are
        // left to describe; uploaded files aren't visible from here.
        let mut fields: Map<String, Value> = request.parse()?;
        fields.remove(input);
        let described = canonical(&Value::Object(fields).to_string(), None)?;
        return Ok((request, Some(described)));
    }
    let described = described.map_err(|error| laravel::abort_with(StatusCode::BAD_REQUEST, error.to_string()))?;

    Ok((request, Some(described)))
}

/// Passes a body through and copies its bytes to a channel.
struct Tee {
    body: Body,
    sender: Option<mpsc::UnboundedSender<Result<Bytes, Infallible>>>,
    /// Whether any of the body went through, which it doesn't when the input was already read.
    read: Arc<AtomicBool>,
}

impl http_body::Body for Tee {
    type Data = Bytes;
    type Error = laravel::axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        let polled = Pin::new(&mut self.body).poll_frame(context);
        match &polled {
            Poll::Ready(Some(Ok(frame))) => {
                if let (Some(data), Some(sender)) = (frame.data_ref(), &self.sender) {
                    self.read.store(true, Ordering::Release);
                    // The receiver is gone only when describing failed, which the caller reports...
                    let _ = sender.unbounded_send(Ok(data.clone()));
                }
                if self.body.is_end_stream() {
                    self.sender = None;
                }
            }
            Poll::Ready(_) => self.sender = None,
            Poll::Pending => {}
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        self.body.size_hint()
    }
}

/// Describes a multipart body: each text field but the key's, and each file's name, type, size,
/// and content hash, so two uploads of the same file match whatever boundary the client picks.
async fn describe_multipart(
    receiver: mpsc::UnboundedReceiver<Result<Bytes, Infallible>>,
    boundary: String,
    input: &str,
) -> multer::Result<String> {
    let mut multipart = multer::Multipart::new(receiver, boundary);
    let mut fields: Vec<(String, Value)> = Vec::new();
    while let Some(mut field) = multipart.next_field().await? {
        let name = field.name().unwrap_or_default().to_owned();
        let Some(file_name) = field.file_name().map(str::to_owned) else {
            if name != input {
                fields.push((name, Value::String(field.text().await?)));
            }
            continue;
        };

        let content_type = field.content_type().map(ToString::to_string);
        let (mut hash, mut size) = (Sha256::new(), 0_u64);
        while let Some(chunk) = field.chunk().await? {
            size += chunk.len() as u64;
            hash.update(&chunk);
        }
        let file = json!({
            "name": file_name,
            "type": content_type,
            "size": size,
            "hash": hex::encode(hash.finalize()),
        });
        fields.push((name, file));
    }

    // Fields keep their order within a name, as repeated fields form a list...
    fields.sort_by(|left, right| left.0.cmp(&right.0));
    let described = serde_json::to_string(&fields).expect("strings and numbers always serialize");

    Ok(canonical(&described, None).unwrap_or_else(|_| digest(&[described.as_bytes()])))
}

/// Describes the request's payload, so a retry that reuses a key with other parameters is
/// refused. It ignores JSON key order, form field order, the multipart boundary, and the input
/// field that carries the key. `multipart` is the digest [`load_input`] returns for a multipart
/// body.
pub(crate) fn fingerprint(request: &Request, input: &str, multipart: Option<&str>) -> laravel::Result<String> {
    let media_type = media_type(request);
    let payload = if let Some(described) = multipart {
        described.to_owned()
    } else if media_type == "application/json" || media_type.ends_with("+json") {
        let raw = request.content().map_or_default(AsRef::as_ref);
        std::str::from_utf8(raw)
            .ok()
            .and_then(|text| canonical(text, Some(input)).ok())
            .unwrap_or_else(|| digest(&[raw]))
    } else if media_type == "application/x-www-form-urlencoded" {
        let mut fields: Map<String, Value> = request.parse()?;
        fields.remove(input);
        canonical(&Value::Object(fields).to_string(), None)?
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

/// Hashes JSON text with every object's keys sorted, leaving out the top-level `skip` field.
/// Numbers keep their written digits, so integers too large for a `u64` or an `f64` stay apart.
fn canonical(json: &str, skip: Option<&str>) -> serde_json::Result<String> {
    fn write(raw: &RawValue, skip: Option<&str>, out: &mut String) -> serde_json::Result<()> {
        let text = raw.get().trim();
        match text.as_bytes().first() {
            Some(b'{') => {
                let fields: BTreeMap<String, Box<RawValue>> = serde_json::from_str(text)?;
                out.push('{');
                let kept = fields.iter().filter(|(name, _)| Some(name.as_str()) != skip);
                for (index, (name, value)) in kept.enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(name)?);
                    out.push(':');
                    write(value, None, out)?;
                }
                out.push('}');
            }
            Some(b'[') => {
                let items: Vec<Box<RawValue>> = serde_json::from_str(text)?;
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write(item, None, out)?;
                }
                out.push(']');
            }
            Some(b'"') => out.push_str(&serde_json::to_string(&serde_json::from_str::<String>(text)?)?),
            _ => out.push_str(text),
        }
        Ok(())
    }

    let raw: Box<RawValue> = serde_json::from_str(json)?;
    let mut encoded = String::with_capacity(json.len());
    write(&raw, skip, &mut encoded)?;

    Ok(digest(&[encoded.as_bytes()]))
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
