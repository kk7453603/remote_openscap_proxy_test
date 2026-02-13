use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "proxy", about = "Encrypted SOCKS5 tunnel over Noise protocol")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Generate Curve25519 keypair
    Keygen {
        /// Output directory for keys
        #[arg(long, default_value_os_t = default_key_dir())]
        output_dir: PathBuf,
    },
    /// Run tunnel server (on the laptop) — connects to the client, exposes local SOCKS5
    Server {
        /// Client address to connect to (reverse tunnel)
        #[arg(long)]
        connect: String,
        /// Client's public key (base64 or @filepath)
        #[arg(long)]
        peer_key: String,
        /// Local SOCKS5 bind address
        #[arg(long, default_value = "127.0.0.1:1080")]
        socks_bind: String,
    },
    /// Run tunnel client with SOCKS5 proxy (on the PC) — listens for server
    Client {
        /// Listen address for incoming server connection (reverse tunnel)
        #[arg(long, default_value = "0.0.0.0:443")]
        listen: String,
        /// Server's public key (base64 or @filepath)
        #[arg(long)]
        peer_key: String,
        /// Local SOCKS5 bind address
        #[arg(long, default_value = "127.0.0.1:1080")]
        socks_bind: String,
    },
}

fn default_key_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("proxy")
        .join("keys")
}
