use std::io;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tracing::debug;

const SOCKS5_VERSION: u8 = 0x05;
const CMD_CONNECT: u8 = 0x01;
const ATYP_IPV4: u8 = 0x01;
const ATYP_DOMAIN: u8 = 0x03;
const ATYP_IPV6: u8 = 0x04;
const REP_SUCCESS: u8 = 0x00;
const REP_GENERAL_FAILURE: u8 = 0x01;
const REP_COMMAND_NOT_SUPPORTED: u8 = 0x07;

/// Target address parsed from SOCKS5 CONNECT request.
pub struct ConnectRequest {
    pub host: String,
    pub port: u16,
}

/// Handle SOCKS5 handshake on an incoming TCP stream.
/// Returns the parsed CONNECT target, leaving the stream ready for data relay.
pub async fn handshake(stream: &mut TcpStream) -> io::Result<ConnectRequest> {
    // --- Auth negotiation ---
    let version = stream.read_u8().await?;
    if version != SOCKS5_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported SOCKS version: {version}"),
        ));
    }

    let nmethods = stream.read_u8().await? as usize;
    let mut methods = vec![0u8; nmethods];
    stream.read_exact(&mut methods).await?;

    // We only support NO AUTH (0x00)
    if !methods.contains(&0x00) {
        stream.write_all(&[SOCKS5_VERSION, 0xFF]).await?; // no acceptable methods
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "no acceptable auth method",
        ));
    }

    stream.write_all(&[SOCKS5_VERSION, 0x00]).await?; // no auth
    stream.flush().await?;

    // --- Request ---
    let ver = stream.read_u8().await?;
    let cmd = stream.read_u8().await?;
    let _rsv = stream.read_u8().await?;
    let atyp = stream.read_u8().await?;

    if ver != SOCKS5_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid version in request",
        ));
    }

    if cmd != CMD_CONNECT {
        send_reply(stream, REP_COMMAND_NOT_SUPPORTED).await?;
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "only CONNECT supported",
        ));
    }

    let host = match atyp {
        ATYP_IPV4 => {
            let mut buf = [0u8; 4];
            stream.read_exact(&mut buf).await?;
            format!("{}.{}.{}.{}", buf[0], buf[1], buf[2], buf[3])
        }
        ATYP_DOMAIN => {
            let len = stream.read_u8().await? as usize;
            let mut buf = vec![0u8; len];
            stream.read_exact(&mut buf).await?;
            String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
        }
        ATYP_IPV6 => {
            let mut buf = [0u8; 16];
            stream.read_exact(&mut buf).await?;
            let addr: std::net::Ipv6Addr = buf.into();
            format!("[{addr}]")
        }
        _ => {
            send_reply(stream, REP_GENERAL_FAILURE).await?;
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unsupported address type: {atyp}"),
            ));
        }
    };

    let port = stream.read_u16().await?;

    debug!("SOCKS5 CONNECT to {host}:{port}");

    Ok(ConnectRequest { host, port })
}

/// Send a SOCKS5 reply with the given status code.
pub async fn send_reply(stream: &mut TcpStream, rep: u8) -> io::Result<()> {
    // Reply: VER, REP, RSV, ATYP(IPv4), BND.ADDR(0.0.0.0), BND.PORT(0)
    let reply = [SOCKS5_VERSION, rep, 0x00, ATYP_IPV4, 0, 0, 0, 0, 0, 0];
    stream.write_all(&reply).await?;
    stream.flush().await?;
    Ok(())
}

/// Send success reply.
pub async fn send_success(stream: &mut TcpStream) -> io::Result<()> {
    send_reply(stream, REP_SUCCESS).await
}

/// Send failure reply.
pub async fn send_failure(stream: &mut TcpStream) -> io::Result<()> {
    send_reply(stream, REP_GENERAL_FAILURE).await
}
