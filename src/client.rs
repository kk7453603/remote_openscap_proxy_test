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

/// A SOCKS5 client that has completed handshake and needs a yamux stream (vestige).
struct SocksClient {
    stream: TcpStream,
    host: String,
    port: u16,
}

pub async fn run(listen_addr: &str, peer_key_str: &str, socks_bind: &str) -> Result<()> {
    let local_private = crypto::load_private_key()?;
    let remote_public = crypto::load_key(peer_key_str)?;

    let listener = TcpListener::bind(listen_addr).await?;
    info!("Waiting for server connection on {listen_addr}");
    let (stream, addr) = listener.accept().await?;
    info!("Server connected from {addr}, starting Noise handshake");

    let handshake = crypto::build_initiator(&local_private, &remote_public)?;
    let noise_tunnel = tunnel::handshake_initiator(stream, handshake).await?;
    info!("Noise handshake completed");

    let connection = mux::client_connection(noise_tunnel);

    // Vestige: SOCKS5 channel for legacy outbound proxy mode
    let (tx, rx) = mpsc::channel::<SocksClient>(64);

    tokio::spawn(connection_driver(connection, rx));

    // Vestige: SOCKS5 listener (kept for potential future use)
    let socks_listener = TcpListener::bind(socks_bind).await?;
    info!("SOCKS5 proxy listening on {socks_bind} (vestige)");

    loop {
        let (mut socks_stream, addr) = socks_listener.accept().await?;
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
            // Accept inbound yamux streams from server (main functionality)
            inbound = futures::future::poll_fn(|cx| connection.poll_next_inbound(cx)) => {
                match inbound {
                    Some(Ok(stream)) => {
                        tokio::spawn(async move {
                            if let Err(e) = handle_inbound_stream(stream).await {
                                warn!("Inbound stream error: {e}");
                            }
                        });
                    }
                    Some(Err(e)) => {
                        error!("Yamux connection error: {e}");
                        break;
                    }
                    None => {
                        info!("Yamux connection closed by server");
                        break;
                    }
                }
            }
            // Vestige: process SOCKS5 client requests via outbound streams
            client = rx.recv() => {
                let Some(client) = client else {
                    info!("All SOCKS5 listeners dropped, shutting down");
                    break;
                };

                match futures::future::poll_fn(|cx| connection.poll_new_outbound(cx)).await {
                    Ok(yamux_stream) => {
                        tokio::spawn(relay_outbound(client, yamux_stream));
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

/// Handle an inbound yamux stream from the server: read target header, connect, relay.
async fn handle_inbound_stream(mut stream: YamuxStream) -> Result<()> {
    let mut addr_len_buf = [0u8; 2];
    stream.read_exact(&mut addr_len_buf).await?;
    let addr_len = u16::from_be_bytes(addr_len_buf) as usize;

    let mut addr_buf = vec![0u8; addr_len];
    stream.read_exact(&mut addr_buf).await?;
    let target_addr =
        String::from_utf8(addr_buf).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let mut port_buf = [0u8; 2];
    stream.read_exact(&mut port_buf).await?;
    let target_port = u16::from_be_bytes(port_buf);

    let target = format!("{target_addr}:{target_port}");
    info!("Connecting to {target}");

    let tcp_stream = match TcpStream::connect(&target).await {
        Ok(s) => {
            stream.write_all(&[0u8]).await?;
            stream.flush().await?;
            s
        }
        Err(e) => {
            warn!("Failed to connect to {target}: {e}");
            stream.write_all(&[1u8]).await?;
            stream.flush().await?;
            stream.close().await?;
            return Ok(());
        }
    };

    let (mut yamux_read, mut yamux_write) = AsyncReadExt::split(&mut stream);
    let (mut tcp_read, mut tcp_write) = tokio::io::split(tcp_stream);

    let client_to_target = async {
        let mut buf = vec![0u8; 8192];
        loop {
            let n = futures::io::AsyncReadExt::read(&mut yamux_read, &mut buf).await?;
            if n == 0 {
                break;
            }
            tcp_write.write_all(&buf[..n]).await?;
            tcp_write.flush().await?;
        }
        tcp_write.shutdown().await?;
        Ok::<_, std::io::Error>(())
    };

    let target_to_client = async {
        let mut buf = vec![0u8; 8192];
        loop {
            let n = TokioReadExt::read(&mut tcp_read, &mut buf).await?;
            if n == 0 {
                break;
            }
            futures::io::AsyncWriteExt::write_all(&mut yamux_write, &buf[..n]).await?;
            futures::io::AsyncWriteExt::flush(&mut yamux_write).await?;
        }
        futures::io::AsyncWriteExt::close(&mut yamux_write).await?;
        Ok::<_, std::io::Error>(())
    };

    let _ = tokio::join!(client_to_target, target_to_client);

    info!("Stream to {target} closed");
    Ok(())
}

/// Vestige: relay for outbound SOCKS5 proxy mode.
async fn relay_outbound(client: SocksClient, mut yamux_stream: YamuxStream) {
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
        warn!("Server rejected connection to {target}: status={}", status[0]);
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
