use super::message::Response;
use crate::control::{Cancelled, Control};
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PULSE: Duration = Duration::from_millis(100);
const CONNECTING_TIME: Duration = Duration::from_secs(3);
const HEAD_LIMIT: u64 = 64 * 1024;
const BODY_LIMIT: u64 = 64 * 1024 * 1024;
const CHUNK_SIZE: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Server {
    Socket(PathBuf),
    Network { host: String, port: u16 },
}

#[derive(Debug, thiserror::Error)]
pub(super) enum TransportError {
    #[error("not reachable")]
    Unreachable,
    #[error("no answer")]
    NoAnswer,
    #[error("sign in required")]
    SignInRequired,
    #[error("the print service answered with the code {0}")]
    Refused(u16),
    #[error("unreadable answer")]
    Unreadable,
    #[error(transparent)]
    Broken(io::Error),
    #[error(transparent)]
    Cancelled(#[from] Cancelled),
}

pub(super) struct Exchange<'a> {
    stream: Patient<'a>,
}

pub(super) struct Upload<'a> {
    exchange: Exchange<'a>,
    chunk: Vec<u8>,
}

struct Patient<'a> {
    stream: Stream,
    control: &'a Control,
    patience: Duration,
}

enum Stream {
    Socket(UnixStream),
    Network(TcpStream),
}

impl Server {
    pub fn connect<'a>(
        &self,
        control: &'a Control,
        patience: Duration,
    ) -> Result<Exchange<'a>, TransportError> {
        let stream = match self {
            Self::Socket(path) => UnixStream::connect(path).map(Stream::Socket),
            Self::Network { host, port } => connect_to_host(host, *port).map(Stream::Network),
        }
        .map_err(|_| TransportError::Unreachable)?;
        stream.set_pulse().map_err(TransportError::Broken)?;
        Ok(Exchange {
            stream: Patient {
                stream,
                control,
                patience,
            },
        })
    }

    fn host_header(&self) -> String {
        match self {
            Self::Socket(_) => "localhost".to_owned(),
            Self::Network { host, port } if host.contains(':') => format!("[{host}]:{port}"),
            Self::Network { host, port } => format!("{host}:{port}"),
        }
    }

    fn head(&self, path: &str, user: &str, length: &str) -> String {
        let identity = match self {
            Self::Socket(_) if is_header_safe(user) => {
                format!("Authorization: PeerCred {user}\r\n")
            }
            _ => String::new(),
        };
        format!(
            "POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/ipp\r\n\
             {identity}{length}\r\nConnection: close\r\n\r\n",
            self.host_header()
        )
    }
}

fn is_header_safe(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(char::is_control)
}

fn connect_to_host(host: &str, port: u16) -> io::Result<TcpStream> {
    let mut failure = io::Error::from(ErrorKind::NotFound);
    for address in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, CONNECTING_TIME) {
            Ok(stream) => return Ok(stream),
            Err(error) => failure = error,
        }
    }
    Err(failure)
}

impl<'a> Exchange<'a> {
    pub fn ask(
        mut self,
        server: &Server,
        path: &str,
        user: &str,
        request: &[u8],
    ) -> Result<Response, TransportError> {
        let length = format!("Content-Length: {}", request.len());
        let head = server.head(path, user, &length);
        let sent = self
            .stream
            .write_all(head.as_bytes())
            .and_then(|()| self.stream.write_all(request));
        self.answer(sent)
    }

    pub fn upload(
        mut self,
        server: &Server,
        path: &str,
        user: &str,
        request: &[u8],
    ) -> Result<Upload<'a>, TransportError> {
        let head = server.head(path, user, "Transfer-Encoding: chunked");
        self.stream
            .write_all(head.as_bytes())
            .map_err(|error| describe(error, self.stream.control))?;
        let mut upload = Upload {
            exchange: self,
            chunk: Vec::with_capacity(CHUNK_SIZE + 16),
        };
        upload
            .write_all(request)
            .map_err(|error| describe(error, upload.exchange.stream.control))?;
        Ok(upload)
    }

    fn answer(self, sent: io::Result<()>) -> Result<Response, TransportError> {
        let control = self.stream.control;
        control.check()?;
        let answer = read_answer(BufReader::new(self.stream), control);
        match (sent, answer) {
            (_, Ok(answer)) => Ok(answer),
            (_, Err(TransportError::Cancelled(cancelled))) => Err(cancelled.into()),
            (Err(error), Err(TransportError::Broken(_) | TransportError::Unreadable)) => {
                Err(describe(error, control))
            }
            (_, Err(error)) => Err(error),
        }
    }
}

