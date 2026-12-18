//! Fixed LAN addresses for directly connected panels (#1294). This setting
//! belongs to the serving host, never to a restored or imported application DB.
use banto_core::BantoError;
use banto_server::GrantRegistry;
use serde::Deserialize;
use std::net::IpAddr;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Device {
    id: String,
    ip: IpAddr,
    role: String,
}

const KEY: &str = "BANTO_LAN_DEVICES";

/// Build the whole set before publishing it. Neither a partially parsed list
/// nor an invalid entry may accidentally enable some of the devices.
pub(crate) fn configured() -> Result<GrantRegistry, BantoError> {
    match std::env::var(KEY) {
        Err(std::env::VarError::NotPresent) => Ok(GrantRegistry::new()),
        Err(_) => Err(BantoError::Other(format!("{KEY}: invalid encoding"))),
        Ok(json) => parse(&json),
    }
}

fn parse(json: &str) -> Result<GrantRegistry, BantoError> {
    let devices: Vec<Device> = serde_json::from_str(json).map_err(|e| {
        BantoError::Other(format!(
            "{KEY}: invalid device list at line {}, column {}",
            e.line(),
            e.column()
        ))
    })?;
    let mut grants = GrantRegistry::new();
    for (index, device) in devices.into_iter().enumerate() {
        let ip = device.ip.to_canonical();
        let local = match ip {
            IpAddr::V4(ip) => ip.is_private(),
            IpAddr::V6(ip) => ip.is_unique_local(),
        };
        if !local {
            return Err(BantoError::Other(format!(
                "{KEY}: entry {} requires a private LAN address",
                index + 1
            )));
        }
        grants
            .register_device(&device.id, ip, &device.role)
            .map_err(|_| {
                BantoError::Other(format!(
                    "{KEY}: invalid or duplicate device at entry {}",
                    index + 1
                ))
            })?;
    }
    Ok(grants)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_devices_require_unambiguous_private_peers() {
        assert!(parse("[]").unwrap().is_empty());
        let panel = r#"{"id":"press","ip":"192.168.1.10","role":"editor"}"#;
        let display = r#"{"id":"display","ip":"fd00::1","role":"viewer"}"#;
        let grants = parse(&format!("[{panel},{display}]")).unwrap();
        assert_eq!(grants.identity_ids().count(), 2);
        for invalid in [
            panel.to_string(),
            panel
                .replace("press", "other")
                .replace("192.168.1.10", "::ffff:192.168.1.10"),
            display.replace("viewer", "admin"),
            display.replace("fd00::1", "127.0.0.1"),
            display.replace("fd00::1", "0.0.0.0"),
            display.replace("fd00::1", "2001:db8::1"),
            display.replace("ip", "forwarded"),
        ] {
            assert!(parse(&format!("[{panel},{invalid}]")).is_err(), "{invalid}");
        }
    }
}
