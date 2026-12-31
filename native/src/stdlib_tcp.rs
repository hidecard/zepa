//! Guest TCP connection-handle builtins: `tcp_open` / `tcp_send` /
//! `tcp_send_b64` / `tcp_recv` / `tcp_recv_b64` / `tcp_close`.
//!
//! Design (v1, bounded and fail-closed, mirroring `stdlib_db`):
//!
//! * Handles are opaque positive integers owned by one
//!   `ExecutionContext` (see `RuntimeState::guest_tcp`). They are never
//!   reused within a context, do not survive `reset_for_run`, and mean
//!   nothing in another context. There is no process-global registry.
//!   At most [`MAX_GUEST_TCP_HANDLES`] connections may be open at once.
//! * The caller (`evaluator::direct_external_builtin_with_context`)
//!   gates every handle builtin behind
//!   `require_capability("network access")`, so `ZEPA_UNTRUSTED=1` and
//!   the no-host (browser/WASM) build deny them before any socket
//!   work. The no-host stub below also errors if reached directly.
//!   Without an execution context the builtins fail closed instead of
//!   leaking sockets into a global table.
//! * Binary frames use the runtime binary convention: standard padded
//!   canonical base64 in both directions (`tcp_send_b64` /
//!   `tcp_recv_b64`), because guest values have no bytes type. The
//!   text variants refuse non-UTF-8 responses. Payload and response
//!   share the 8 MiB ceiling; every call has a 100..=60000 ms deadline
//!   (default 5000). Errors never echo payload bytes.
//! * `tcp_recv` framing is exactly one mode per call: `expect_bytes`
//!   (exact count across segments, never overshoots — database
//!   header/body framing), `idle_timeout_ms` (silence after first
//!   byte), `read_until_close` (to EOF), or none (one chunk of at most
//!   `max_bytes`, remainder stays in the socket).
//! * Poison rule: any send/recv error after socket work starts closes
//!   and removes the handle, because partial bytes may have moved and
//!   the protocol stream is desynced. Validation errors happen before
//!   socket work and keep the handle. `tcp_close` returns whether a
//!   live handle was closed, like `db_close`.
//! * No TLS in v1: plaintext to loopback/VPC-trusted peers only, the
//!   same honest limit as `tcp_exchange`/`http_serve`. Loopback and
//!   private destinations are allowed by design (databases live
//!   there); the network capability gate is the control. Packages
//!   must error on TLS-requiring options, never silently downgrade.

use crate::{ExecutionContext, Value};
use std::time::Duration;

/// Payload/response ceiling, shared with `tcp_exchange` in the
/// evaluator (same 8 MiB value; keep the two in sync).
pub(crate) const MAX_TCP_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;
#[cfg(feature = "host")]
pub(crate) const MAX_GUEST_TCP_HANDLES: usize = 16;

/// Per-context guest TCP connections. The connection map only exists in
/// host builds; the handle counter is kept across `reset_for_run` so a
/// stale handle value from a previous run can never alias a new
/// connection.
#[derive(Debug, Default)]
#[cfg_attr(not(feature = "host"), allow(dead_code))]
pub(crate) struct GuestTcpStore {
    next_handle: i64,
    #[cfg(feature = "host")]
    connections: std::collections::HashMap<i64, crate::async_runtime::TcpConnection>,
}

#[cfg_attr(not(feature = "host"), allow(dead_code))]
impl GuestTcpStore {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Close every open connection. `next_handle` deliberately keeps
    /// increasing.
    pub(crate) fn clear(&mut self) {
        #[cfg(feature = "host")]
        self.connections.clear();
    }
}

pub(crate) fn is_tcp_handle_builtin(name: &str) -> bool {
    matches!(
        name,
        "tcp_open" | "tcp_send" | "tcp_send_b64" | "tcp_recv" | "tcp_recv_b64" | "tcp_close"
    )
}

/// Validated guest TCP options, shared by `tcp_exchange` (evaluator)
/// and the handle builtins so bounds and error messages cannot drift.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TcpGuestOptions {
    pub timeout: Duration,
    pub max_bytes: usize,
    pub idle_timeout: Option<Duration>,
    pub expect_bytes: usize,
    pub read_until_close: bool,
    pub shutdown_write: bool,
}

