use crate::crypto;
use crate::error::Result;
use crate::mux;
use crate::socks5;
use crate::tunnel::{self, NoiseTunnel};
use futures::io::{AsyncReadExt, AsyncWriteExt};
use tokio::io::{AsyncReadExt as TokioReadExt, AsyncWriteExt as TokioWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tracing::{error, info, warn};
use yamux::{Connection, Stream as YamuxStream};

struct SocksClient {
    stream: TcpStream,
    host: String,
    port: u16,
}

pub async fn run(client_addr: &str, peer_key_str: &str, socks_bind: &str) -> Result<()> {
    let local_private = crypto::load_private_key()?;
    let remote_public = crypto::load_key(peer_key_str)?;

    loop {
        info!("Connecting to client at {client_addr}");
        match TcpStream::connect(client_addr).await {
            Ok(stream) => {
                info!("TCP connected to {client_addr}, starting Noise handshake");
                if let Err(e) = handle_tunnel(stream, &local_private, &remote_public, socks_bind).await {
                    error!("Tunnel failed: {e}");
                }
            }
            Err(e) => {
                error!("Failed to connect to {client_addr}: {e}");
            }
        }
        info!("Reconnecting in 3 seconds...");
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

async fn handle_tunnel(
    stream: TcpStream,
    local_private: &[u8],
    remote_public: &[u8],
    socks_bind: &str,
) -> Result<()> {
    let handshake = crypto::build_responder(local_private, remote_public)?;
    let noise_tunnel = tunnel::handshake_responder(stream, handshake).await?;
    info!("Noise handshake completed");

    let connection = mux::server_connection(noise_tunnel);

    let (tx, rx) = mpsc::channel::<SocksClient>(64);

    tokio::spawn(connection_driver(connection, rx));

    let listener = TcpListener::bind(socks_bind).await?;
    info!("SOCKS5 proxy listening on {socks_bind}");

    loop {
        let (mut socks_stream, addr) = listener.accept().await?;
        let tx = tx.clone();

        tokio::spawn(async move {
            match socks5::handshake(&mut socks_stream).await {
                Ok(request) => {
                    let client = SocksClient {
                        stream: socks_stream,
                        host: request.host,
                        port: request.port,
                    };
                    if tx.send(client).await.is_err() {
                        error!("Connection driver shut down");
                    }
                }
                Err(e) => {
                    warn!("SOCKS5 handshake from {addr} failed: {e}");
                }
            }
        });
    }
}

async fn connection_driver(
    mut connection: Connection<NoiseTunnel>,
    mut rx: mpsc::Receiver<SocksClient>,
) {
    loop {
        tokio::select! {
            inbound = futures::future::poll_fn(|cx| connection.poll_next_inbound(cx)) => {
                match inbound {
                    Some(Ok(_)) => warn!("Unexpected inbound stream from client"),
                    Some(Err(e)) => {
                        error!("Yamux connection error: {e}");
                        break;
                    }
                    None => {
                        info!("Yamux connection closed by client");
                        break;
                    }
                }
            }
            client = rx.recv() => {
                let Some(client) = client else {
                    info!("All SOCKS5 listeners dropped, shutting down");
                    break;
                };

                match futures::future::poll_fn(|cx| connection.poll_new_outbound(cx)).await {
                    Ok(yamux_stream) => {
                        tokio::spawn(relay(client, yamux_stream));
                    }
                    Err(e) => {
                        error!("Failed to open yamux stream: {e}");
                        let mut s = client.stream;
                        let _ = socks5::send_failure(&mut s).await;
                        break;
                    }
                }
            }
        }
    }
}

async fn relay(client: SocksClient, mut yamux_stream: YamuxStream) {
    let SocksClient {
        mut stream,
        host,
        port,
    } = client;

    let target = format!("{host}:{port}");

    let addr_bytes = host.as_bytes();
    let addr_len = addr_bytes.len() as u16;
    if let Err(e) = async {
        yamux_stream.write_all(&addr_len.to_be_bytes()).await?;
        yamux_stream.write_all(addr_bytes).await?;
        yamux_stream.write_all(&port.to_be_bytes()).await?;
        yamux_stream.flush().await?;
        Ok::<_, std::io::Error>(())
    }
    .await
    {
        warn!("Failed to send target header for {target}: {e}");
        let _ = socks5::send_failure(&mut stream).await;
        return;
    }

    let mut status = [0u8; 1];
    if let Err(e) = yamux_stream.read_exact(&mut status).await {
        warn!("Failed to read status for {target}: {e}");
        let _ = socks5::send_failure(&mut stream).await;
        return;
    }

    if status[0] != 0 {
        warn!("Client rejected connection to {target}: status={}", status[0]);
        let _ = socks5::send_failure(&mut stream).await;
        return;
    }

    if let Err(e) = socks5::send_success(&mut stream).await {
        warn!("Failed to send SOCKS5 success for {target}: {e}");
        return;
    }

    info!("Relaying traffic to {target}");

    let (mut yamux_read, mut yamux_write) = AsyncReadExt::split(&mut yamux_stream);
    let (mut tcp_read, mut tcp_write) = tokio::io::split(stream);

    let socks_to_tunnel = async {
        let mut buf = vec![0u8; 8192];
        loop {
            let n = TokioReadExt::read(&mut tcp_read, &mut buf).await?;
            if n == 0 {
                break;
            }
            yamux_write.write_all(&buf[..n]).await?;
            yamux_write.flush().await?;
        }
        yamux_write.close().await?;
        Ok::<_, std::io::Error>(())
    };

    let tunnel_to_socks = async {
        let mut buf = vec![0u8; 8192];
        loop {
            let n = yamux_read.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            TokioWriteExt::write_all(&mut tcp_write, &buf[..n]).await?;
            TokioWriteExt::flush(&mut tcp_write).await?;
        }
        TokioWriteExt::shutdown(&mut tcp_write).await?;
        Ok::<_, std::io::Error>(())
    };

    let (r1, r2) = tokio::join!(socks_to_tunnel, tunnel_to_socks);
    if let Err(e) = r1 {
        warn!("socks→tunnel copy error for {target}: {e}");
    }
    if let Err(e) = r2 {
        warn!("tunnel→socks copy error for {target}: {e}");
    }

    info!("Relay to {target} closed");
}
