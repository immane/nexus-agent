use std::io;

use serde::Deserialize;

use super::NetworkPolicy;

pub(super) const MAX_PROBE_BYTES: usize = 16 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Probe {
    tier: String,
    needs_dacl_augmentation: bool,
    warnings: Vec<String>,
    error: Option<String>,
    probes: Facts,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Facts {
    base_container_api_present: bool,
    base_container_supports_deny_paths: bool,
    base_container_supports_ingress_host_loopback_allow: Option<bool>,
}

pub(super) fn validate_probe(
    exit_success: bool,
    stdout: &[u8],
    network: NetworkPolicy,
) -> io::Result<()> {
    if !exit_success {
        return Err(refused("MXC request probe exited unsuccessfully"));
    }
    if stdout.len() > MAX_PROBE_BYTES {
        return Err(refused("MXC request probe output exceeded its limit"));
    }
    // A typed decode rejects missing or duplicate decision fields; do not
    // echo any diagnostic text which may contain private path names.
    let result: Probe = serde_json::from_slice(stdout)
        .map_err(|_| refused("MXC request probe returned invalid or incomplete JSON"))?;
    if result.tier != "base-container"
        || result.needs_dacl_augmentation
        || !result.warnings.is_empty()
        || result.error.is_some()
        || !result.probes.base_container_api_present
        || !result.probes.base_container_supports_deny_paths
    {
        return Err(refused(
            "MXC cannot confirm the Beta policy without ACL changes",
        ));
    }
    if matches!(network, NetworkPolicy::PublicAndHostLoopback)
        && result
            .probes
            .base_container_supports_ingress_host_loopback_allow
            != Some(true)
    {
        return Err(refused("MXC cannot confirm host-loopback support"));
    }
    Ok(())
}

fn refused(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUPPORTED: &str = r#"{
        "tier":"base-container",
        "needsDaclAugmentation":false,
        "warnings":[],
        "probes":{
            "baseContainerApiPresent":true,
            "baseContainerSupportsDenyPaths":true,
            "baseContainerSupportsIngressHostLoopbackAllow":true
        }
    }"#;

    #[test]
    fn requires_success_and_complete_positive_facts() {
        for network in [NetworkPolicy::Offline, NetworkPolicy::PublicAndHostLoopback] {
            assert!(validate_probe(true, SUPPORTED.as_bytes(), network).is_ok());
            assert!(validate_probe(false, SUPPORTED.as_bytes(), network).is_err());
            for (from, to) in [
                ("base-container", "appcontainer-dacl"),
                (
                    "\"needsDaclAugmentation\":false",
                    "\"needsDaclAugmentation\":true",
                ),
                ("\"needsDaclAugmentation\":false,", ""),
                ("\"warnings\":[]", "\"warnings\":[\"private path\"]"),
                (
                    "\"warnings\":[]",
                    "\"warnings\":[],\"error\":\"private path\"",
                ),
                (
                    "\"baseContainerApiPresent\":true",
                    "\"baseContainerApiPresent\":false",
                ),
                (
                    "\"baseContainerSupportsDenyPaths\":true",
                    "\"baseContainerSupportsDenyPaths\":false",
                ),
                ("\"baseContainerSupportsDenyPaths\":true,", ""),
            ] {
                let altered = SUPPORTED.replace(from, to);
                assert_ne!(altered, SUPPORTED);
                let error = validate_probe(true, altered.as_bytes(), network).unwrap_err();
                assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
                assert!(!error.to_string().contains("private path"));
            }
        }
    }

    #[test]
    fn requires_loopback_only_for_the_online_request() {
        let key = "\"baseContainerSupportsIngressHostLoopbackAllow\"";
        let fact = format!("{key}:true");
        for reply in [
            SUPPORTED.replace(&fact, &format!("{key}:false")),
            SUPPORTED.replace(&fact, &format!("{key}:null")),
            SUPPORTED.replace(&format!(",\n            {fact}"), ""),
        ] {
            assert_ne!(reply, SUPPORTED);
            assert!(validate_probe(true, reply.as_bytes(), NetworkPolicy::Offline).is_ok());
            assert!(
                validate_probe(true, reply.as_bytes(), NetworkPolicy::PublicAndHostLoopback)
                    .is_err()
            );
        }
    }

    #[test]
    fn rejects_duplicate_oversized_and_non_json_output() {
        let duplicate = SUPPORTED.replace("\"warnings\":[]", "\"warnings\":[],\"warnings\":[]");
        for reply in [
            duplicate.as_bytes(),
            b"{}{}",
            b"\xff",
            &vec![b' '; MAX_PROBE_BYTES + 1],
        ] {
            assert!(validate_probe(true, reply, NetworkPolicy::Offline).is_err());
        }
    }
}