impl TcpGuestOptions {
    pub(crate) fn new(read_until_close: bool) -> Self {
        Self {
            timeout: Duration::from_millis(5000),
            max_bytes: 1024 * 1024,
            idle_timeout: None,
            expect_bytes: 0,
            read_until_close,
            shutdown_write: false,
        }
    }
}

/// Bare host name or IP only: no scheme, brackets, path, or userinfo.
/// Loopback/private destinations are allowed by design (databases).
pub(crate) fn tcp_host_arg<'a>(name: &str, value: &'a Value) -> Result<&'a str, String> {
    let Value::Text(host) = value else {
        return Err(format!("{name} expects a text host"));
    };
    if host.is_empty()
        || host.len() > 253
        || host.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '/' | '\\' | '@' | '[' | ']')
        })
    {
        return Err(format!(
            "{name} expects a bare host name or IP address (no scheme, brackets, or path)"
        ));
    }
    Ok(host)
}

pub(crate) fn tcp_port_arg(name: &str, value: &Value) -> Result<u16, String> {
    match value {
        Value::Number(port) if (1..=u16::MAX as i64).contains(port) => Ok(*port as u16),
        _ => Err(format!("{name} expects a numeric port from 1 to 65535")),
    }
}

/// Decode a text or canonical-base64 payload, capped at 8 MiB. The
/// base64 spelling must be the one canonical padded form, same rule
/// as `base64_decode_bytes`.
pub(crate) fn tcp_payload_arg(name: &str, value: &Value, binary: bool) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
    let Value::Text(payload) = value else {
        return Err(format!("{name} expects a text payload"));
    };
    let payload_bytes: Vec<u8> = if binary {
        if payload.len() > MAX_TCP_PAYLOAD_BYTES * 4 / 3 + 4 {
            return Err(format!(
                "{name} payload exceeds the {MAX_TCP_PAYLOAD_BYTES} byte limit"
            ));
        }
        let decoded = BASE64
            .decode(payload)
            .map_err(|_| format!("{name} payload is not valid base64"))?;
        if BASE64.encode(&decoded) != *payload {
            return Err(format!("{name} payload is not canonical base64"));
        }
        decoded
    } else {
        payload.as_bytes().to_vec()
    };
    if payload_bytes.len() > MAX_TCP_PAYLOAD_BYTES {
        return Err(format!(
            "{name} payload exceeds the {MAX_TCP_PAYLOAD_BYTES} byte limit"
        ));
    }
    Ok(payload_bytes)
}

/// Parse an options map. Only keys in `allowed` are accepted for this
/// builtin; unknown keys and invalid values are errors before any
/// socket work, with the same messages `tcp_exchange` has always used.
pub(crate) fn tcp_options_arg(
    name: &str,
    value: Option<&Value>,
    allowed: &[&str],
    read_until_close_default: bool,
) -> Result<TcpGuestOptions, String> {
    let mut options = TcpGuestOptions::new(read_until_close_default);
    let Some(options_value) = value else {
        return Ok(options);
    };
    let Value::Map(fields) = options_value else {
        return Err(format!("{name} options must be a map"));
    };
    for (key, value) in fields {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{name} unknown option: {key}"));
        }
        match (key.as_str(), value) {
            ("timeout_ms", Value::Number(ms)) if (100..=60_000).contains(ms) => {
                options.timeout = Duration::from_millis(*ms as u64);
            }
            ("max_bytes", Value::Number(limit))
                if (1..=MAX_TCP_PAYLOAD_BYTES as i64).contains(limit) =>
            {
                options.max_bytes = *limit as usize;
            }
            ("idle_timeout_ms", Value::Number(0)) => options.idle_timeout = None,
            ("idle_timeout_ms", Value::Number(ms)) if (1..=60_000).contains(ms) => {
                options.idle_timeout = Some(Duration::from_millis(*ms as u64));
            }
            ("expect_bytes", Value::Number(count))
                if (0..=MAX_TCP_PAYLOAD_BYTES as i64).contains(count) =>
            {
                options.expect_bytes = *count as usize;
            }
            ("read_until_close", Value::Bool(flag)) => options.read_until_close = *flag,
            ("shutdown_write", Value::Bool(flag)) => options.shutdown_write = *flag,
            _ => {
                return Err(format!("{name} option {key} has an invalid value"));
            }
        }
    }
    if options.expect_bytes > options.max_bytes {
        return Err(format!("{name} expect_bytes must not exceed max_bytes"));
    }
    Ok(options)
}

