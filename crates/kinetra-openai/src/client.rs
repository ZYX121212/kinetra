use crate::{ApiKey, Conversation, MAX_RESPONSE_BYTES, ModelTurn, OpenAiError};
use reqwest::{
    blocking::Client,
    header::{AUTHORIZATION, CONTENT_TYPE},
    redirect::Policy,
};
use std::{
    io::Read,
    time::{Duration, Instant},
};

/// Blocking HTTPS client for a dedicated ordinary non-control thread.
///
/// No automatic redirects, application retries or execution side effects.
/// A failed or uncertain request poisons the conversation rather than guessing
/// whether a prior model response should be replayed. Local task deduplication
/// and cancellation remain required at the trusted integration boundary.
pub struct OpenAiClient {
    client: Client,
    key: ApiKey,
    endpoint: String,
}
impl OpenAiClient {
    /// Creates a fixed-endpoint client with a maximum 15 second operation timeout.
    ///
    /// # Errors
    /// Reports HTTP client initialization failure. No request is sent.
    pub fn new(key: ApiKey) -> Result<Self, OpenAiError> {
        let client = Client::builder()
            .https_only(true)
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(OpenAiError::Http)?;
        Ok(Self {
            client,
            key,
            endpoint: "https://api.openai.com/v1/responses".into(),
        })
    }
    /// Sends one bounded request before an immutable caller deadline.
    ///
    /// # Errors
    /// Rejects expired deadlines, pending tools, capacity, HTTP errors, oversized
    /// bodies and invalid complete responses. Failure yields no executable call.
    /// Response reading and validation must finish before the original deadline.
    pub fn respond(
        &self,
        conversation: &mut Conversation,
        deadline: Instant,
    ) -> Result<ModelTurn, OpenAiError> {
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .filter(|n| !n.is_zero())
            .ok_or(OpenAiError::Deadline)?
            .min(Duration::from_secs(15));
        let body = conversation.begin()?;
        let timeout = deadline
            .checked_duration_since(Instant::now())
            .filter(|n| !n.is_zero())
            .ok_or(OpenAiError::Deadline)?
            .min(timeout);
        let mut response = self
            .client
            .post(&self.endpoint)
            .header(AUTHORIZATION, self.key.0.clone())
            .header(CONTENT_TYPE, "application/json")
            .timeout(timeout)
            .body(body)
            .send()
            .map_err(OpenAiError::Http)?;
        if !response.status().is_success() {
            return Err(OpenAiError::HttpStatus(response.status().as_u16()));
        }
        if response
            .content_length()
            .is_some_and(|n| n > MAX_RESPONSE_BYTES as u64)
        {
            return Err(OpenAiError::Capacity);
        }
        let mut bytes = Vec::with_capacity(MAX_RESPONSE_BYTES + 1);
        response
            .by_ref()
            .take((MAX_RESPONSE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(OpenAiError::Io)?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err(OpenAiError::Capacity);
        }
        if Instant::now() >= deadline {
            return Err(OpenAiError::Deadline);
        }
        conversation.accept(&bytes, deadline)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AllowedTools, MODEL_SNAPSHOT, ToolKind};
    use serde_json::json;
    use std::{net::TcpListener, thread};
    fn conversation() -> Conversation {
        Conversation::new(
            "controlled HTTP fixture; not GPT acceptance",
            AllowedTools::new(&[ToolKind::ReadState]).expect("tools"),
        )
        .expect("context")
    }
    #[test]
    fn expired_deadline_sends_no_request_or_attempt() {
        let client =
            OpenAiClient::new(ApiKey::new("fixture-never-live").expect("key")).expect("client");
        let mut c = conversation();
        assert!(matches!(
            client.respond(&mut c, Instant::now()),
            Err(OpenAiError::Deadline)
        ));
        assert!(c.begin().is_ok(), "no HTTP attempt consumed");
    }
    #[test]
    fn bounded_real_http_rejects_declared_and_streamed_oversized_bodies() {
        use std::io::Write;
        for streaming in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
            let endpoint = format!(
                "http://{}/v1/responses",
                listener.local_addr().expect("addr")
            );
            let server = thread::spawn(move || {
                let (mut socket, _) = listener.accept().expect("request");
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .expect("timeout");
                let mut bytes = Vec::new();
                let mut buf = [0; 4096];
                loop {
                    let n = socket.read(&mut buf).expect("read");
                    assert!(n > 0);
                    bytes.extend_from_slice(&buf[..n]);
                    if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&bytes[..i]);
                        let len = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .expect("length")
                            .parse::<usize>()
                            .expect("len");
                        if bytes.len() >= i + 4 + len {
                            break;
                        }
                    }
                }
                if streaming {
                    write!(socket,"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n",MAX_RESPONSE_BYTES+1).expect("header");
                    let _ = socket.write_all(&vec![b'x'; MAX_RESPONSE_BYTES + 1]);
                    let _ = socket.write_all(b"\r\n0\r\n\r\n");
                } else {
                    write!(
                        socket,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        MAX_RESPONSE_BYTES + 1
                    )
                    .expect("header");
                }
            });
            let client = OpenAiClient {
                client: Client::builder()
                    .no_proxy()
                    .redirect(Policy::none())
                    .retry(reqwest::retry::never())
                    .timeout(Duration::from_secs(2))
                    .build()
                    .expect("client"),
                key: ApiKey::new("fixture-never-live").expect("key"),
                endpoint,
            };
            let mut c = conversation();
            assert!(matches!(
                client.respond(&mut c, Instant::now() + Duration::from_secs(3)),
                Err(OpenAiError::Capacity)
            ));
            assert!(matches!(c.begin(), Err(OpenAiError::UncertainResponse)));
            server.join().expect("server");
        }
    }
    #[test]
    fn real_loopback_http_returns_original_call_and_never_follows_redirects() {
        use std::io::Write;
        for redirect in [false, true] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("fixture listener");
            let endpoint = format!(
                "http://{}/v1/responses",
                listener.local_addr().expect("addr")
            );
            let server = thread::spawn(move || {
                let (mut socket, _) = listener.accept().expect("request");
                socket
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .expect("timeout");
                let mut bytes = Vec::new();
                let mut buf = [0; 4096];
                loop {
                    let n = socket.read(&mut buf).expect("read");
                    assert!(n > 0);
                    bytes.extend_from_slice(&buf[..n]);
                    if let Some(i) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&bytes[..i]);
                        let len = head
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length: "))
                            .expect("length")
                            .parse::<usize>()
                            .expect("len");
                        if bytes.len() >= i + 4 + len {
                            break;
                        }
                    }
                }
                let body=json!({"id":"resp_http_fixture","model":MODEL_SNAPSHOT,"status":"completed","output":[{"type":"function_call","call_id":"call_http_fixture","name":"read_state","arguments":"{\"query\":\"world_scene\"}"}],"usage":{"input_tokens":10,"output_tokens":5,"total_tokens":15}}).to_string();
                if redirect {
                    socket.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/leak\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").expect("redirect");
                } else {
                    write!(
                        socket,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .expect("response");
                }
                bytes
            });
            let client = OpenAiClient {
                client: Client::builder()
                    .no_proxy()
                    .redirect(Policy::none())
                    .retry(reqwest::retry::never())
                    .timeout(Duration::from_secs(2))
                    .build()
                    .expect("test client"),
                key: ApiKey::new("fixture-never-live").expect("key"),
                endpoint,
            };
            let mut c = conversation();
            let result = client.respond(&mut c, Instant::now() + Duration::from_secs(3));
            if redirect {
                assert!(matches!(result, Err(OpenAiError::HttpStatus(302))));
                assert!(matches!(c.begin(), Err(OpenAiError::UncertainResponse)));
            } else {
                assert_eq!(
                    result
                        .expect("original response")
                        .tool_call()
                        .expect("call")
                        .call_id(),
                    "call_http_fixture"
                );
            }
            let request = server.join().expect("server");
            let i = request
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .expect("headers");
            let body: serde_json::Value =
                serde_json::from_slice(&request[i + 4..]).expect("original body");
            assert_eq!(body["model"], MODEL_SNAPSHOT);
            assert_eq!(body["parallel_tool_calls"], false);
            assert_eq!(body["store"], false);
        }
    }
}
