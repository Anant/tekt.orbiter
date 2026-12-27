use super::*;
use std::io::Write;
use std::net::TcpStream;
use std::sync::mpsc;
use std::thread;

const ORIGIN: &str = "chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HOST: &str = "127.0.0.1:41479";

fn granted() -> Bridge {
    let bridge = Bridge::default();
    bridge.lock().grant = Some(Grant {
        origin: ORIGIN.into(),
        bearer: "voice-secret".into(),
        response_key: "proof-key".into(),
    });
    bridge
}

fn request(path: &str, origin: &str, host: &str, auth: &str) -> (Request, TcpStream) {
    let server = Server::http((BIND_HOST, 0)).unwrap();
    let mut client = TcpStream::connect(server.server_addr().to_ip().unwrap()).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    write!(
        client,
        "POST {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n"
    )
    .unwrap();
    if !origin.is_empty() {
        write!(client, "Origin: {origin}\r\n").unwrap();
    }
    if !auth.is_empty() {
        write!(client, "Authorization: Bearer {auth}\r\n").unwrap();
    }
    write!(client, "Content-Length: 0\r\n\r\n").unwrap();
    (
        server
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap(),
        client,
    )
}

#[test]
fn firefox_posts_preserve_extension_identity_for_pairing_and_polling() {
    let origin = "moz-extension://12345678-abcd-4321-9876-123456789abc";
    let (pair, _client) = request("/pair?voice=1", origin, HOST, "");
    assert!(matches!(route_for(pair.method(), "/pair"), Route::Pair));
    assert_eq!(identity(&pair, 41479), Some(origin));
    let bridge = granted();
    bridge.lock().grant.as_mut().unwrap().origin = origin.into();
    let (poll, _client) = request("/voice/commands", origin, HOST, "voice-secret");
    assert!(matches!(
        route_for(poll.method(), poll.url()),
        Route::Voice(Action::Commands)
    ));
    assert_eq!(
        authenticate(&bridge, &poll, 41479),
        Ok((0, "proof-key".into()))
    );
    for untrusted in ["", "null", "https://example.com"] {
        let (pair, _client) = request("/pair?voice=1", untrusted, HOST, "");
        assert_eq!(identity(&pair, 41479), None);
    }
}

#[test]
fn response_proof_matches_web_crypto_wire_format() {
    assert_eq!(
        response_proof(&"a".repeat(64), "/voice/commands", "challenge", "{}"),
        "1+J1f2FdOn9bNQdPYgVY3HV0W6ESEmR7lFZdhrFgjGQ="
    );
}

#[test]
fn voice_requires_exact_pair_origin_host_port_and_separate_bearer() {
    let bridge = granted();
    for (origin, host, secret, expected) in [
        (ORIGIN, HOST, "voice-secret", Ok(0)),
        ("https://example.com", HOST, "voice-secret", Err(403)),
        ("", HOST, "voice-secret", Err(403)),
        ("moz-extension://other", HOST, "voice-secret", Err(403)),
        (ORIGIN, "example.com:41479", "voice-secret", Err(403)),
        (ORIGIN, "127.0.0.1:41480", "voice-secret", Err(403)),
        (ORIGIN, "127.0.0.1", "voice-secret", Err(403)),
        (ORIGIN, HOST, "", Err(401)),
        (ORIGIN, HOST, "index-secret", Err(401)),
        (
            ORIGIN,
            HOST,
            "voice-secret\r\nAuthorization: Bearer second",
            Err(401),
        ),
    ] {
        let (req, _client) = request("/voice/stop", origin, host, secret);
        assert_eq!(
            authenticate(&bridge, &req, 41479).map(|pair| pair.0),
            expected
        );
    }
}

fn command(payload: Payload, age: Duration) -> (Bridge, Controller, u64) {
    let controller = Controller::default();
    let session = controller.begin(SessionKind::VoiceSearch).unwrap();
    let id = session.id.0;
    let bridge = granted();
    bridge.lock().command = Some(Command {
        session,
        payload,
        created: Instant::now() - age,
        owner: None,
    });
    (bridge, controller, id)
}

fn claim(id: u64) -> Receipt {
    Receipt {
        version: 1,
        session_id: id,
        command_id: id,
        ok: None,
    }
}

fn open() -> Payload {
    Payload::Open {
        url: "https://chatgpt.com/".into(),
    }
}

