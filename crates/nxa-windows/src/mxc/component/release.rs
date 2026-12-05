//! Source policy for the single pinned Windows Beta component release.

use std::io;

use super::{ASSET_NAME, invalid};

const RELEASE_HOST: &str = "github.com";
const RELEASE_PATH: &str = "/immane/nxa/releases/download/mxc-component-v1.1.0";
const ASSET_HOST: &str = "release-assets.githubusercontent.com";
const MAX_LOCATION_BYTES: usize = 8192;

enum Reply<T> {
    Body(T),
    Redirect(String),
}

fn is_asset_redirect(status: u32) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn redirect_target(location: &str) -> io::Result<&str> {
    let path = location
        .strip_prefix("https://")
        .and_then(|rest| rest.strip_prefix(ASSET_HOST))
        .filter(|path| path.starts_with('/') && !path.starts_with("//"))
        .ok_or_else(|| invalid("unexpected MXC release redirect destination"))?;
    if location.len() > MAX_LOCATION_BYTES
        || path.len() <= 1
        || !path
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !matches!(byte, b'\\' | b'#'))
    {
        return Err(invalid("invalid MXC release redirect path"));
    }
    Ok(path)
}

fn request_asset<T>(mut get: impl FnMut(&str, &str) -> io::Result<Reply<T>>) -> io::Result<T> {
    match get(RELEASE_HOST, &format!("{RELEASE_PATH}/{ASSET_NAME}"))? {
        Reply::Body(body) => Ok(body),
        Reply::Redirect(location) => match get(ASSET_HOST, redirect_target(&location)?)? {
            Reply::Body(body) => Ok(body),
            Reply::Redirect(_) => Err(invalid("unexpected second MXC release redirect")),
        },
    }
}

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod winhttp;
#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
pub(super) use winhttp::download_release;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_only_the_exact_versioned_release_and_one_https_asset_redirect() {
        let mut calls = Vec::new();
        let body = request_asset(|host, path| {
            calls.push((host.to_owned(), path.to_owned()));
            match calls.len() {
                1 => Ok(Reply::Redirect(
                    "https://release-assets.githubusercontent.com/asset?id=synthetic%20receipt"
                        .to_owned(),
                )),
                2 => Ok(Reply::Body(b"synthetic release body")),
                _ => panic!("unbounded request chain"),
            }
        })
        .unwrap();
        assert_eq!(body, b"synthetic release body");
        assert_eq!(
            calls,
            [
                (
                    String::from("github.com"),
                    String::from(concat!(
                        "/immane/nxa/releases/download/mxc-component-v1.1.0/",
                        "nxa-mxc-1.1.0-x86_64-pc-windows-msvc.zip"
                    ))
                ),
                (
                    String::from("release-assets.githubusercontent.com"),
                    String::from("/asset?id=synthetic%20receipt")
                ),
            ]
        );
    }

    #[test]
    fn refuses_unexpected_schemes_authorities_and_additional_redirects() {
        for location in [
            "http://release-assets.githubusercontent.com/path",
            "https://release-assets.githubusercontent.com.evil.invalid/path",
            "https://release-assets.githubusercontent.com@other.invalid/path",
            "https://release-assets.githubusercontent.com:443/path",
            "https://release-assets.githubusercontent.com//other.invalid/path",
            "https://release-assets.githubusercontent.com/path#fragment",
            "https://release-assets.githubusercontent.com/path\r\nX-Fake: data",
            "https://release-assets.githubusercontent.com/\\other.invalid/path",
            "https://github.com/microsoft/mxc/releases/latest",
            "/relative",
        ] {
            let mut requests = 0;
            assert!(
                request_asset::<()>(|_, _| {
                    requests += 1;
                    Ok(Reply::Redirect(location.to_owned()))
                })
                .is_err(),
                "{location}"
            );
            assert_eq!(requests, 1);
        }
        let mut requests = 0;
        assert!(
            request_asset::<()>(|_, _| {
                requests += 1;
                Ok(Reply::Redirect(
                    "https://release-assets.githubusercontent.com/path".to_owned(),
                ))
            })
            .is_err()
        );
        assert_eq!(requests, 2);
    }

    #[test]
    fn does_not_retry_a_failed_github_request_or_treat_other_statuses_as_redirects() {
        let mut requests = 0;
        let source_error = request_asset::<()>(|_, _| {
            requests += 1;
            Err(io::ErrorKind::TimedOut.into())
        });
        assert_eq!(source_error.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert_eq!(requests, 1);
        assert!(is_asset_redirect(302));
        for status in [200, 304, 401, 404, 429, 503] {
            assert!(!is_asset_redirect(status));
        }
    }
}
