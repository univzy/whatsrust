use std::{
    io::{self, IsTerminal, Write},
    net::IpAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use qrcode::{QrCode, render::unicode::Dense1x2};
use serde::Serialize;
use serde_json::json;
use tokio::{net::TcpListener, signal, sync::broadcast::error::RecvError};
use tokio_util::sync::CancellationToken;
use whatsrust::{Client, PairingEvent, Session, SessionEnd, TextMessage, parse_recipient};

mod ping;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// SQLite session file
    #[arg(
        long,
        global = true,
        env = "WHATSRUST_DB",
        default_value = ".whatsrust/session.db"
    )]
    db: PathBuf,
    /// Request a pairing code for this international phone number
    #[arg(long, global = true)]
    pair_phone: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Link a device and reply to ping in your WhatsApp self-chat
    Ping,
    /// Link a device and print incoming message events as JSON lines
    Listen,
    /// Run the local HTTP API and display pairing prompts
    Serve(ServeArgs),
    /// Open the session, send one text message, and print its ID as JSON
    Send {
        #[arg(long)]
        to: String,
        #[arg(long)]
        text: String,
    },
    /// Validate and normalize a recipient without connecting
    Jid { recipient: String },
}

#[derive(Args)]
struct ServeArgs {
    /// IP address to bind the HTTP API
    #[arg(long, default_value = "127.0.0.1")]
    bind: IpAddr,
    #[arg(long, default_value_t = 8765)]
    port: u16,
}

impl ServeArgs {
    async fn bind_listener(&self) -> Result<TcpListener> {
        TcpListener::bind((self.bind, self.port))
            .await
            .context("bind HTTP API")
    }
}

pub async fn run() -> Result<()> {
    let Cli {
        db,
        pair_phone,
        command,
    } = Cli::parse();
    let pair_phone = pair_phone.as_deref();
    match command {
        Command::Ping => run_session(&db, pair_phone, ping::run).await,
        Command::Listen => run_session(&db, pair_phone, listen).await,
        Command::Serve(args) => {
            let token = crate::api::token_from_env()?;
            let listener = args.bind_listener().await?;
            let address = listener.local_addr()?;
            run_session(&db, pair_phone, move |client, stop| async move {
                eprintln!("HTTP API listening at http://{address}");
                crate::api::serve(listener, client, token, stop)
                    .await
                    .context("serve HTTP API")
            })
            .await
        }
        Command::Send { to, text } => {
            let message = TextMessage { to, text };
            message.validate()?;
            run_session(&db, pair_phone, move |client, stop| async move {
                tokio::select! {
                    _ = stop.cancelled() => bail!("send interrupted"),
                    result = async {
                        client.raw().wait_for_connected(Duration::from_secs(90)).await
                            .context("WhatsApp did not finish connecting within 90 seconds")?;
                        let receipt = client.send_text(message).await?;
                        write_json(&receipt)
                    } => result,
                }
            })
            .await
        }
        Command::Jid { recipient } => {
            println!("{}", parse_recipient(&recipient)?);
            Ok(())
        }
    }
}

async fn run_session<F, Fut>(db: &Path, pair_phone: Option<&str>, action: F) -> Result<()>
where
    F: FnOnce(Client, CancellationToken) -> Fut,
    Fut: Future<Output = Result<()>>,
{
    let session = Session::open(db, pair_phone, show_pairing).await?;
    let client = session.client();
    let stop = CancellationToken::new();
    let disconnect = CancellationToken::new();

    let app = async {
        let result = action(client, stop.clone()).await;
        disconnect.cancel();
        stop.cancel();
        result
    };
    let whatsapp = async {
        let reason = session.run_until(disconnect.cancelled()).await;
        stop.cancel();
        reason
    };
    let signal = async {
        tokio::select! {
            _ = stop.cancelled() => Ok(()),
            result = shutdown_signal() => {
                stop.cancel();
                result
            }
        }
    };
    let (app, end, signal) = tokio::join!(app, whatsapp, signal);
    if end == SessionEnd::ConnectionEnded {
        bail!("WhatsApp stopped the session. Check Linked devices on your phone.");
    }
    app?;
    signal.context("listen for shutdown signal")
}

#[cfg(unix)]
async fn shutdown_signal() -> io::Result<()> {
    let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())?;
    tokio::select! {
        result = signal::ctrl_c() => result,
        _ = terminate.recv() => Ok(()),
    }
}

#[cfg(not(unix))]
async fn shutdown_signal() -> io::Result<()> {
    signal::ctrl_c().await
}

async fn listen(client: Client, stop: CancellationToken) -> Result<()> {
    let mut messages = client.subscribe();
    loop {
        let event = tokio::select! {
            _ = stop.cancelled() => return Ok(()),
            event = messages.recv() => event,
        };
        match event {
            Ok(message) => write_json(&json!({ "event": "message", "data": message.as_ref() }))?,
            Err(RecvError::Lagged(missed)) => {
                write_json(&json!({ "event": "gap", "data": { "missed": missed } }))?
            }
            Err(RecvError::Closed) => return Ok(()),
        }
    }
}

fn write_json(value: &impl Serialize) -> Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{}", serde_json::to_string(value)?)?;
    stdout.flush()?;
    Ok(())
}

fn show_pairing(event: PairingEvent) {
    let stderr = io::stderr();
    let terminal = stderr.is_terminal();
    let mut output = stderr.lock();
    let _ = match event {
        PairingEvent::CodeFailed => writeln!(
            output,
            "Pairing code request failed. You can scan the QR instead."
        ),
        PairingEvent::Qr { .. } | PairingEvent::Code { .. } if !terminal => {
            writeln!(
                output,
                "Pairing requires an interactive terminal. Reopen this session with stderr attached to a terminal."
            )
        }
        PairingEvent::Code { code, expires_in } => writeln!(
            output,
            "Enter {code} in Linked devices (expires in {} seconds).",
            expires_in.as_secs()
        ),
        PairingEvent::Qr {
            payload,
            expires_in,
        } => match QrCode::new(payload) {
            Ok(code) => {
                let qr = code.render::<Dense1x2>().build();
                writeln!(
                    output,
                    "Scan in Linked devices (expires in {} seconds).\n\x1b[30;107m{qr}\x1b[0m",
                    expires_in.as_secs()
                )
            }
            Err(_) => writeln!(output, "Could not render the pairing QR. Try --pair-phone."),
        },
    };
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    #[tokio::test]
    async fn serve_binds_to_loopback_by_default_and_to_an_explicit_wildcard() {
        let cases: &[(&[&str], Ipv4Addr)] = &[
            (&["whatsrust", "serve"], Ipv4Addr::LOCALHOST),
            (
                &["whatsrust", "serve", "--bind", "0.0.0.0"],
                Ipv4Addr::UNSPECIFIED,
            ),
        ];

        for &(argv, expected_ip) in cases {
            let Command::Serve(mut args) = Cli::try_parse_from(argv).unwrap().command else {
                panic!("expected serve");
            };
            assert_eq!(args.port, 8765);
            args.port = 0;

            let listener = args.bind_listener().await.unwrap();
            let address = listener.local_addr().unwrap();
            assert_eq!(address.ip(), IpAddr::V4(expected_ip));
            assert_ne!(address.port(), 0);
        }
    }
}