/// Dispatch one TCP handle builtin. The caller has already applied the
/// untrusted-mode capability gate; this function additionally requires
/// a real execution context so handles always have an owner.
pub(crate) fn direct_tcp_builtin(
    name: &str,
    args: &[Value],
    context: Option<&ExecutionContext>,
) -> Result<Value, String> {
    #[cfg(not(feature = "host"))]
    {
        let _ = (args, context);
        Err(format!(
            "{name} is not available in the browser build; network access requires the host runtime"
        ))
    }
    #[cfg(feature = "host")]
    {
        host::direct_tcp_builtin(name, args, context)
    }
}

#[cfg(feature = "host")]
mod host {
    use super::{
        tcp_host_arg, tcp_options_arg, tcp_payload_arg, tcp_port_arg, MAX_GUEST_TCP_HANDLES,
    };
    use crate::async_runtime::{TcpConnection, TcpRecvOptions};
    use crate::{ExecutionContext, Value};
    use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};

    const OPEN_OPTIONS: [&str; 1] = ["timeout_ms"];
    const SEND_OPTIONS: [&str; 1] = ["timeout_ms"];
    const RECV_OPTIONS: [&str; 5] = [
        "timeout_ms",
        "max_bytes",
        "idle_timeout_ms",
        "expect_bytes",
        "read_until_close",
    ];

    fn handle_arg(name: &str, value: &Value) -> Result<i64, String> {
        match value {
            Value::Number(handle) if *handle > 0 => Ok(*handle),
            _ => Err(format!(
                "{name} expects a connection handle returned by tcp_open"
            )),
        }
    }

    pub(crate) fn direct_tcp_builtin(
        name: &str,
        args: &[Value],
        context: Option<&ExecutionContext>,
    ) -> Result<Value, String> {
        let context = context.ok_or_else(|| {
            format!("{name} requires an execution context; connection handles have no owner here")
        })?;
        match name {
            "tcp_open" => {
                if args.len() != 2 && args.len() != 3 {
                    return Err(format!(
                        "tcp_open expects host, port, and optional options, got {} arguments",
                        args.len()
                    ));
                }
                let host = tcp_host_arg(name, &args[0])?;
                let port = tcp_port_arg(name, &args[1])?;
                let options = tcp_options_arg(name, args.get(2), &OPEN_OPTIONS, false)?;
                let mut store = context.state().guest_tcp().borrow_mut();
                if store.connections.len() >= MAX_GUEST_TCP_HANDLES {
                    return Err(format!(
                        "tcp_open failed: more than {MAX_GUEST_TCP_HANDLES} open connections; tcp_close one first"
                    ));
                }
                // Connect while holding the store borrow: the context
                // is single-threaded guest execution, and this keeps
                // the cap check and insert atomic within the context.
                let connection = TcpConnection::connect(host, port, options.timeout)?;
                store.next_handle = store
                    .next_handle
                    .checked_add(1)
                    .ok_or_else(|| "tcp_open failed: handle space exhausted".to_string())?;
                let handle = store.next_handle;
                store.connections.insert(handle, connection);
                Ok(Value::Number(handle))
            }
            "tcp_send" | "tcp_send_b64" => {
                if args.len() != 2 && args.len() != 3 {
                    return Err(format!(
                        "{name} expects a connection handle, payload, and optional options, got {} arguments",
                        args.len()
                    ));
                }
                let handle = handle_arg(name, &args[0])?;
                // Validate payload and options before touching the
                // socket, so a bad call keeps the handle (poison rule
                // covers socket errors only).
                let payload = tcp_payload_arg(name, &args[1], name == "tcp_send_b64")?;
                let options = tcp_options_arg(name, args.get(2), &SEND_OPTIONS, false)?;
                let mut store = context.state().guest_tcp().borrow_mut();
                let connection = store
                    .connections
                    .get_mut(&handle)
                    .ok_or_else(|| format!("{name} failed: unknown or closed connection handle"))?;
                match connection.send(&payload, options.timeout) {
                    Ok(sent) => Ok(Value::Number(sent as i64)),
                    Err(error) => {
                        if let Some(connection) = store.connections.remove(&handle) {
                            connection.close();
                        }
                        Err(error.replacen("tcp_send:", &format!("{name}:"), 1))
                    }
                }
            }
            "tcp_recv" | "tcp_recv_b64" => {
                if args.len() != 1 && args.len() != 2 {
                    return Err(format!(
                        "{name} expects a connection handle and optional options, got {} arguments",
                        args.len()
                    ));
                }
                let handle = handle_arg(name, &args[0])?;
                let options = tcp_options_arg(name, args.get(1), &RECV_OPTIONS, false)?;
                let framing_modes = usize::from(options.expect_bytes > 0)
                    + usize::from(options.idle_timeout.is_some())
                    + usize::from(options.read_until_close);
                if framing_modes > 1 {
                    return Err(format!(
                        "{name} expects at most one framing mode: expect_bytes, idle_timeout_ms, or read_until_close"
                    ));
                }
                let mut store = context.state().guest_tcp().borrow_mut();
                let connection = store
                    .connections
                    .get_mut(&handle)
                    .ok_or_else(|| format!("{name} failed: unknown or closed connection handle"))?;
                let received = connection.recv(TcpRecvOptions {
                    timeout: options.timeout,
                    max_bytes: options.max_bytes,
                    expect_bytes: options.expect_bytes,
                    idle_timeout: options.idle_timeout,
                    read_until_close: options.read_until_close,
                });
                let bytes = match received {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        if let Some(connection) = store.connections.remove(&handle) {
                            connection.close();
                        }
                        return Err(error.replacen("tcp_recv:", &format!("{name}:"), 1));
                    }
                };
                if name == "tcp_recv_b64" {
                    Ok(Value::Text(BASE64.encode(bytes)))
                } else {
                    match String::from_utf8(bytes) {
                        Ok(text) => Ok(Value::Text(text)),
                        Err(_) => {
                            // Bytes were consumed; the stream is
                            // desynced for text callers, so poison.
                            if let Some(connection) = store.connections.remove(&handle) {
                                connection.close();
                            }
                            Err(format!(
                                "{name} response is not UTF-8 text; use tcp_recv_b64 for binary protocols"
                            ))
                        }
                    }
                }
            }
            "tcp_close" => {
                if args.len() != 1 {
                    return Err(format!("tcp_close expects 1 argument, got {}", args.len()));
                }
                let handle = handle_arg(name, &args[0])?;
                let mut store = context.state().guest_tcp().borrow_mut();
                match store.connections.remove(&handle) {
                    Some(connection) => {
                        connection.close();
                        Ok(Value::Bool(true))
                    }
                    None => Ok(Value::Bool(false)),
                }
            }
            _ => Err(format!("unknown TCP builtin: {name}")),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::direct_tcp_builtin;
        use crate::{ExecutionContext, Value};
        use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
        use std::collections::HashMap;
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;
        use std::time::Duration;

        fn options(pairs: &[(&str, Value)]) -> Value {
            Value::Map(
                pairs
                    .iter()
                    .map(|(key, value)| (key.to_string(), value.clone()))
                    .collect::<HashMap<_, _>>(),
            )
        }

        fn open(context: &ExecutionContext, port: u16) -> Value {
            direct_tcp_builtin(
                "tcp_open",
                &[Value::Text("127.0.0.1".into()), Value::Number(port as i64)],
                Some(context),
            )
            .expect("tcp_open should succeed")
        }

        fn call(context: &ExecutionContext, name: &str, args: &[Value]) -> Result<Value, String> {
            direct_tcp_builtin(name, args, Some(context))
        }

        /// Postgres-shaped multi-round auth: startup -> AuthenticationSASL
        /// -> SASLInitialResponse -> server-first -> client-final ->
        /// server-final/ReadyForQuery, then a simple query round. Each
        /// server message is type byte + BE length + body, sent in
        /// split segments; the client must exact-frame 1, then 4, then
        /// body bytes on ONE connection. Fake server: framing proof
        /// only, no SCRAM math.
        #[test]
        fn tcp_handles_postgres_shaped_multi_round_auth() {
            fn pg_message(kind: u8, body: &[u8]) -> Vec<u8> {
                let mut message = vec![kind];
                message.extend_from_slice(&((body.len() + 4) as u32).to_be_bytes());
                message.extend_from_slice(body);
                message
            }
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut startup = [0_u8; 8];
                stream.read_exact(&mut startup).unwrap();
                assert_eq!(&startup[4..], &[0, 3, 0, 0]); // protocol 3.0
                                                          // AuthenticationSASL (R, code 10, SCRAM-SHA-256\0\0),
                                                          // split across segments to prove exact reassembly.
                let sasl = pg_message(b'R', &[0, 0, 0, 10, b'S', b'C', 0, 0]);
                stream.write_all(&sasl[..3]).unwrap();
                thread::sleep(Duration::from_millis(30));
                stream.write_all(&sasl[3..]).unwrap();
                let mut initial = [0_u8; 6];
                stream.read_exact(&mut initial).unwrap();
                assert_eq!(&initial, b"p\0\0\0\x02x"); // SASLInitialResponse shape
                stream
                    .write_all(&pg_message(b'R', &[0, 0, 0, 11, b'r', b'=', b's']))
                    .unwrap();
                let mut final_msg = [0_u8; 6];
                stream.read_exact(&mut final_msg).unwrap();
                assert_eq!(&final_msg, b"p\0\0\0\x02y");
                // AuthenticationOk + ReadyForQuery in one segment: the
                // client must not swallow the second message.
                let mut tail = pg_message(b'R', &[0, 0, 0, 0]);
                tail.extend_from_slice(&pg_message(b'Z', b"I"));
                stream.write_all(&tail).unwrap();
                let mut query = [0_u8; 5];
                stream.read_exact(&mut query).unwrap();
                assert_eq!(&query, b"Q\0\0\0\x05");
                stream.write_all(&pg_message(b'C', b"SELECT 1\0")).unwrap();
            });

            let context = ExecutionContext::new();
            let conn = open(&context, port);
            // StartupMessage shape: length + protocol 3.0.
            let startup = BASE64.encode([0, 0, 0, 8, 0, 3, 0, 0]);
            assert_eq!(
                call(
                    &context,
                    "tcp_send_b64",
                    &[conn.clone(), Value::Text(startup)]
                )
                .unwrap(),
                Value::Number(8)
            );
            let recv_exact = |count: i64| -> Vec<u8> {
                let value = call(
                    &context,
                    "tcp_recv_b64",
                    &[
                        conn.clone(),
                        options(&[("expect_bytes", Value::Number(count))]),
                    ],
                )
                .expect("exact recv");
                let Value::Text(encoded) = value else {
                    panic!("tcp_recv_b64 must return text");
                };
                BASE64.decode(encoded).unwrap()
            };
            let read_pg = |recv_exact: &dyn Fn(i64) -> Vec<u8>| -> (u8, Vec<u8>) {
                let kind = recv_exact(1)[0];
                let header = recv_exact(4);
                let length = u32::from_be_bytes(header.try_into().unwrap()) as usize;
                (kind, recv_exact((length - 4) as i64))
            };
            assert_eq!(
                read_pg(&recv_exact),
                (b'R', vec![0, 0, 0, 10, b'S', b'C', 0, 0])
            );
            call(
                &context,
                "tcp_send_b64",
                &[conn.clone(), Value::Text(BASE64.encode(b"p\0\0\0\x02x"))],
            )
            .unwrap();
            assert_eq!(read_pg(&recv_exact).1, vec![0, 0, 0, 11, b'r', b'=', b's']);
            call(
                &context,
                "tcp_send_b64",
                &[conn.clone(), Value::Text(BASE64.encode(b"p\0\0\0\x02y"))],
            )
            .unwrap();
            assert_eq!(read_pg(&recv_exact), (b'R', vec![0, 0, 0, 0]));
            assert_eq!(read_pg(&recv_exact), (b'Z', b"I".to_vec()));
            call(
                &context,
                "tcp_send_b64",
                &[conn.clone(), Value::Text(BASE64.encode(b"Q\0\0\0\x05"))],
            )
            .unwrap();
            assert_eq!(read_pg(&recv_exact), (b'C', b"SELECT 1\0".to_vec()));
            assert_eq!(
                call(&context, "tcp_close", std::slice::from_ref(&conn)).unwrap(),
                Value::Bool(true)
            );
            assert_eq!(
                call(&context, "tcp_close", &[conn]).unwrap(),
                Value::Bool(false)
            );
            server.join().unwrap();
        }

        /// MySQL-shaped: server speaks first (handshake packet), auth
        /// reply depends on the salt in it, then an auth-switch round.
        /// Packet = 3-byte LE length + sequence + body.
        #[test]
        fn tcp_handles_mysql_shaped_server_speaks_first() {
            fn packet(sequence: u8, body: &[u8]) -> Vec<u8> {
                let mut packet = vec![
                    (body.len() & 0xff) as u8,
                    ((body.len() >> 8) & 0xff) as u8,
                    ((body.len() >> 16) & 0xff) as u8,
                    sequence,
                ];
                packet.extend_from_slice(body);
                packet
            }
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                // HandshakeV10 shape: protocol 10, version, salt part.
                stream
                    .write_all(&packet(0, &[10, b'8', 0, 1, 2, 3, 4, 5, 6, 7, 8]))
                    .unwrap();
                let mut auth = [0_u8; 8];
                stream.read_exact(&mut auth).unwrap();
                assert_eq!(&auth[..4], &[4, 0, 0, 1]); // len 4, seq 1
                                                       // Auth switch request, then OK after second reply.
                stream.write_all(&packet(2, &[0xfe, b'c', 0])).unwrap();
                let mut auth2 = [0_u8; 7];
                stream.read_exact(&mut auth2).unwrap();
                assert_eq!(&auth2[..4], &[3, 0, 0, 3]);
                stream.write_all(&packet(4, &[0x00, 0x00])).unwrap();
            });
            let context = ExecutionContext::new();
            let conn = open(&context, port);
            let recv_packet = |conn: &Value| -> (u8, Vec<u8>) {
                let header = call(
                    &context,
                    "tcp_recv_b64",
                    &[conn.clone(), options(&[("expect_bytes", Value::Number(4))])],
                )
                .unwrap();
                let Value::Text(header) = header else {
                    panic!("text expected");
                };
                let header = BASE64.decode(header).unwrap();
                let length =
                    header[0] as usize | (header[1] as usize) << 8 | (header[2] as usize) << 16;
                let body = call(
                    &context,
                    "tcp_recv_b64",
                    &[
                        conn.clone(),
                        options(&[("expect_bytes", Value::Number(length as i64))]),
                    ],
                )
                .unwrap();
                let Value::Text(body) = body else {
                    panic!("text expected");
                };
                (header[3], BASE64.decode(body).unwrap())
            };
            let (sequence, handshake) = recv_packet(&conn);
            assert_eq!(sequence, 0);
            assert_eq!(handshake[0], 10);
            // Auth reply derived from the handshake salt bytes.
            let mut reply = vec![4, 0, 0, 1];
            reply.extend_from_slice(&handshake[3..7]);
            call(
                &context,
                "tcp_send_b64",
                &[conn.clone(), Value::Text(BASE64.encode(reply))],
            )
            .unwrap();
            assert_eq!(recv_packet(&conn), (2, vec![0xfe, b'c', 0]));
            call(
                &context,
                "tcp_send_b64",
                &[
                    conn.clone(),
                    Value::Text(BASE64.encode([3, 0, 0, 3, 9, 9, 9])),
                ],
            )
            .unwrap();
            assert_eq!(recv_packet(&conn), (4, vec![0x00, 0x00]));
            assert_eq!(
                call(&context, "tcp_close", &[conn]).unwrap(),
                Value::Bool(true)
            );
            server.join().unwrap();
        }

        /// Mongo-shaped OP_MSG rounds: 16-byte header (LE length,
        /// request id, response-to, opCode 2013) + body; hello then
        /// saslStart/saslContinue on one handle.
        #[test]
        fn tcp_handles_mongo_shaped_op_msg_rounds() {
            fn op_msg(request_id: i32, body: &[u8]) -> Vec<u8> {
                let mut message = Vec::new();
                message.extend_from_slice(&((16 + body.len()) as i32).to_le_bytes());
                message.extend_from_slice(&request_id.to_le_bytes());
                message.extend_from_slice(&0_i32.to_le_bytes());
                message.extend_from_slice(&2013_i32.to_le_bytes());
                message.extend_from_slice(body);
                message
            }
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                for (expected_id, reply_body) in [
                    (1, &b"\x00hello-ok"[..]),
                    (2, &b"\x00sasl-1"[..]),
                    (3, &b"\x00sasl-done"[..]),
                ] {
                    let mut header = [0_u8; 16];
                    stream.read_exact(&mut header).unwrap();
                    let length = i32::from_le_bytes(header[0..4].try_into().unwrap()) as usize;
                    assert_eq!(
                        i32::from_le_bytes(header[4..8].try_into().unwrap()),
                        expected_id
                    );
                    assert_eq!(i32::from_le_bytes(header[12..16].try_into().unwrap()), 2013);
                    let mut body = vec![0_u8; length - 16];
                    stream.read_exact(&mut body).unwrap();
                    stream
                        .write_all(&op_msg(expected_id + 100, reply_body))
                        .unwrap();
                }
            });
            let context = ExecutionContext::new();
            let conn = open(&context, port);
            for (request_id, expected) in [(1, "\0hello-ok"), (2, "\0sasl-1"), (3, "\0sasl-done")] {
                call(
                    &context,
                    "tcp_send_b64",
                    &[
                        conn.clone(),
                        Value::Text(BASE64.encode(op_msg(request_id, b"\x00cmd"))),
                    ],
                )
                .unwrap();
                let header = call(
                    &context,
                    "tcp_recv_b64",
                    &[
                        conn.clone(),
                        options(&[("expect_bytes", Value::Number(16))]),
                    ],
                )
                .unwrap();
                let Value::Text(header) = header else {
                    panic!("text expected");
                };
                let header = BASE64.decode(header).unwrap();
                let length = i32::from_le_bytes(header[0..4].try_into().unwrap()) as usize;
                let body = call(
                    &context,
                    "tcp_recv_b64",
                    &[
                        conn.clone(),
                        options(&[("expect_bytes", Value::Number((length - 16) as i64))]),
                    ],
                )
                .unwrap();
                let Value::Text(body) = body else {
                    panic!("text expected");
                };
                assert_eq!(BASE64.decode(body).unwrap(), expected.as_bytes());
            }
            assert_eq!(
                call(&context, "tcp_close", &[conn]).unwrap(),
                Value::Bool(true)
            );
            server.join().unwrap();
        }

        #[test]
        fn tcp_handles_text_chunk_idle_eof_and_poison_rules() {
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                // 1) RESP-style rounds kept open, then peer closes.
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0_u8; 4];
                stream.read_exact(&mut request).unwrap();
                stream.write_all(b"+PONG\r\n").unwrap();
                stream.read_exact(&mut request).unwrap();
                stream.write_all(b"+OK\r\n").unwrap();
                drop(stream);
                // 2) Silent peer for the deadline/poison check.
                let (mut stream, _) = listener.accept().unwrap();
                thread::sleep(Duration::from_millis(600));
                let _ = stream.write_all(b"late");
            });
            let context = ExecutionContext::new();
            let conn = open(&context, port);
            assert_eq!(
                call(
                    &context,
                    "tcp_send",
                    &[conn.clone(), Value::Text("PING".into())]
                )
                .unwrap(),
                Value::Number(4)
            );
            // Validation error keeps the handle.
            assert!(call(
                &context,
                "tcp_recv",
                &[
                    conn.clone(),
                    options(&[
                        ("expect_bytes", Value::Number(2)),
                        ("idle_timeout_ms", Value::Number(50)),
                    ]),
                ],
            )
            .is_err());
            assert_eq!(
                call(
                    &context,
                    "tcp_recv",
                    &[
                        conn.clone(),
                        options(&[("idle_timeout_ms", Value::Number(50))]),
                    ],
                )
                .unwrap(),
                Value::Text("+PONG\r\n".into())
            );
            call(
                &context,
                "tcp_send",
                &[conn.clone(), Value::Text("AUTH".into())],
            )
            .unwrap();
            assert_eq!(
                call(&context, "tcp_recv", std::slice::from_ref(&conn)).unwrap(),
                Value::Text("+OK\r\n".into())
            );
            // Peer closed: chunk recv returns empty, close still true.
            assert_eq!(
                call(&context, "tcp_recv", std::slice::from_ref(&conn)).unwrap(),
                Value::Text(String::new())
            );
            assert_eq!(
                call(&context, "tcp_close", std::slice::from_ref(&conn)).unwrap(),
                Value::Bool(true)
            );
            // Closed handle: send/recv error, close false.
            assert!(call(
                &context,
                "tcp_send",
                &[conn.clone(), Value::Text("x".into())]
            )
            .is_err());
            assert_eq!(
                call(&context, "tcp_close", &[conn]).unwrap(),
                Value::Bool(false)
            );

            // Deadline error poisons: handle removed, close is false.
            let conn = open(&context, port);
            let error = call(
                &context,
                "tcp_recv",
                &[conn.clone(), options(&[("timeout_ms", Value::Number(200))])],
            )
            .expect_err("silent peer must hit the deadline");
            assert!(error.contains("deadline"), "{error}");
            assert_eq!(
                call(&context, "tcp_close", &[conn]).unwrap(),
                Value::Bool(false)
            );
            server.join().unwrap();
        }

        #[test]
        fn tcp_handles_bounds_context_isolation_and_reset() {
            // No context: fail closed, no global registry.
            assert!(direct_tcp_builtin(
                "tcp_open",
                &[Value::Text("127.0.0.1".into()), Value::Number(6379)],
                None,
            )
            .is_err());
            let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = thread::spawn(move || {
                // Accept and hold every connection until clients close.
                let mut held = Vec::new();
                listener.set_nonblocking(true).unwrap();
                let started = std::time::Instant::now();
                while started.elapsed() < Duration::from_millis(1500) {
                    match listener.accept() {
                        Ok((stream, _)) => held.push(stream),
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                }
            });
            let mut context = ExecutionContext::new();
            // Validation: scheme host, bad port, unknown option.
            for args in [
                vec![
                    Value::Text("redis://127.0.0.1".into()),
                    Value::Number(port as i64),
                ],
                vec![Value::Text("127.0.0.1".into()), Value::Number(0)],
                vec![
                    Value::Text("127.0.0.1".into()),
                    Value::Number(port as i64),
                    options(&[("max_bytes", Value::Number(4))]),
                ],
            ] {
                assert!(call(&context, "tcp_open", &args).is_err());
            }
            // Handle cap: 16 open, 17th refused; freeing one reopens.
            let mut handles = Vec::new();
            for _ in 0..16 {
                handles.push(open(&context, port));
            }
            let error = call(
                &context,
                "tcp_open",
                &[Value::Text("127.0.0.1".into()), Value::Number(port as i64)],
            )
            .expect_err("17th handle must be refused");
            assert!(error.contains("16 open connections"), "{error}");
            // A handle means nothing in another context.
            let other = ExecutionContext::new();
            assert!(call(
                &other,
                "tcp_send",
                &[handles[0].clone(), Value::Text("x".into())]
            )
            .is_err());
            assert_eq!(
                call(&other, "tcp_close", &[handles[0].clone()]).unwrap(),
                Value::Bool(false)
            );
            // Reset closes everything and stale handles cannot alias.
            let stale = handles[0].clone();
            context.reset_for_run();
            assert_eq!(
                call(&context, "tcp_close", std::slice::from_ref(&stale)).unwrap(),
                Value::Bool(false)
            );
            let fresh = open(&context, port);
            assert_ne!(fresh, stale);
            assert_eq!(
                call(&context, "tcp_close", &[fresh]).unwrap(),
                Value::Bool(true)
            );
            server.join().unwrap();
        }
    }
}
