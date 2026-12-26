//! The environment variables that decide where `banto-serve` listens and what
//! it opens (Issue #1333). They are all checked before the database is opened:
//! a value that cannot be used stops the start instead of becoming a default.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::net::ToSocketAddrs;

pub const DEFAULT_PORT: u16 = 8721;
pub const DEFAULT_BIND: &str = "0.0.0.0";
/// Smallest `BANTO_PG_MAX_CONNECTIONS`. No code here takes a second pooled
/// connection while it holds one, so 1 would not wait for itself; 2 keeps one
/// long write from making every other request, the readiness check among them,
/// wait, and leaves room for an app's own code.
pub const MIN_PG_MAX_CONNECTIONS: u32 = 2;
/// Largest value, only to stop a slip of the keyboard: the pool reserves room
/// for this many connections when it is made, and a server's own
/// `max_connections` is normally in the hundreds.
pub const MAX_PG_MAX_CONNECTIONS: u32 = 10_000;

#[derive(Debug, PartialEq, Eq)]
pub struct ServerEnv {
    pub port: u16,
    pub bind: String,
    pub viewer_public: bool,
    /// `None` = not set: the default of `banto-storage`.
    pub pg_max_connections: Option<u32>,
}

/// The values of `PORT`, `BANTO_BIND`, `BANTO_VIEWER_PUBLIC` and
/// `BANTO_PG_MAX_CONNECTIONS` (`None` = not set), or one message for EVERY
/// value that cannot be used.
pub fn parse(
    port: Option<&OsStr>,
    bind: Option<&OsStr>,
    viewer_public: Option<&OsStr>,
    pg_max_connections: Option<&OsStr>,
) -> Result<ServerEnv, Vec<String>> {
    let mut errors = Vec::new();
    let port = parse_port(port).unwrap_or_else(|err| {
        errors.push(err);
        DEFAULT_PORT
    });
    let bind = parse_bind(bind).unwrap_or_else(|err| {
        errors.push(err);
        DEFAULT_BIND.to_string()
    });
    let viewer_public = parse_viewer_public(viewer_public).unwrap_or_else(|err| {
        errors.push(err);
        false
    });
    let pg_max_connections = parse_pg_max_connections(pg_max_connections).unwrap_or_else(|err| {
        errors.push(err);
        None
    });
    if errors.is_empty() {
        Ok(ServerEnv {
            port,
            bind,
            viewer_public,
            pg_max_connections,
        })
    } else {
        Err(errors)
    }
}

/// Surrounding whitespace is ignored; nothing left means the default. `0`
/// asks the OS for a free port.
fn parse_port(value: Option<&OsStr>) -> Result<u16, String> {
    let Some(value) = value else {
        return Ok(DEFAULT_PORT);
    };
    match value.to_str().map(str::trim) {
        Some("") => Some(DEFAULT_PORT),
        Some(text) => text.parse().ok(),
        None => None,
    }
    .ok_or_else(|| {
        format!(
            "PORT={value:?} は使えません。0〜65535 の数を指定してください（未設定・空なら {DEFAULT_PORT}）"
        )
    })
}

/// Accepts what the bind itself accepts, by asking the same resolver about the
/// same `address:port` text (an IPv4 or IPv6 address, or a host name).
///
/// Only an unset value is the default. An empty one is refused, unlike
/// `PORT`: the default listens on every interface, and a variable meant to
/// keep the server on loopback that expanded to nothing must not open it.
fn parse_bind(value: Option<&OsStr>) -> Result<String, String> {
    let Some(value) = value else {
        return Ok(DEFAULT_BIND.to_string());
    };
    let refused = |reason: String| {
        format!(
            "BANTO_BIND={value:?} は使えません（{reason}）。待ち受ける IP アドレス（例: 0.0.0.0、127.0.0.1、::1）かホスト名だけを指定してください（ポートは PORT で指定します。指定そのものを消すと {DEFAULT_BIND} = すべてのアドレス）"
        )
    };
    let Some(bind) = value.to_str() else {
        return Err(refused("Unicode の文字列ではありません".to_string()));
    };
    if bind.trim().is_empty() {
        return Err(refused("値が空です".to_string()));
    }
    match format!("{bind}:0")
        .to_socket_addrs()
        .map(|mut addrs| addrs.next())
    {
        Ok(Some(_)) => Ok(bind.to_string()),
        Ok(None) => Err(refused("アドレスがありません".to_string())),
        Err(err) => Err(refused(err.to_string())),
    }
}