#[test]
fn desktop_claim_is_final_even_before_completion() {
    let (bridge, controller, id) = command(open(), GRACE);
    {
        let mut state = bridge.lock();
        let cmd = state.command.as_mut().unwrap();
        assert!(!cmd.claim(
            id,
            Owner::Desktop,
            cmd.created + GRACE - Duration::from_millis(1)
        ));
        assert!(cmd.claim(id, Owner::Desktop, cmd.created + GRACE));
        assert!(!cmd.claim(id, Owner::Desktop, Instant::now()));
    }
    assert_eq!(receipt(&bridge, &controller, 0, claim(id), true), Err(410));
    assert_eq!(
        receipt(
            &bridge,
            &controller,
            0,
            Receipt {
                ok: Some(true),
                ..claim(id)
            },
            false
        ),
        Err(410)
    );
}

#[test]
fn racing_extension_and_fallback_have_exactly_one_winner() {
    let (bridge, controller, id) = command(open(), GRACE);
    let start = std::sync::Barrier::new(2);
    thread::scope(|scope| {
        let desktop = scope.spawn(|| {
            start.wait();
            bridge
                .lock()
                .command
                .as_mut()
                .unwrap()
                .claim(id, Owner::Desktop, Instant::now())
        });
        start.wait();
        let extension = receipt(&bridge, &controller, 0, claim(id), true);
        assert_ne!(desktop.join().unwrap(), extension.is_ok());
        assert_eq!(receipt(&bridge, &controller, 0, claim(id), true), Err(410));
    });
}

#[test]
fn cancelled_expired_and_wrong_session_commands_are_gone() {
    assert_eq!(TTL, Duration::from_secs(10));
    let (bridge, controller, id) = command(open(), TTL);
    assert_eq!(receipt(&bridge, &controller, 0, claim(id), true), Err(410));
    let (bridge, controller, id) = command(open(), Duration::ZERO);
    assert_eq!(
        receipt(&bridge, &controller, 0, claim(id + 1), true),
        Err(410)
    );
    controller.stop(StopReason::Hotkey);
    assert_eq!(receipt(&bridge, &controller, 0, claim(id), true), Err(410));
}

#[test]
fn insertion_is_reference_only_and_never_runs_on_desktop_or_retries() {
    assert!(!Payload::Open {
        url: "file:///etc/passwd".into()
    }
    .valid());
    assert!(!Payload::Focus {
        url: format!("https://chatgpt.com/{}", "x".repeat(2048))
    }
    .valid());
    for extra in ["text", "audio", "submit"] {
        let value = json!({"kind":"insert_text","ref_id":7,(extra):true});
        assert!(serde_json::from_value::<Payload>(value).is_err());
    }
    let (bridge, controller, id) = command(Payload::InsertText { ref_id: 7 }, GRACE);
    assert!(!bridge
        .lock()
        .command
        .as_mut()
        .unwrap()
        .claim(id, Owner::Desktop, Instant::now()));
    let (_, wire) = receipt(&bridge, &controller, 0, claim(id), true).unwrap();
    assert_eq!(wire["submit"], false);
    assert_eq!(wire["payload"], json!({"kind":"insert_text","ref_id":7}));
    assert_eq!(receipt(&bridge, &controller, 0, claim(id), true), Err(410));
    receipt(
        &bridge,
        &controller,
        0,
        Receipt {
            ok: Some(false),
            ..claim(id)
        },
        false,
    )
    .unwrap();
    assert_eq!(receipt(&bridge, &controller, 0, claim(id), true), Err(410));
    assert!(controller.snapshot().active.is_none());
}

