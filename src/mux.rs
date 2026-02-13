use crate::tunnel::NoiseTunnel;
use yamux::{Config, Connection, Mode, Stream};

/// Create a yamux connection in server mode over a NoiseTunnel.
pub fn server_connection(tunnel: NoiseTunnel) -> Connection<NoiseTunnel> {
    Connection::new(tunnel, Config::default(), Mode::Server)
}

/// Create a yamux connection in client mode over a NoiseTunnel.
pub fn client_connection(tunnel: NoiseTunnel) -> Connection<NoiseTunnel> {
    Connection::new(tunnel, Config::default(), Mode::Client)
}

/// Accept the next inbound yamux stream.
pub async fn next_inbound(
    connection: &mut Connection<NoiseTunnel>,
) -> Option<Result<Stream, yamux::ConnectionError>> {
    futures::future::poll_fn(|cx| connection.poll_next_inbound(cx)).await
}

/// Open a new outbound yamux stream.
pub async fn open_stream(
    connection: &mut Connection<NoiseTunnel>,
) -> Result<Stream, yamux::ConnectionError> {
    futures::future::poll_fn(|cx| connection.poll_new_outbound(cx)).await
}