/// Only `1` turns public viewing on. A value like `true` was meant to turn it
/// on and did not, so it is refused rather than read as off.
fn parse_viewer_public(value: Option<&OsStr>) -> Result<bool, String> {
    let Some(value) = value else {
        return Ok(false);
    };
    match value.to_str() {
        Some("1") => Ok(true),
        Some("" | "0" | "false") => Ok(false),
        _ => Err(format!(
            "BANTO_VIEWER_PUBLIC={value:?} は使えません。閲覧公開を ON にするなら 1、しないなら 0・false・空・未設定にしてください"
        )),
    }
}

/// Surrounding whitespace is ignored; nothing left means the default, as for
/// `PORT`.
fn parse_pg_max_connections(value: Option<&OsStr>) -> Result<Option<u32>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let parsed = match value.to_str().map(str::trim) {
        Some("") => return Ok(None),
        Some(text) => text.parse().ok(),
        None => None,
    };
    match parsed {
        Some(max) if (MIN_PG_MAX_CONNECTIONS..=MAX_PG_MAX_CONNECTIONS).contains(&max) => {
            Ok(Some(max))
        }
        _ => Err(format!(
            "BANTO_PG_MAX_CONNECTIONS={value:?} は使えません。{MIN_PG_MAX_CONNECTIONS}〜{MAX_PG_MAX_CONNECTIONS} の数を指定してください（未設定・空なら 5）"
        )),
    }
}

