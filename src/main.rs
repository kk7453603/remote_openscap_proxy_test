mod cli;
mod client;
mod crypto;
mod error;
mod mux;
mod server;
mod socks5;
mod tunnel;

use clap::Parser;
use cli::{Cli, Command};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> error::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    match cli.command {
        Command::Keygen { output_dir } => {
            crypto::generate_keypair(&output_dir)?;
        }
        Command::Server { connect, peer_key, socks_bind } => {
            server::run(&connect, &peer_key, &socks_bind).await?;
        }
        Command::Client {
            listen,
            peer_key,
            socks_bind,
        } => {
            client::run(&listen, &peer_key, &socks_bind).await?;
        }
    }

    Ok(())
}
