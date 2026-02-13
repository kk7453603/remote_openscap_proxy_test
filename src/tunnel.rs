use crate::error::Result;
use futures::io::{AsyncRead, AsyncWrite};
use snow::TransportState;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead as TokioAsyncRead, AsyncReadExt, AsyncWrite as TokioAsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

/// Max plaintext per Noise message (well under 65535 ciphertext limit)
const MAX_PLAINTEXT: usize = 65500;

/// Perform Noise KK handshake as initiator (client) and return NoiseTunnel.
pub async fn handshake_initiator(
    mut stream: TcpStream,
    mut state: snow::HandshakeState,
) -> Result<NoiseTunnel> {
    let mut buf = vec![0u8; 65535];

    // -> e, es, ss
    let len = state.write_message(&[], &mut buf)?;
    send_frame(&mut stream, &buf[..len]).await?;

    // <- e, ee, se
    let frame = recv_frame(&mut stream).await?;
    state.read_message(&frame, &mut buf)?;

    let transport = state.into_transport_mode()?;
    Ok(NoiseTunnel::new(stream, transport))
}

/// Perform Noise KK handshake as responder (server) and return NoiseTunnel.
pub async fn handshake_responder(
    mut stream: TcpStream,
    mut state: snow::HandshakeState,
) -> Result<NoiseTunnel> {
    let mut buf = vec![0u8; 65535];

    // <- e, es, ss
    let frame = recv_frame(&mut stream).await?;
    state.read_message(&frame, &mut buf)?;

    // -> e, ee, se
    let len = state.write_message(&[], &mut buf)?;
    send_frame(&mut stream, &buf[..len]).await?;

    let transport = state.into_transport_mode()?;
    Ok(NoiseTunnel::new(stream, transport))
}

async fn send_frame(stream: &mut TcpStream, data: &[u8]) -> io::Result<()> {
    let len = data.len() as u16;
    stream.write_all(&len.to_be_bytes()).await?;
    stream.write_all(data).await?;
    stream.flush().await?;
    Ok(())
}

async fn recv_frame(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut len_buf = [0u8; 2];
    stream.read_exact(&mut len_buf).await?;
    let len = u16::from_be_bytes(len_buf) as usize;
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await?;
    Ok(buf)
}

/// Encrypted tunnel wrapping a raw TCP stream via Noise protocol.
/// Implements `futures::io::AsyncRead + AsyncWrite` for use with yamux.
pub struct NoiseTunnel {
    transport: TransportState,
    raw: TcpStream,
    // Write state
    write_buf: Vec<u8>,
    write_pos: usize,
    // Read state
    read_state: ReadState,
    decrypt_buf: Vec<u8>,
    decrypt_pos: usize,
    decrypt_len: usize,
}

enum ReadState {
    /// Reading the 2-byte length prefix
    ReadingLen { buf: [u8; 2], filled: usize },
    /// Reading the ciphertext body
    ReadingBody { buf: Vec<u8>, filled: usize },
}

impl NoiseTunnel {
    fn new(raw: TcpStream, transport: TransportState) -> Self {
        Self {
            transport,
            raw,
            write_buf: Vec::new(),
            write_pos: 0,
            read_state: ReadState::ReadingLen {
                buf: [0; 2],
                filled: 0,
            },
            decrypt_buf: vec![0u8; 65535],
            decrypt_pos: 0,
            decrypt_len: 0,
        }
    }
}

impl AsyncRead for NoiseTunnel {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();

        // If we have decrypted data buffered, return it
        if this.decrypt_pos < this.decrypt_len {
            let n = std::cmp::min(buf.len(), this.decrypt_len - this.decrypt_pos);
            buf[..n].copy_from_slice(&this.decrypt_buf[this.decrypt_pos..this.decrypt_pos + n]);
            this.decrypt_pos += n;
            return Poll::Ready(Ok(n));
        }

