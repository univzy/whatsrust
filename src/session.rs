use std::{
    ffi::OsString,
    fs::{self, DirBuilder, File, OpenOptions},
    future::Future,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use tokio::sync::broadcast;
use whatsrust_engine::{
    bot::Bot, http::UreqHttpClient, pair_code::PairCodeOptions, store::SqliteStore,
};

use crate::{Client, MessageEvent, address::phone_digits, client::ClientInner};

const MESSAGE_BUFFER: usize = 256;

/// Short-lived linked-device credentials. Display them only to the person pairing.
pub enum PairingEvent {
    Qr {
        payload: String,
        expires_in: Duration,
    },
    Code {
        code: String,
        expires_in: Duration,
    },
    CodeFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    Stopped,
    ConnectionEnded,
}

pub struct Session {
    bot: Bot,
    client: Client,
}

impl Session {
    /// Opens a WhatsRust SQLite file and acquires its process lock. The connection
    /// starts when [`Self::run_until`] is polled. Keep the pairing callback short.
    pub async fn open(
        path: impl AsRef<Path>,
        pair_phone: Option<&str>,
        on_pairing: impl Fn(PairingEvent) + Send + Sync + 'static,
    ) -> Result<Self> {
        let pair_phone = pair_phone
            .map(|phone| {
                phone_digits(phone.trim()).context("pairing requires an international phone number")
            })
            .transpose()?;
        let (path, lock) = lock_database(path.as_ref())?;
        let path = path.to_str().context("SQLite path must be UTF-8")?;
        let backend = SqliteStore::new(path)
            .await
            .context("open SQLite session")?;

        let (messages, _) = broadcast::channel(MESSAGE_BUFFER);
        let publish = messages.clone();
        let on_pairing = Arc::new(on_pairing);
        let qr = on_pairing.clone();
        let http = UreqHttpClient::new();
        let mut builder = Bot::builder()
            .with_backend(backend)
            .with_http_client(http.clone())
            .on_message(move |ctx| {
                let _ = publish.send(Arc::new(MessageEvent::from_context(ctx)));
                std::future::ready(())
            })
            .on_qr_code(move |payload, expires_in| {
                qr(PairingEvent::Qr {
                    payload,
                    expires_in,
                });
                std::future::ready(())
            });
        if let Some(phone_number) = pair_phone {
            let code_handler = on_pairing.clone();
            builder = builder
                .with_pair_code(PairCodeOptions {
                    phone_number: phone_number.to_owned(),
                    ..Default::default()
                })
                .on_pair_code(move |code, expires_in| {
                    code_handler(PairingEvent::Code { code, expires_in });
                    std::future::ready(())
                })
                .on_pair_code_error(move |_, _| {
                    on_pairing(PairingEvent::CodeFailed);
                    std::future::ready(())
                });
        }

        let bot = builder.build().await.context("prepare WhatsApp client")?;
        let client = Client {
            inner: Arc::new(ClientInner {
                raw: bot.client(),
                http,
                messages,
                _session_lock: lock,
            }),
        };
        Ok(Self { bot, client })
    }

    pub fn client(&self) -> Client {
        self.client.clone()
    }

    /// Runs the connection until the engine exits or `stop` asks for a graceful shutdown.
    pub async fn run_until(self, stop: impl Future<Output = ()>) -> SessionEnd {
        let Self {
            bot,
            client: _client,
        } = self;
        let mut running = bot.spawn();
        tokio::select! {
            _ = &mut running => SessionEnd::ConnectionEnded,
            _ = stop => {
                running.shutdown().await;
                SessionEnd::Stopped
            }
        }
    }
}

fn lock_database(path: &Path) -> Result<(PathBuf, File)> {
    ensure!(path.file_name().is_some(), "session path must name a file");
    if let Some(parent) = path.parent().filter(|path| !path.as_os_str().is_empty()) {
        let mut dirs = DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dirs.mode(0o700);
        }
        dirs.recursive(true)
            .create(parent)
            .context("create session directory")?;
    }

    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let database = options.open(path).context("open session database file")?;
    ensure!(
        database.metadata()?.is_file(),
        "session path must be a regular file"
    );
    let path = fs::canonicalize(path).context("resolve session database path")?;
    let mut lock_path = OsString::from(path.as_os_str());
    lock_path.push(".whatsrust-lock");
    let lock = options.open(lock_path).context("open session lock file")?;
    lock.try_lock()
        .context("lock session (another WhatsRust instance may be using it)")?;
    Ok((path, lock))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn sqlite_session_locks_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("test session.db");
        let session = Session::open(&path, None, |_| {}).await.unwrap();
        let client = session.client();
        assert!(!client.status().await.ready);
        let end = tokio::time::timeout(
            Duration::from_secs(5),
            session.run_until(std::future::ready(())),
        )
        .await
        .unwrap();
        assert_eq!(end, SessionEnd::Stopped);

        let error = Session::open(&path, None, |_| {}).await.err().unwrap();
        assert!(error.to_string().starts_with("lock session"));
        drop(client);

        assert!(Session::open(&path, None, |_| {}).await.is_ok());
    }
}
