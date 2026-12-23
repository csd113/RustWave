//! Runtime configuration shared by the desktop and standalone services.

use std::{env, net::SocketAddr};

pub fn bind_address() -> Result<SocketAddr, String> {
    match env::var("RUSTWAVE_BIND") {
        Ok(value) => value
            .parse()
            .map_err(|_| "invalid RUSTWAVE_BIND address".into()),
        Err(env::VarError::NotPresent) => Ok(SocketAddr::from(([127, 0, 0, 1], 7071))),
        Err(env::VarError::NotUnicode(_)) => Err("invalid RUSTWAVE_BIND address".into()),
    }
}

pub fn broadcaster_url() -> String {
    env::var("RUSTWAVE_BROADCASTER_URL").unwrap_or_else(|_| "http://localhost:9090".to_owned())
}

pub fn channet_url() -> String {
    env::var("RUSTWAVE_CHANNET_URL").unwrap_or_else(|_| "http://localhost:7070".to_owned())
}

pub fn queue_depth() -> usize {
    env::var("RUSTWAVE_QUEUE_DEPTH")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(256)
}