#[test]
fn http_stop_responds_before_busy_worker_is_released() {
    let host = Arc::new(VoiceHost::new());
    let session = host.controller.begin(SessionKind::VoiceSearch).unwrap();
    host.controller.set_phase(&session, Phase::Working);
    let (ready, started) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    let _worker = host
        .controller
        .spawn(&session, move |_| {
            ready.send(()).unwrap();
            blocked.recv_timeout(Duration::from_secs(5)).ok();
        })
        .unwrap();
    started.recv_timeout(Duration::from_secs(2)).unwrap();
    let server = Arc::new(Server::http((BIND_HOST, 0)).unwrap());
    let port = server.server_addr().to_ip().unwrap().port();
    let service = Arc::new(Service {
        port,
        token: Mutex::new("index-secret".into()),
        pair_until: Mutex::new(None),
        voice: granted(),
        handoffs: Default::default(),
    });
    let shared = service.clone();
    let (polling, poll_started) = mpsc::channel();
    let poll = crate::session::CancelToken::new();
    let stalled = poll.clone();
    serve(server.clone(), service.clone(), move |req, _| {
        let (generation, _) = authenticate(&shared.voice, req, port).unwrap();
        match route_for(req.method(), req.url()) {
            Route::Voice(Action::Commands) => {
                polling.send(()).unwrap();
                let _ = stalled.wait(Duration::from_secs(5));
                json(200, "{}".into(), Some(ORIGIN))
            }
            Route::VoiceStop => {
                let (status, value) = stop(&shared.voice, &host, generation).unwrap();
                json(status, value.to_string(), Some(ORIGIN))
            }
            _ => panic!("unexpected route"),
        }
    })
    .unwrap();
    let send = |path: &str| {
        let mut stream = TcpStream::connect((BIND_HOST, port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(stream,"{path} HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\nOrigin: {ORIGIN}\r\nAuthorization: Bearer voice-secret\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
        stream
    };
    let _poll = send("GET /voice/commands");
    poll_started.recv_timeout(Duration::from_secs(2)).unwrap();
    let start = Instant::now();
    let mut client = send("POST /voice/stop");
    let mut buf = [0; 128];
    let n = client.read(&mut buf).unwrap();
    assert!(buf[..n].starts_with(b"HTTP/1.1 200"));
    assert!(start.elapsed() < Duration::from_secs(1));
    assert!(session.token.is_cancelled());
    assert_eq!(service.voice.generation(), 1);
    poll.cancel();
    server.unblock();
    release.send(()).unwrap();
}

#[test]
fn listen_requires_fresh_native_confirmation_and_an_idle_host() {
    let bridge = granted();
    let host = VoiceHost::new();
    assert_eq!(LISTEN, Duration::from_secs(15));
    assert_eq!(
        authorize_listen(&bridge, &host, 0, || panic!("no prompt before consent")),
        Err(403)
    );
    host.load_consent(Some("granted"));
    assert_eq!(authorize_listen(&bridge, &host, 0, || false), Err(403));
    assert_eq!(authorize_listen(&bridge, &host, 0, || true), Ok(()));
    host.controller.begin(SessionKind::Dictation).unwrap();
    assert_eq!(
        authorize_listen(&bridge, &host, 0, || panic!("busy")),
        Err(409)
    );
    host.stop(StopReason::Hotkey);
    assert_eq!(
        authorize_listen(&bridge, &host, 0, || {
            stop(&bridge, &host, 0).unwrap();
            true
        }),
        Err(410)
    );
}

#[test]
fn v1_command_names_and_methods_are_explicit() {
    for method in [Method::Get, Method::Post] {
        assert!(matches!(
            route_for(&method, "/voice/commands"),
            Route::Voice(Action::Commands)
        ));
    }
    for (method, path) in [
        (Method::Post, "/voice/intent"),
        (Method::Post, "/voice/listen"),
        (Method::Get, "/voice/events"),
        (Method::Post, "/voice/commands/claim"),
        (Method::Post, "/voice/commands/result"),
    ] {
        assert!(matches!(route_for(&method, path), Route::Voice(_)));
        let wrong = if method == Method::Post {
            Method::Get
        } else {
            Method::Post
        };
        assert!(matches!(route_for(&wrong, path), Route::Missing));
    }
    let results = Payload::ShowResults {
        ids: vec!["item".into()],
    };
    assert!(results.desktop_url().is_none());
    for (payload, kind) in [
        (open(), "open_item"),
        (
            Payload::Focus {
                url: "https://claude.ai/".into(),
            },
            "focus_item",
        ),
        (results, "show_results"),
    ] {
        assert!(payload.valid());
        assert_eq!(json!(payload)["kind"], kind);
    }
}

fn test_server(
    handler: impl Fn(&mut Request, u64) -> Reply + Clone + Send + 'static,
) -> (Arc<Server>, u16) {
    let server = Arc::new(Server::http((BIND_HOST, 0)).unwrap());
    let port = server.server_addr().to_ip().unwrap().port();
    let service = Arc::new(Service {
        port,
        token: Mutex::new(String::new()),
        pair_until: Mutex::new(None),
        voice: granted(),
        handoffs: Default::default(),
    });
    serve(server.clone(), service, handler).unwrap();
    (server, port)
}

fn send_http(port: u16, path: &str) -> TcpStream {
    let mut client = TcpStream::connect((BIND_HOST, port)).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    write!(
        client,
        "{path} HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    client
}

fn expect_success(mut client: TcpStream) {
    let mut status = [0; 12];
    client.read_exact(&mut status).unwrap();
    assert_eq!(&status, b"HTTP/1.1 200");
}

#[test]
fn pairing_dialog_does_not_stall_companion_requests() {
    let (entered, waiting) = mpsc::channel();
    let release = crate::session::CancelToken::new();
    let dialog = release.clone();
    let (server, port) = test_server(move |request, _| {
        if request.url() == "/pair?voice=1" {
            entered.send(()).unwrap();
            let _ = dialog.wait(Duration::from_secs(5));
        }
        json(200, "{}".into(), None)
    });
    let pairing = send_http(port, "GET /pair?voice=1");
    waiting.recv_timeout(Duration::from_secs(2)).unwrap();
    for path in ["GET /health", "POST /chats", "POST /mcp"] {
        expect_success(send_http(port, path));
    }
    release.cancel();
    expect_success(pairing);
    server.unblock();
}

#[test]
fn blocked_overflow_response_does_not_delay_stop() {
    let (entered, waiting) = mpsc::channel();
    let release = crate::session::CancelToken::new();
    let busy = release.clone();
    let (server, port) = test_server(move |request, _| {
        match request.url() {
            "/busy" => {
                entered.send("busy").unwrap();
                let _ = busy.wait(Duration::from_secs(6));
            }
            "/voice/events" => entered.send("overflow dispatched").unwrap(),
            _ => (),
        }
        json(200, "{}".into(), None)
    });
    let mut pipeline = send_http(port, "GET /busy");
    assert_eq!(
        waiting.recv_timeout(Duration::from_secs(2)).unwrap(),
        "busy"
    );
    // HTTP/1.1 writes are ordered. The overflow 503 cannot be written until
    // /busy responds. A marker behind it must still reach the voice lane.
    let fill = format!("GET /health HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\n\r\n")
        .repeat(LANE_CAPACITY + 1);
    write!(
        pipeline,
        "{fill}GET /voice/events HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    assert_eq!(
        waiting.recv_timeout(Duration::from_secs(2)).unwrap(),
        "overflow dispatched"
    );
    expect_success(send_http(port, "POST /voice/stop"));
    release.cancel();
    let mut replies = String::new();
    pipeline.read_to_string(&mut replies).unwrap();
    assert_eq!(replies.matches("HTTP/1.1 503").count(), 1);
    server.unblock();
}

#[test]
fn stop_serializes_with_desktop_launch_and_prevents_late_dispatch() {
    let host = VoiceHost::new();
    let bridge = granted();
    let session = host.controller.begin(SessionKind::VoiceSearch).unwrap();
    let id = session.id.0;
    bridge.lock().command = Some(Command {
        session,
        created: Instant::now() - GRACE,
        payload: open(),
        owner: None,
    });
    let (started, launching) = mpsc::channel();
    let (release, blocked) = mpsc::channel();
    let (done, stopped) = mpsc::channel();
    thread::scope(|scope| {
        let launch = scope.spawn(|| {
            launch_desktop(&bridge, id, move |_| {
                started.send(()).unwrap();
                blocked.recv_timeout(Duration::from_secs(3)).unwrap();
                Ok(())
            })
        });
        launching.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(bridge.generation(), 0);
        scope.spawn(|| done.send(stop(&bridge, &host, 0)).unwrap());
        assert_eq!(
            stopped.recv_timeout(Duration::from_millis(100)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        release.send(()).unwrap();
        assert_eq!(launch.join().unwrap(), Some(StopReason::Finished));
        assert_eq!(
            stopped
                .recv_timeout(Duration::from_secs(2))
                .unwrap()
                .unwrap()
                .0,
            200
        );
    });
    let (pending, _, id) = command(open(), GRACE);
    stop(&pending, &host, 0).unwrap();
    assert_eq!(
        launch_desktop(&pending, id, |_| panic!("launch after stop")),
        None
    );
}

#[test]
fn pipelined_stop_and_preflight_do_not_hold_other_clients() {
    let (tx, rx) = mpsc::channel();
    let release = crate::session::CancelToken::new();
    let dialog = release.clone();
    let host = Arc::new(VoiceHost::new());
    let bridge = Arc::new(granted());
    let shared = host.clone();
    let (server, port) = test_server(move |req, _| {
        match (req.method(), req.url()) {
            (Method::Get, "/pair?voice=1") => {
                tx.send("pair").unwrap();
                let _ = dialog.wait(Duration::from_secs(6));
            }
            (Method::Options, "/voice/stop") => tx.send("options").unwrap(),
            (Method::Post, "/voice/stop") => {
                stop(&bridge, &shared, bridge.generation()).unwrap();
                tx.send("stop").unwrap();
            }
            _ => panic!("unexpected request"),
        }
        json(200, "{}".into(), None)
    });
    let wait = || rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let mut pipeline = send_http(port, "GET /pair?voice=1");
    assert_eq!(wait(), "pair");
    let first = host.controller.begin(SessionKind::VoiceSearch).unwrap();
    // Enough pending replies to occupy every writer without connection affinity.
    for _ in 0..RESPONSE_WORKERS {
        write!(
            pipeline,
            "OPTIONS /voice/stop HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\n\r\n"
        )
        .unwrap();
        assert_eq!(wait(), "options");
    }
    write!(
        pipeline,
        "POST /voice/stop HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\nContent-Length: 0\r\n\r\n"
    )
    .unwrap();
    assert_eq!(wait(), "stop");
    assert!(first.token.is_cancelled());
    let second = host.controller.begin(SessionKind::VoiceSearch).unwrap();
    expect_success(send_http(port, "POST /voice/stop"));
    assert_eq!(wait(), "stop");
    assert!(second.token.is_cancelled());
    release.cancel();
    expect_success(pipeline);
    server.unblock();
}

#[test]
fn queued_overflow_keeps_stop_available_up_to_the_response_limit() {
    let (tx, rx) = mpsc::channel();
    let release = crate::session::CancelToken::new();
    let busy = release.clone();
    let (server, port) = test_server(move |req, _| {
        if req.url() == "/busy" {
            tx.send("busy").unwrap();
            let _ = busy.wait(Duration::from_secs(6));
        } else if req.url() == "/voice/events" {
            tx.send("drained").unwrap();
        }
        json(200, "{}".into(), None)
    });
    let mut pipeline = send_http(port, "GET /busy");
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "busy");
    let flood = format!("GET /health HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\n\r\n")
        .repeat(LANE_CAPACITY + RESPONSE_CAPACITY);
    write!(pipeline,"{flood}GET /voice/events HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\nConnection: close\r\n\r\n").unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), "drained");
    expect_success(send_http(port, "POST /voice/stop"));
    release.cancel();
    let mut replies = String::new();
    pipeline.read_to_string(&mut replies).unwrap();
    let rejected = replies.matches("HTTP/1.1 503").count();
    assert_eq!(rejected, RESPONSE_CAPACITY);
    server.unblock();
}

#[test]
fn saturated_responder_preserves_the_shed_requests_pipeline_slot() {
    let server = Server::http((BIND_HOST, 0)).unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let mut client = send_http(port, "GET /first");
    write!(client,"GET /overload HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\n\r\nGET /later HTTP/1.1\r\nHost: {BIND_HOST}:{port}\r\nConnection: close\r\n\r\n").unwrap();
    let next = || {
        server
            .recv_timeout(Duration::from_secs(2))
            .unwrap()
            .unwrap()
    };
    let first = next();
    let overflow = next();
    let later = next();
    // A rendezvous channel with no waiting receiver forces TrySendError::Full
    // deterministically, without depending on scheduling or machine load.
    let (tx, _rx) = mpsc::sync_channel(0);
    let mut responders = Responders(vec![ResponseWorker {
        tx,
        pending: Default::default(),
        peer: None,
    }]);
    first.respond(json(200, "first".into(), None)).unwrap();
    responders.submit(overflow, json(200, "must not run".into(), None));
    later.respond(json(200, "later".into(), None)).unwrap();
    let mut replies = String::new();
    client.read_to_string(&mut replies).unwrap();
    let slots: Vec<_> = replies.split("HTTP/1.1 ").skip(1).collect();
    assert_eq!(slots.len(), 3);
    assert!(slots[0].ends_with("first"));
    assert!(slots[1].starts_with("503 Service Unavailable\r\n"));
    assert!(slots[1].contains("\r\nConnection: close\r\n"));
    assert!(slots[1].contains("\r\nContent-Length: 0\r\n"));
    assert!(slots[2].ends_with("later"));
}
