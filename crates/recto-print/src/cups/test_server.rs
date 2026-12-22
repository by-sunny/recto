use super::PrintService;
use super::message::{
    CANCEL_JOB, CREATE_JOB, CREATE_LOCAL_PRINTER, GET_DEFAULT, GET_JOB_ATTRIBUTES,
    GET_PRINTER_ATTRIBUTES, GET_PRINTERS, Request, Response, SEND_DOCUMENT,
};
use super::transport::Server;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub(super) enum Reply {
    Status(u16),
    HttpStatus(u16),
    Nonsense,
    Silence,
    HangsUp,
    HangsUpDuringUpload,
}

#[derive(Debug, Clone)]
pub(super) struct Heard {
    pub operation: u16,
    pub head: String,
    pub request: Response,
    pub document: Vec<u8>,
}

pub(super) struct TestServer {
    folder: tempfile::TempDir,
    heard: Arc<Mutex<Vec<Heard>>>,
}

impl TestServer {
    pub fn start() -> Self {
        Self::with(&[])
    }

    pub fn with(replies: &[(u16, Reply)]) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let listener = UnixListener::bind(folder.path().join("cups.sock")).unwrap();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let replies: HashMap<u16, Reply> = replies.iter().copied().collect();
        let shared = heard.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (replies, heard) = (replies.clone(), shared.clone());
                thread::spawn(move || serve(stream, &replies, &heard));
            }
        });
        Self { folder, heard }
    }

    pub fn service(&self) -> PrintService {
        PrintService {
            server: Server::Socket(self.folder.path().join("cups.sock")),
            user: "someone".to_owned(),
            patience: Duration::from_millis(400),
        }
    }

    pub fn heard(&self, operation: u16) -> Vec<Heard> {
        let heard = self.heard.lock().unwrap();
        heard
            .iter()
            .filter(|heard| heard.operation == operation)
            .cloned()
            .collect()
    }
}

fn serve(
    mut stream: UnixStream,
    replies: &HashMap<u16, Reply>,
    heard: &Mutex<Vec<Heard>>,
) -> Option<()> {
    let mut input = BufReader::new(stream.try_clone().ok()?);
    let mut head = String::new();
    while input.read_line(&mut head).ok()? > 2 {}
    if head.is_empty() {
        return None;
    }
    let mut start = Vec::new();
    let mut body = Vec::new();
    if head.contains("chunked") {
        let mut chunks = 0;
        while let Some(chunk) = read_chunk(&mut input) {
            body.extend_from_slice(&chunk);
            chunks += 1;
            let hangs_up = matches!(
                replies.get(&SEND_DOCUMENT),
                Some(Reply::HangsUpDuringUpload)
            );
            if hangs_up && chunks == 2 {
                return None;
            }
        }
    } else {
        let length = head
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))?
            .parse()
            .ok()?;
        body.resize(length, 0);
        input.read_exact(&mut body).ok()?;
    }
    start.extend_from_slice(&body[..4]);
    let operation = u16::from_be_bytes([start[2], start[3]]);
    let end = body.windows(5).position(|part| part == b"%PDF-");
    let request = Response::read(&body).ok()?;
    heard.lock().unwrap().push(Heard {
        operation,
        head,
        request,
        document: end.map(|end| body[end..].to_vec()).unwrap_or_default(),
    });
    let status = match replies.get(&operation) {
        Some(Reply::Status(status)) => *status,
        Some(Reply::HttpStatus(status)) => {
            let answer = format!("HTTP/1.1 {status} No\r\nContent-Length: 0\r\n\r\n");
            return stream.write_all(answer.as_bytes()).ok();
        }
        Some(Reply::Nonsense) => return stream.write_all(b"HTTP/1.1 200 OK\r\n\r\nhm").ok(),
        Some(Reply::Silence) => {
            thread::sleep(Duration::from_secs(20));
            return None;
        }
        Some(Reply::HangsUp | Reply::HangsUpDuringUpload) => return None,
        None => 0,
    };
    let answer = answer_to(operation, status);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\n\r\n",
        answer.len()
    );
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(&answer).ok()
}

fn read_chunk(input: &mut impl BufRead) -> Option<Vec<u8>> {
    let mut line = String::new();
    input.read_line(&mut line).ok()?;
    let size = usize::from_str_radix(line.trim(), 16).ok()?;
    let mut chunk = vec![0; size + 2];
    input.read_exact(&mut chunk).ok()?;
    chunk.truncate(size);
    (size > 0).then_some(chunk)
}

fn answer_to(operation: u16, status: u16) -> Vec<u8> {
    let answer = Request::new(status);
    let answer = match operation {
        _ if status >= 0x0100 => answer.text("status-message", "not today"),
        GET_PRINTERS | GET_PRINTER_ATTRIBUTES | CREATE_LOCAL_PRINTER => printer(answer),
        GET_DEFAULT => answer.printer_group().name("printer-name", "Office"),
        CREATE_JOB | SEND_DOCUMENT | GET_JOB_ATTRIBUTES => answer
            .job_group()
            .integer("job-id", 42)
            .integer("job-state", 9)
            .keyword("job-state-reasons", "job-completed-successfully"),
        CANCEL_JOB => answer,
        _ => answer,
    };
    answer.finish()
}

fn printer(answer: Request) -> Request {
    answer
        .printer_group()
        .name("printer-name", "Office")
        .text("printer-info", "Office printer")
        .uri("printer-uri-supported", "ipp://localhost/printers/Office")
        .integer("printer-state", 3)
        .boolean("printer-is-accepting-jobs", true)
        .boolean("color-supported", true)
        .integer("copies-supported", 99)
        .keywords(
            "media-supported",
            &[
                "na_letter_8.5x11in",
                "iso_a4_210x297mm",
                "custom_max_216x356mm",
                "unknown",
                "iso_a4_210x297mm",
            ],
        )
        .keyword("media-default", "iso_a4_210x297mm")
        .integer("media-left-margin-supported", 423)
        .integer("media-right-margin-supported", 423)
        .integer("media-top-margin-supported", 500)
        .integer("media-bottom-margin-supported", 500)
        .keywords("print-color-mode-supported", &["color", "monochrome"])
        .keywords("sides-supported", &["one-sided", "two-sided-long-edge"])
}
