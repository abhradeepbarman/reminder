//! Test helpers: an in-process fake SMTP server.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Accept every message.
    Accept,
    /// Advertise AUTH and accept messages.
    AcceptWithAuth,
    /// Reject the recipient with a permanent 550 error.
    RejectRecipient,
}

pub struct FakeSmtp {
    pub port: u16,
    /// Every line the client sent (commands and message data).
    pub transcript: Arc<Mutex<Vec<String>>>,
    handle: Option<JoinHandle<()>>,
}

impl FakeSmtp {
    /// Serves `connections` SMTP sessions, then stops.
    pub fn start(mode: Mode, connections: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let transcript = Arc::new(Mutex::new(Vec::new()));
        let log = transcript.clone();
        let handle = std::thread::spawn(move || {
            for _ in 0..connections {
                let Ok((stream, _)) = listener.accept() else { return };
                serve(stream, mode, &log);
            }
        });
        Self { port, transcript, handle: Some(handle) }
    }

    /// Waits for the server to finish and returns the transcript.
    pub fn finish(mut self) -> String {
        if let Some(h) = self.handle.take() {
            h.join().unwrap();
        }
        self.transcript.lock().unwrap().join("")
    }
}

fn serve(stream: std::net::TcpStream, mode: Mode, log: &Mutex<Vec<String>>) {
    let mut out = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);
    let _ = out.write_all(b"220 fake ESMTP\r\n");
    let mut in_data = false;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        log.lock().unwrap().push(line.clone());
        if in_data {
            if line == ".\r\n" {
                in_data = false;
                let _ = out.write_all(b"250 queued\r\n");
            }
            continue;
        }
        let cmd = line.to_ascii_uppercase();
        let reply: &[u8] = if cmd.starts_with("EHLO") {
            if mode == Mode::AcceptWithAuth {
                b"250-fake\r\n250-AUTH PLAIN LOGIN\r\n250 8BITMIME\r\n"
            } else {
                b"250-fake\r\n250 8BITMIME\r\n"
            }
        } else if cmd.starts_with("AUTH") {
            b"235 authenticated\r\n"
        } else if cmd.starts_with("RCPT") && mode == Mode::RejectRecipient {
            b"550 no such user\r\n"
        } else if cmd.starts_with("DATA") {
            in_data = true;
            b"354 go ahead\r\n"
        } else if cmd.starts_with("QUIT") {
            let _ = out.write_all(b"221 bye\r\n");
            return;
        } else {
            b"250 ok\r\n"
        };
        let _ = out.write_all(reply);
    }
}