impl Upload<'_> {
    pub fn finish(mut self) -> Result<Response, TransportError> {
        let sent = self
            .send_chunk()
            .and_then(|()| self.exchange.stream.write_all(b"0\r\n\r\n"));
        self.exchange.answer(sent)
    }

    pub fn give_up(self, error: io::Error) -> TransportError {
        match self.exchange.answer(Err(error)) {
            Ok(answer) if answer.is_success() => TransportError::Unreadable,
            Ok(answer) => TransportError::Refused(answer.status),
            Err(error) => error,
        }
    }

    fn send_chunk(&mut self) -> io::Result<()> {
        if self.chunk.is_empty() {
            return Ok(());
        }
        let size = format!("{:x}\r\n", self.chunk.len());
        self.exchange.stream.write_all(size.as_bytes())?;
        self.chunk.extend_from_slice(b"\r\n");
        self.exchange.stream.write_all(&self.chunk)?;
        self.chunk.clear();
        Ok(())
    }
}

impl Write for Upload<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.chunk.len() >= CHUNK_SIZE {
            self.send_chunk()?;
        }
        let taken = bytes.len().min(CHUNK_SIZE - self.chunk.len());
        self.chunk.extend_from_slice(&bytes[..taken]);
        Ok(taken)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stream {
    fn set_pulse(&self) -> io::Result<()> {
        match self {
            Self::Socket(stream) => {
                stream.set_read_timeout(Some(PULSE))?;
                stream.set_write_timeout(Some(PULSE))
            }
            Self::Network(stream) => {
                stream.set_nodelay(true)?;
                stream.set_read_timeout(Some(PULSE))?;
                stream.set_write_timeout(Some(PULSE))
            }
        }
    }
}

impl Patient<'_> {
    fn insist(
        &mut self,
        mut attempt: impl FnMut(&mut Stream) -> io::Result<usize>,
    ) -> io::Result<usize> {
        let deadline = Instant::now() + self.patience;
        loop {
            if self.control.is_cancelled() {
                return Err(io::Error::other(Cancelled));
            }
            match attempt(&mut self.stream) {
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                    ) =>
                {
                    if Instant::now() >= deadline {
                        return Err(ErrorKind::TimedOut.into());
                    }
                }
                result => return result,
            }
        }
    }
}

impl Read for Patient<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.insist(|stream| match stream {
            Stream::Socket(stream) => stream.read(buffer),
            Stream::Network(stream) => stream.read(buffer),
        })
    }
}

