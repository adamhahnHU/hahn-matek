//! `dev-server`: the browser-side twin of the Tauri `call` command (ADR-015). Developer tool, loopback only.

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, bail};
use hm_app::{AppService, CommandError, EventSink};
use serde::Deserialize;
use serde_json::Value;
use tiny_http::{Header, Method, Request, Response, Server};

const USAGE: &str = "usage: hahn-matek-cli dev-server [--data-dir <dir>] [--port 1430] [--telegram]";
const MAX_BODY: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct CallBody {
    cmd: String,
    #[serde(default)]
    args: Value,
}

/// Events have no listener in the browser bridge; progress is only logged.
struct LogEvents;

impl EventSink for LogEvents {
    fn emit(&self, name: &str, payload: Value) {
        eprintln!("event {name}: {payload}");
    }
}

fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

/// CORS only for browser pages served from the local machine.
fn is_local_origin(origin: &str) -> bool {
    ["http://localhost", "http://127.0.0.1", "http://[::1]"]
        .iter()
        .any(|p| origin == *p || origin.strip_prefix(p).is_some_and(|rest| rest.starts_with(':')))
}

fn respond(req: Request, status: u16, body: String, origin: Option<String>) {
    let mut resp = Response::from_string(body).with_status_code(status);
    if let Some(h) = header("Content-Type", "application/json; charset=utf-8") {
        resp.add_header(h);
    }
    if let Some(o) = origin.filter(|o| is_local_origin(o)) {
        for (k, v) in [
            ("Access-Control-Allow-Origin", o.as_str()),
            ("Access-Control-Allow-Methods", "POST, OPTIONS"),
            ("Access-Control-Allow-Headers", "content-type"),
            ("Vary", "Origin"),
        ] {
            if let Some(h) = header(k, v) {
                resp.add_header(h);
            }
        }
    }
    let _ = req.respond(resp);
}

fn status_for(e: &CommandError) -> u16 {
    match e {
        CommandError::UnknownCommand => 404,
        CommandError::InvalidArgs | CommandError::InvalidInput { .. } => 400,
        CommandError::NotFound => 404,
        _ => 500,
    }
}

fn handle(mut req: Request, service: &AppService, rt: &tokio::runtime::Handle) {
    let origin = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Origin"))
        .map(|h| h.value.to_string());
    let path = req.url().split('?').next().unwrap_or("").to_string();
    if *req.method() == Method::Options {
        return respond(req, 204, String::new(), origin);
    }
    if *req.method() != Method::Post || !(path == "/call" || path == "/__hm/call") {
        return respond(req, 404, r#"{"code":"unknown_command"}"#.into(), origin);
    }
    let mut raw = Vec::new();
    if req.as_reader().take(MAX_BODY).read_to_end(&mut raw).is_err() {
        return respond(req, 400, r#"{"code":"invalid_args"}"#.into(), origin);
    }
    let (status, body) = match serde_json::from_slice::<CallBody>(&raw) {
        Err(_) => (400, r#"{"code":"invalid_args"}"#.to_string()),
        Ok(call) => match rt.block_on(service.call(&call.cmd, call.args, &LogEvents)) {
            Ok(v) => (200, v.to_string()),
            Err(e) => (
                status_for(&e),
                serde_json::to_string(&e).unwrap_or_else(|_| r#"{"code":"storage"}"#.into()),
            ),
        },
    };
    respond(req, status, body, origin);
}

pub fn run(args: &[String]) -> anyhow::Result<()> {
    let mut data_dir = PathBuf::from("target/dev-data");
    let mut port: u16 = 1430;
    let mut telegram = false;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--data-dir" => data_dir = PathBuf::from(it.next().context(USAGE)?),
            "--telegram" => telegram = true,
            "--port" => port = it.next().context(USAGE)?.parse().context(USAGE)?,
            _ => bail!(USAGE),
        }
    }
    let service =
        Arc::new(AppService::open(&data_dir).map_err(|e| anyhow::anyhow!("cannot open data dir: {e}"))?);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("tokio runtime")?;
    // Capture events (background photo processing) always reach the log; `--telegram` also starts the Telegram
    // worker when a bot token is stored (real network access, developer opt-in).
    {
        let _guard = rt.enter();
        if telegram {
            service.start_capture_worker(Arc::new(LogEvents));
        } else {
            service.set_capture_events(Arc::new(LogEvents));
        }
    }
    let server = Server::http(("127.0.0.1", port))
        .map_err(|e| anyhow::anyhow!("cannot bind 127.0.0.1:{port}: {e}"))?;
    eprintln!(
        "dev bridge on http://127.0.0.1:{port}/call (data: {}) — loopback only, developer tool",
        data_dir.display()
    );
    for req in server.incoming_requests() {
        let service = service.clone();
        let handle_rt = rt.handle().clone();
        std::thread::spawn(move || handle(req, &service, &handle_rt));
    }
    Ok(())
}
