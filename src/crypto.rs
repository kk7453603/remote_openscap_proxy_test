use crate::error::{ProxyError, Result};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use snow::params::NoiseParams;
use snow::Builder;
use std::fs;
use std::path::Path;
use tracing::info;

pub const NOISE_PARAMS: &str = "Noise_KK_25519_ChaChaPoly_BLAKE2s";

pub fn noise_params() -> NoiseParams {
    NOISE_PARAMS.parse().expect("valid noise params")
}

pub fn generate_keypair(output_dir: &Path) -> Result<()> {
    fs::create_dir_all(output_dir)?;

    let builder = Builder::new(noise_params());
    let keypair = builder.generate_keypair()?;

    let priv_path = output_dir.join("private.key");
    let pub_path = output_dir.join("public.key");

    let priv_b64 = BASE64.encode(&keypair.private);
    let pub_b64 = BASE64.encode(&keypair.public);

    fs::write(&priv_path, &priv_b64)?;
    fs::write(&pub_path, &pub_b64)?;

    info!("Keys written to {}", output_dir.display());
    println!("Private key: {}", priv_path.display());
    println!("Public key:  {}", pub_path.display());
    println!("\nPublic key (base64): {pub_b64}");

    Ok(())
}

/// Load a key from base64 string or @filepath
pub fn load_key(key_str: &str) -> Result<Vec<u8>> {
    let b64 = if let Some(path) = key_str.strip_prefix('@') {
        fs::read_to_string(path)?.trim().to_string()
    } else {
        key_str.to_string()
    };

    let bytes = BASE64.decode(&b64)?;
    if bytes.len() != 32 {
        return Err(ProxyError::InvalidKeyLength {
            expected: 32,
            got: bytes.len(),
        });
    }
    Ok(bytes)
}

/// Load private key from default config directory
pub fn load_private_key() -> Result<Vec<u8>> {
    let key_dir = dirs::config_dir()
        .unwrap_or_else(|| Path::new(".").to_path_buf())
        .join("proxy")
        .join("keys");
    let priv_path = key_dir.join("private.key");
    load_key(&format!("@{}", priv_path.display()))
}

/// Build a Noise initiator (client side)
pub fn build_initiator(local_private: &[u8], remote_public: &[u8]) -> Result<snow::HandshakeState> {
    Ok(Builder::new(noise_params())
        .local_private_key(local_private)
        .remote_public_key(remote_public)
        .build_initiator()?)
}

/// Build a Noise responder (server side)
pub fn build_responder(local_private: &[u8], remote_public: &[u8]) -> Result<snow::HandshakeState> {
    Ok(Builder::new(noise_params())
        .local_private_key(local_private)
        .remote_public_key(remote_public)
        .build_responder()?)
}