impl Write for Patient<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.insist(|stream| match stream {
            Stream::Socket(stream) => stream.write(bytes),
            Stream::Network(stream) => stream.write(bytes),
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn describe(error: io::Error, control: &Control) -> TransportError {
    if control.is_cancelled() {
        TransportError::Cancelled(Cancelled)
    } else if error.kind() == ErrorKind::TimedOut {
        TransportError::NoAnswer
    } else {
        TransportError::Broken(error)
    }
}

fn read_answer(
    mut input: BufReader<Patient<'_>>,
    control: &Control,
) -> Result<Response, TransportError> {
    let describe = |error| describe(error, control);
    loop {
        let head = Head::read(&mut input).map_err(describe)?;
        let head = head.ok_or(TransportError::Unreadable)?;
        match head.status {
            100..=199 => continue,
            200 => {
                let body = head.read_body(&mut input).map_err(describe)?;
                let body = body.ok_or(TransportError::Unreadable)?;
                return Response::read(&body).map_err(|_| TransportError::Unreadable);
            }
            401 | 403 => return Err(TransportError::SignInRequired),
            status => return Err(TransportError::Refused(status)),
        }
    }
}

struct Head {
    status: u16,
    length: Option<u64>,
    chunked: bool,
}

impl Head {
    fn read(input: &mut impl BufRead) -> io::Result<Option<Self>> {
        let mut lines = input.take(HEAD_LIMIT);
        let mut line = String::new();
        lines.read_line(&mut line)?;
        let mut words = line.split_ascii_whitespace();
        let is_http = words.next().is_some_and(|word| word.starts_with("HTTP/"));
        let status = words.next().and_then(|word| word.parse().ok());
        let Some(status) = status.filter(|_| is_http) else {
            return Ok(None);
        };
        let mut head = Self {
            status,
            length: None,
            chunked: false,
        };
        loop {
            line.clear();
            if lines.read_line(&mut line)? == 0 {
                return Ok(None);
            }
            let header = line.trim_end();
            if header.is_empty() {
                return Ok(Some(head));
            }
            let Some((name, value)) = header.split_once(':') else {
                continue;
            };
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                head.length = value.parse().ok();
            } else if name.eq_ignore_ascii_case("transfer-encoding") {
                head.chunked = value.to_ascii_lowercase().contains("chunked");
            }
        }
    }

    fn read_body(&self, input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
        let mut body = Vec::new();
        if self.chunked {
            loop {
                let mut line = String::new();
                input.take(HEAD_LIMIT).read_line(&mut line)?;
                let digits = line.trim().split(';').next().unwrap_or_default();
                let Ok(size) = u64::from_str_radix(digits.trim(), 16) else {
                    return Ok(None);
                };
                if size == 0 {
                    return Ok(Some(body));
                }
                if size > BODY_LIMIT - body.len() as u64 {
                    return Ok(None);
                }
                if input.take(size).read_to_end(&mut body)? as u64 != size {
                    return Ok(None);
                }
                line.clear();
                input.take(HEAD_LIMIT).read_line(&mut line)?;
            }
        }
        let expected = self.length.unwrap_or(BODY_LIMIT);
        if expected > BODY_LIMIT {
            return Ok(None);
        }
        input.take(expected).read_to_end(&mut body)?;
        let is_complete = self.length.is_none_or(|length| length == body.len() as u64);
        Ok(is_complete.then_some(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_of(answer: &[u8]) -> Option<Vec<u8>> {
        let mut input = BufReader::new(answer);
        let head = Head::read(&mut input).unwrap()?;
        head.read_body(&mut input).unwrap()
    }

    #[test]
    fn reads_every_way_an_answer_can_be_framed() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhellorest";
        assert_eq!(body_of(plain).unwrap(), b"hello");
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: Chunked\r\n\r\n3\r\nhel\r\n2;x=y\r\nlo\r\n0\r\n\r\n";
        assert_eq!(body_of(chunked).unwrap(), b"hello");
        let until_the_end = b"HTTP/1.0 200 OK\r\n\r\nhello";
        assert_eq!(body_of(until_the_end).unwrap(), b"hello");
    }

    #[test]
    fn refuses_answers_that_lie_about_their_length() {
        for answer in [
            &b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nhello"[..],
            b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\nhello",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nffffffffffffffff\r\nhel",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel",
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\nxyz\r\nhel",
            b"HTTP/1.1 200 OK\r\nContent-Length: 5",
            b"SSH-2.0-OpenSSH\r\n\r\n",
            b"",
        ] {
            assert_eq!(body_of(answer), None);
        }
    }

    #[test]
    fn a_silent_or_missing_service_is_reported() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("cups.sock");
        let server = Server::Socket(path.clone());
        let control = Control::default();
        let connect = || server.connect(&control, Duration::from_millis(300));
        assert!(matches!(connect(), Err(TransportError::Unreachable)));
        let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let answer = connect().unwrap().ask(&server, "/", "someone", b"");
        assert!(
            matches!(answer, Err(TransportError::NoAnswer)),
            "{answer:?}"
        );
    }

    #[test]
    fn waiting_can_be_cancelled() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("cups.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let server = Server::Socket(path);
        let control = Control::default();
        let other = control.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            other.cancel();
        });
        let start = Instant::now();
        let exchange = server.connect(&control, Duration::from_secs(60)).unwrap();
        let mut upload = exchange.upload(&server, "/", "someone", b"").unwrap();
        let sent = upload.write_all(&vec![7; 50_000_000]);
        assert!(sent.is_err());
        let error = upload.give_up(sent.unwrap_err());
        assert!(matches!(error, TransportError::Cancelled(_)), "{error:?}");
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
