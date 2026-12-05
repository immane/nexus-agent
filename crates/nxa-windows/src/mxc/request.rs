use std::io;
use std::num::NonZeroU32;

use serde_json::json;

/// Direct-network requests for the pinned MXC ProcessContainer.
#[derive(Clone, Copy)]
pub enum NetworkPolicy {
    Offline,
    /// Public egress and host loopback, with general inbound still denied.
    /// This does not request private-network or proxy capability.
    PublicAndHostLoopback,
}

/// Inputs bound by the host to one approved execution. This serializer checks
/// spelling, not file identity or grant precedence. The caller must resolve
/// aliases and reject incompatible or conflicting grants before using it.
pub struct ProcessRequest<'a> {
    pub executable: &'a str,
    pub arguments: &'a [&'a str],
    pub checkout: &'a str,
    pub system_root: &'a str,
    pub local_app_data: &'a str,
    pub read_only_paths: &'a [&'a str],
    pub denied_paths: &'a [&'a str],
    pub network: NetworkPolicy,
    pub timeout_ms: NonZeroU32,
}

impl ProcessRequest<'_> {
    /// Encode MXC 1.0.0 create-and-run JSON without probing or launching.
    pub fn to_json(&self) -> io::Result<String> {
        for path in [self.checkout, self.system_root, self.local_app_data]
            .into_iter()
            .chain(self.read_only_paths.iter().copied())
            .chain(self.denied_paths.iter().copied())
        {
            validate_policy_path(path)?;
        }
        let command_line = super::encode_command_line(self.executable, self.arguments)?;
        let traffic = match self.network {
            NetworkPolicy::Offline => "deny",
            NetworkPolicy::PublicAndHostLoopback => "allow",
        };
        // The drive prefix is ASCII and mandatory after policy path validation.
        let drive = &self.system_root[..2];
        Ok(json!({
            "version": "1.0.0",
            "containment": "processcontainer",
            "process": {
                "commandLine": command_line,
                "cwd": self.checkout,
                "timeout": self.timeout_ms.get(),
                "inheritDefaultEnv": false,
                "env": [
                    format!("SystemRoot={}", self.system_root),
                    format!("SystemDrive={drive}"),
                    format!("LOCALAPPDATA={}", self.local_app_data),
                    format!("TEMP={}", self.checkout),
                    format!("TMP={}", self.checkout)
                ]
            },
            "filesystem": {
                "readwritePaths": [self.checkout],
                "readonlyPaths": self.read_only_paths,
                "deniedPaths": self.denied_paths
            },
            "network": {
                "egress": { "default": traffic },
                "ingress": { "default": "deny", "hostLoopback": traffic }
            },
            // Match the tested native-tool profile: Win32k is available, but
            // the request never grants clipboard or synthetic input access.
            "ui": { "disable": false, "clipboard": "none", "injection": false }
        })
        .to_string())
    }
}

pub(super) fn validate_policy_path(path: &str) -> io::Result<()> {
    let wide: Vec<_> = path
        .encode_utf16()
        .take(crate::path::MAX_PATH_UNITS + 1)
        .collect();
    // Require unambiguous absolute drive spellings, not globs or drive roots.
    if !path.starts_with('\\')
        && !path.contains('/')
        && crate::path::absolute(&wide).is_ok_and(|(_, parts)| !parts.is_empty())
    {
        return Ok(());
    }
    Err(super::invalid("unsupported path in MXC request"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ProcessRequest<'static> {
        ProcessRequest {
            executable: r"C:\Tool Cache\native.exe",
            arguments: &["", "argument with spaces"],
            checkout: r"D:\工作区",
            system_root: r"C:\Windows",
            local_app_data: r"C:\Users\Fixture\AppData\Local",
            read_only_paths: &[r"C:\Tool Cache"],
            denied_paths: &[r"D:\工作区\.env"],
            network: NetworkPolicy::Offline,
            timeout_ms: NonZeroU32::new(1500).unwrap(),
        }
    }

    #[test]
    fn offline_request_is_explicit_and_has_no_ambient_grants() {
        let actual: serde_json::Value =
            serde_json::from_str(&request().to_json().unwrap()).unwrap();
        assert_eq!(
            actual,
            json!({
                "version": "1.0.0",
                "containment": "processcontainer",
                "process": {
                    "commandLine": r#""C:\Tool Cache\native.exe" "" "argument with spaces""#,
                    "cwd": r"D:\工作区",
                    "timeout": 1500,
                    "inheritDefaultEnv": false,
                    "env": [
                        r"SystemRoot=C:\Windows", "SystemDrive=C:",
                        r"LOCALAPPDATA=C:\Users\Fixture\AppData\Local",
                        r"TEMP=D:\工作区", r"TMP=D:\工作区"
                    ]
                },
                "filesystem": {
                    "readwritePaths": [r"D:\工作区"],
                    "readonlyPaths": [r"C:\Tool Cache"],
                    "deniedPaths": [r"D:\工作区\.env"]
                },
                "network": {
                    "egress": { "default": "deny" },
                    "ingress": { "default": "deny", "hostLoopback": "deny" }
                },
                "ui": { "disable": false, "clipboard": "none", "injection": false }
            }),
        );
    }

    #[test]
    fn public_network_only_changes_egress_and_host_loopback() {
        let mut request = request();
        let mut expected: serde_json::Value =
            serde_json::from_str(&request.to_json().unwrap()).unwrap();
        expected["network"]["egress"]["default"] = json!("allow");
        expected["network"]["ingress"]["hostLoopback"] = json!("allow");
        request.network = NetworkPolicy::PublicAndHostLoopback;
        let actual: serde_json::Value = serde_json::from_str(&request.to_json().unwrap()).unwrap();
        assert_eq!(actual, expected);
    }

    #[test]
    fn rejects_unsupported_paths_instead_of_discarding_the_rules() {
        for path in [
            "relative",
            r"C:\",
            r"\\server\share\tools",
            r"C:\checkout\..\protected",
            r"C:\checkout\.env*",
            r"C:\checkout\file:stream",
        ] {
            let mut request = request();
            let paths = [path];
            request.denied_paths = &paths;
            assert!(request.to_json().is_err(), "{path}");
        }
        let mut request = request();
        request.checkout = r"C:\";
        assert!(request.to_json().is_err());
    }
}