/// What to tell the person when the listener could not be opened.
pub fn bind_failure_message(bind: &str, port: u16, err: &std::io::Error) -> String {
    let next = match err.kind() {
        ErrorKind::AddrInUse => {
            "このポートは他のプログラム（起動したままの banto-serve など）が使っています。そのプログラムを止めるか、別のポートを PORT で指定してください"
        }
        ErrorKind::PermissionDenied => {
            "このポートを使う権限がありません。別のポートを PORT で指定してください（OS によっては 1024 未満に管理者の権限が要ります。Windows では、OS が予約した範囲や他のプログラムが占有したポートもこの表示になります）"
        }
        ErrorKind::AddrNotAvailable => {
            "このコンピューターに無いアドレスです。BANTO_BIND を 0.0.0.0（すべて）・127.0.0.1（このコンピューターだけ）・このコンピューターが持つ IP アドレスのいずれかにしてください"
        }
        _ => "BANTO_BIND と PORT の指定を確かめてください",
    };
    format!(
        "banto-serve: 起動できません: アドレス {bind} のポート {port} で待ち受けられません。\n\
         banto-serve: {next}\n\
         banto-serve: OS のエラー: {err}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(
        port: Option<&str>,
        bind: Option<&str>,
        viewer: Option<&str>,
    ) -> Result<ServerEnv, Vec<String>> {
        parse(
            port.map(OsStr::new),
            bind.map(OsStr::new),
            viewer.map(OsStr::new),
            None,
        )
    }

    fn read_pool(value: &str) -> Result<Option<u32>, Vec<String>> {
        parse(None, None, None, Some(OsStr::new(value))).map(|env| env.pg_max_connections)
    }

    fn defaults() -> ServerEnv {
        ServerEnv {
            port: DEFAULT_PORT,
            bind: DEFAULT_BIND.to_string(),
            viewer_public: false,
            pg_max_connections: None,
        }
    }

    #[test]
    fn unset_is_the_default_and_so_is_an_empty_port_or_viewer() {
        assert_eq!(read(None, None, None), Ok(defaults()));
        assert_eq!(read(Some(""), None, Some("")), Ok(defaults()));
        assert_eq!(read(Some("  "), None, None), Ok(defaults()));
    }

    #[test]
    fn port_takes_any_u16_with_surrounding_whitespace() {
        for (text, port) in [("0", 0), ("65535", 65535), (" 8080\r\n", 8080)] {
            assert_eq!(read(Some(text), None, None).unwrap().port, port, "{text:?}");
        }
    }

    #[test]
    fn port_refuses_everything_else() {
        for text in ["65536", "-1", "http", "80 80", "8080/tcp"] {
            let errors = read(Some(text), None, None).unwrap_err();
            assert_eq!(errors.len(), 1, "{text:?}");
            assert!(errors[0].starts_with("PORT="), "{errors:?}");
        }
    }

    #[test]
    fn bind_takes_what_the_listener_takes() {
        for text in ["0.0.0.0", "127.0.0.1", "::", "::1", "[::1]", "localhost"] {
            assert_eq!(read(None, Some(text), None).unwrap().bind, text);
        }
    }

    #[test]
    fn bind_refuses_what_the_listener_cannot_take() {
        for text in ["", "  ", "not a host", "127.0.0.1:8080", "http://127.0.0.1"] {
            let errors = read(None, Some(text), None).unwrap_err();
            assert_eq!(errors.len(), 1, "{text:?}");
            assert!(errors[0].starts_with("BANTO_BIND="), "{errors:?}");
        }
    }

    #[test]
    fn viewer_public_is_on_only_for_1() {
        assert!(read(None, None, Some("1")).unwrap().viewer_public);
        for text in ["", "0", "false"] {
            assert!(!read(None, None, Some(text)).unwrap().viewer_public);
        }
        for text in ["true", "yes", "on", "FALSE", "1 ", " "] {
            let errors = read(None, None, Some(text)).unwrap_err();
            assert!(errors[0].starts_with("BANTO_VIEWER_PUBLIC="), "{errors:?}");
        }
    }

    #[test]
    fn pg_max_connections_takes_the_range_and_nothing_else() {
        assert_eq!(read(None, None, None).unwrap().pg_max_connections, None);
        for text in ["", "  "] {
            assert_eq!(read_pool(text), Ok(None), "{text:?}");
        }
        for (text, max) in [("2", 2), ("5", 5), (" 20\r\n", 20), ("10000", 10_000)] {
            assert_eq!(read_pool(text), Ok(Some(max)), "{text:?}");
        }
        for text in ["0", "1", "-1", "10001", "4294967296", "ten", "2.5"] {
            let errors = read_pool(text).unwrap_err();
            assert_eq!(errors.len(), 1, "{text:?}");
            assert!(
                errors[0].starts_with("BANTO_PG_MAX_CONNECTIONS="),
                "{errors:?}"
            );
        }
    }

    #[test]
    fn every_wrong_value_is_reported_at_once() {
        let errors = parse(
            Some(OsStr::new("x")),
            Some(OsStr::new("not a host")),
            Some(OsStr::new("yes")),
            Some(OsStr::new("0")),
        )
        .unwrap_err();
        assert_eq!(errors.len(), 4, "{errors:?}");
    }

    #[test]
    fn a_value_that_is_not_unicode_is_refused() {
        #[cfg(unix)]
        let value: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![0xff]);
        #[cfg(windows)]
        let value: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0xd800]);
        let errors = parse(Some(&value), Some(&value), Some(&value), Some(&value)).unwrap_err();
        assert_eq!(errors.len(), 4, "{errors:?}");
    }

    #[test]
    fn each_bind_failure_says_what_to_do_next() {
        let message =
            |kind| bind_failure_message("127.0.0.1", 80, &std::io::Error::new(kind, "os text"));
        for (kind, hint) in [
            (ErrorKind::AddrInUse, "が使っています"),
            (ErrorKind::PermissionDenied, "権限がありません"),
            (ErrorKind::AddrNotAvailable, "に無いアドレス"),
            (ErrorKind::Other, "指定を確かめて"),
        ] {
            let message = message(kind);
            assert!(message.contains(hint), "{message}");
            assert!(message.contains("127.0.0.1 のポート 80"), "{message}");
            assert!(message.contains("os text"), "{message}");
        }
    }
}