        // Drive the read state machine to get a complete encrypted frame
        loop {
            match &mut this.read_state {
                ReadState::ReadingLen {
                    buf: len_buf,
                    filled,
                } => {
                    let mut tokio_buf = tokio::io::ReadBuf::new(&mut len_buf[*filled..]);
                    match Pin::new(&mut this.raw).poll_read(cx, &mut tokio_buf) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                        Poll::Ready(Ok(())) => {
                            let n = tokio_buf.filled().len();
                            if n == 0 {
                                return Poll::Ready(Ok(0)); // EOF
                            }
                            *filled += n;
                            if *filled == 2 {
                                let frame_len = u16::from_be_bytes(*len_buf) as usize;
                                this.read_state = ReadState::ReadingBody {
                                    buf: vec![0u8; frame_len],
                                    filled: 0,
                                };
                            }
                        }
                    }
                }
                ReadState::ReadingBody {
                    buf: body_buf,
                    filled,
                } => {
                    if *filled == body_buf.len() {
                        // Full frame received — decrypt
                        let plaintext_len = this
                            .transport
                            .read_message(body_buf, &mut this.decrypt_buf)
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                        this.decrypt_pos = 0;
                        this.decrypt_len = plaintext_len;
                        this.read_state = ReadState::ReadingLen {
                            buf: [0; 2],
                            filled: 0,
                        };
                        // Return decrypted data
                        let n = std::cmp::min(buf.len(), plaintext_len);
                        buf[..n].copy_from_slice(&this.decrypt_buf[..n]);
                        this.decrypt_pos = n;
                        return Poll::Ready(Ok(n));
                    }

                    let mut tokio_buf = tokio::io::ReadBuf::new(&mut body_buf[*filled..]);
                    match Pin::new(&mut this.raw).poll_read(cx, &mut tokio_buf) {
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                        Poll::Ready(Ok(())) => {
                            let n = tokio_buf.filled().len();
                            if n == 0 {
                                return Poll::Ready(Err(io::Error::new(
                                    io::ErrorKind::UnexpectedEof,
                                    "connection closed mid-frame",
                                )));
                            }
                            *filled += n;
                        }
                    }
                }
            }
        }
    }
}

impl AsyncWrite for NoiseTunnel {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();

        // If we're still flushing a previous frame, drive that first
        while this.write_pos < this.write_buf.len() {
            match Pin::new(&mut this.raw).poll_write(cx, &this.write_buf[this.write_pos..]) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                Poll::Ready(Ok(n)) => {
                    this.write_pos += n;
                }
            }
        }

        // Encrypt new data
        let to_send = std::cmp::min(buf.len(), MAX_PLAINTEXT);
        let mut encrypt_buf = vec![0u8; to_send + 16]; // space for AEAD tag
        let cipher_len = this
            .transport
            .write_message(&buf[..to_send], &mut encrypt_buf)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;

        // Build frame: [u16 len][ciphertext]
        let frame_len = cipher_len as u16;
        this.write_buf.clear();
        this.write_buf.reserve(2 + cipher_len);
        this.write_buf.extend_from_slice(&frame_len.to_be_bytes());
        this.write_buf
            .extend_from_slice(&encrypt_buf[..cipher_len]);
        this.write_pos = 0;

        // Try to write immediately
        match Pin::new(&mut this.raw).poll_write(cx, &this.write_buf) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(e)) => Poll::Ready(Err(e)),
            Poll::Ready(Ok(n)) => {
                this.write_pos = n;
                Poll::Ready(Ok(to_send))
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();

        while this.write_pos < this.write_buf.len() {
            match Pin::new(&mut this.raw).poll_write(cx, &this.write_buf[this.write_pos..]) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                Poll::Ready(Ok(n)) => {
                    this.write_pos += n;
                }
            }
        }

        Pin::new(&mut this.raw).poll_flush(cx)
    }

    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        Pin::new(&mut this.raw).poll_shutdown(cx)
    }
}

impl Unpin for NoiseTunnel {}
