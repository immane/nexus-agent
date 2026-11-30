//! Persistent plugin inventory shared by the HTTP API and session composition.

use super::{Server, SessionError, ToolsMode, body_json, json, json_response};
use crate::http::Response;
use nexus_core::ToolRegistration;
use nexus_tools::{
    LOCAL_TOOL_COUNT, SandboxedExecutor,
    plugins::{MAX_MANIFEST_BYTES, Manifest, PluginGrant},
};
use serde_json::{Value, json};
use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const MAX_PLUGINS: usize = 64;
// Budget for full-sized manifests, read-only paths, enabled flags and framing.
const MAX_CATALOG_BYTES: usize = MAX_PLUGINS * (MAX_MANIFEST_BYTES + 2 * 1024 + 64) + 2;
const MAX_ENABLED_PLUGIN_TOOLS: usize = nexus_core::MAX_TOOL_DEFINITIONS
    - LOCAL_TOOL_COUNT
    - super::exploration::Controls::REGISTRATION_COUNT
    - 1; // Runtime may install host_archive when session storage is available.
const OVER_CAPACITY: &str = "enabled plugins exceed the session tool limit";

#[derive(Default)]
pub(super) struct Catalog(Mutex<Option<Vec<Entry>>>);

struct Entry {
    manifest: Value,
    read_directory: Option<PathBuf>,
    tool_count: usize,
    grant: Arc<PluginGrant>,
}

fn enabled_tools(entries: &[Entry]) -> usize {
    entries
        .iter()
        .filter(|e| e.grant.is_enabled())
        .map(|e| e.tool_count)
        .sum()
}

fn invalid() -> SessionError {
    SessionError::new(400, "invalid command plugin manifest or operation")
}

fn unavailable() -> SessionError {
    SessionError::new(500, "command plugin catalog could not be read or saved")
}

fn load(path: &Path) -> Result<Vec<Entry>, SessionError> {
    match std::fs::symlink_metadata(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(meta) if meta.is_file() && meta.len() <= MAX_CATALOG_BYTES as u64 => {}
        _ => return Err(unavailable()),
    }
    let mut data = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| unavailable())?
        .take(MAX_CATALOG_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| unavailable())?;
    if data.len() > MAX_CATALOG_BYTES {
        return Err(unavailable());
    }
    let values: Vec<Value> = serde_json::from_slice(&data).map_err(|_| unavailable())?;
    if values.len() > MAX_PLUGINS {
        return Err(unavailable());
    }
    let mut entries: Vec<Entry> = Vec::new();
    for mut item in values {
        let manifest = item.get_mut("manifest").ok_or_else(unavailable)?.take();
        let parsed = Manifest::parse(&manifest).map_err(|_| unavailable())?;
        let enabled = item["enabled"].as_bool().ok_or_else(unavailable)?;
        if entries
            .iter()
            .any(|entry| entry.manifest["id"] == parsed.id)
        {
            return Err(unavailable());
        }
        entries.push(Entry {
            read_directory: match item.get("read_directory") {
                None | Some(Value::Null) => None,
                Some(Value::String(path))
                    if manifest["version"] == 2 && Path::new(path).is_absolute() =>
                {
                    Some(PathBuf::from(path))
                }
                _ => return Err(unavailable()),
            },
            manifest,
            tool_count: parsed.tool_count(),
            grant: Arc::new(PluginGrant::new(enabled)),
        });
    }
    Ok(entries)
}

impl Server {
    fn plugin_path(&self) -> Option<PathBuf> {
        if self.auth_token.is_none()
            || !matches!(
                self.tools_mode,
                ToolsMode::Development { .. } | ToolsMode::RealFiles { .. }
            )
        {
            return None;
        }
        // Global operator-owned configuration, never a discovered project file.
        nexus_config::default_path().map(|path| path.with_file_name("plugins.json"))
    }

    pub(super) fn register_plugins(
        &self,
        root: &Path,
        tools: &mut Vec<ToolRegistration>,
    ) -> Result<(), SessionError> {
        let Some(path) = self.plugin_path() else {
            return Ok(());
        };
        let mut lock = self.plugins.0.lock().expect("plugin catalog lockable");
        if lock.is_none() {
            *lock = Some(load(&path)?);
        }
        let entries = lock.as_ref().unwrap();
        let count = enabled_tools(entries);
        // Older servers allowed over-capacity catalogs. Leave them editable
        // without preventing any new session from opening.
        if count == 0 || count > MAX_ENABLED_PLUGIN_TOOLS {
            return Ok(());
        }
        let executor = Arc::new(
            SandboxedExecutor::with_root(root)
                .map_err(|_| unavailable())?
                .with_network_access(self.tools_settings.network_access),
        );
        for entry in entries.iter().filter(|e| e.grant.is_enabled()) {
            let executor = match &entry.read_directory {
                Some(path) => {
                    let Ok(scoped) = SandboxedExecutor::with_root(root)
                        .map_err(|_| unavailable())?
                        .with_network_access(self.tools_settings.network_access)
                        .with_plugin_read_directory(path)
                    else {
                        // A missing or moved runtime must not block the session
                        // or silently fall back to an ungranted invocation.
                        continue;
                    };
                    Arc::new(scoped)
                }
                None => executor.clone(),
            };
            tools.extend(
                Manifest::parse(&entry.manifest)
                    .map_err(|_| unavailable())?
                    .register(executor, entry.grant.clone()),
            );
        }
        Ok(())
    }

    pub(super) fn local_plugins(&self, edit: Option<&Value>) -> Response {
        self.manage_plugins(edit).unwrap_or_else(|error| {
            json_response(error.status(), &json::error_body(error.message()))
        })
    }

    fn manage_plugins(&self, edit: Option<&Value>) -> Result<Response, SessionError> {
        let path = self.plugin_path().ok_or_else(|| {
            SessionError::new(
                403,
                "plugins require authenticated local tools and a user configuration directory",
            )
        })?;
        self.manage_plugin_catalog(&path, edit)
    }

    fn manage_plugin_catalog(
        &self,
        path: &Path,
        edit: Option<&Value>,
    ) -> Result<Response, SessionError> {
        let mut lock = self.plugins.0.lock().expect("plugin catalog lockable");
        if lock.is_none() {
            *lock = Some(load(path)?);
        }
        let entries = lock.as_mut().unwrap();
        let items = |entries: &[Entry]| -> Vec<Value> {
            entries
                .iter()
                .map(|e| {
                    json!({"manifest":e.manifest,"enabled":e.grant.is_enabled(),
                    "read_directory":e.read_directory})
                })
                .collect()
        };
        let mut result = items(entries);
        if let Some(edit) = edit {
            let operation = edit["action"].as_str().ok_or_else(invalid)?;
            if edit.as_object().is_none_or(|object| {
                object.len()
                    != if operation == "set-read-directory" {
                        3
                    } else {
                        2
                    }
            }) {
                return Err(invalid());
            }
            let mut imported = None;
            let mut read_directory = None;
            let id = if operation == "import" {
                let value = match edit["manifest"].as_str() {
                    Some(text) => nexus_validation::parse_object(text, MAX_MANIFEST_BYTES)
                        .map_err(|_| invalid())?,
                    None => edit["manifest"].clone(),
                };
                let manifest = Manifest::parse(&value).map_err(|_| invalid())?;
                if entries.len() >= MAX_PLUGINS
                    || entries.iter().any(|e| e.manifest["id"] == manifest.id)
                {
                    return Err(SessionError::new(
                        409,
                        "plugin already exists or catalog is full",
                    ));
                }
                result.push(json!({"manifest":value,"enabled":false}));
                imported = Some((value, manifest.tool_count()));
                None
            } else {
                let id = edit["id"].as_str().ok_or_else(invalid)?;
                let index = entries
                    .iter()
                    .position(|e| e.manifest["id"] == id)
                    .ok_or_else(|| SessionError::new(404, "unknown plugin"))?;
                match operation {
                    "enable" => {
                        let entry = &entries[index];
                        if let Some(path) = &entry.read_directory
                            && SandboxedExecutor::plugin_read_directory(path).as_ref().ok()
                                != Some(path)
                        {
                            return Err(SessionError::new(
                                400,
                                "remove or update the unavailable read-only directory before enabling",
                            ));
                        }
                        if !entry.grant.is_enabled()
                            && enabled_tools(entries) + entry.tool_count > MAX_ENABLED_PLUGIN_TOOLS
                        {
                            return Err(SessionError::new(409, OVER_CAPACITY));
                        }
                        result[index]["enabled"] = json!(true);
                    }
                    "disable" => result[index]["enabled"] = json!(false),
                    "set-read-directory"
                        if !entries[index].grant.is_enabled()
                            && entries[index].manifest["version"] == 2 =>
                    {
                        read_directory = match edit.get("directory") {
                            Some(Value::Null) => None,
                            Some(Value::String(path)) => Some(
                                SandboxedExecutor::plugin_read_directory(Path::new(path))
                                    .map_err(|_| SessionError::new(400, "choose an existing, specific, non-sensitive absolute runtime directory"))?,
                            ),
                            _ => return Err(invalid()),
                        };
                        result[index]["read_directory"] = json!(read_directory);
                    }
                    "remove" if !entries[index].grant.is_enabled() => {
                        result.remove(index);
                    }
                    _ => return Err(invalid()),
                }
                Some(index)
            };
            let contents = serde_json::to_vec(&result).map_err(|_| unavailable())?;
            if contents.len() > MAX_CATALOG_BYTES {
                return Err(invalid());
            }
            nexus_config::store::save_sidecar(path, &contents).map_err(|_| unavailable())?;
            match id {
                None => {
                    let (manifest, tool_count) = imported.expect("imported manifest");
                    entries.push(Entry {
                        manifest,
                        tool_count,
                        grant: Arc::new(PluginGrant::new(false)),
                        read_directory: None,
                    });
                }
                Some(index) if operation == "remove" => {
                    entries.remove(index);
                }
                Some(index) if operation == "set-read-directory" => {
                    entries[index].read_directory = read_directory;
                }
                // A fresh grant never reactivates registrations from old sessions.
                Some(index) if operation == "enable" => {
                    if !entries[index].grant.is_enabled() {
                        entries[index].grant = Arc::new(PluginGrant::new(true));
                    }
                }
                Some(index) => entries[index].grant.revoke(),
            }
        }
        let mut inventory = json!({"items":result,
            "read_directory_supported":cfg!(target_os = "macos")});
        if enabled_tools(entries) > MAX_ENABLED_PLUGIN_TOOLS {
            inventory["warning"] = json!(
                "Enabled plugins exceed the session tool limit. Disable some to use plugins in new sessions."
            );
        }
        Ok(json_response(200, &body_json(inventory)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn read_only_directory_requires_a_separate_disabled_plugin_action() {
        let root = std::env::temp_dir().join(format!("nexus-plugin-grant-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let dependency = root.join("runtime");
        std::fs::create_dir(&dependency).unwrap();
        let dependency = dependency.canonicalize().unwrap();
        let path = root.join("plugins.json");
        let executor = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let server = Server::new(executor.handle().clone());
        let edit = |value: Value| server.manage_plugin_catalog(&path, Some(&value));
        let mut manifest = json!({"version":2,"id":"bridge","tools":[{
            "name":"visit","description":"Test","input_schema":{"type":"object"},
            "exec":{"argv":["/usr/bin/true"],"input":"json-stdin"}
        }]});
        manifest["read_directory"] = json!(dependency);
        assert_eq!(
            edit(json!({"action":"import","manifest":manifest}))
                .err()
                .unwrap()
                .status(),
            400
        );
        manifest.as_object_mut().unwrap().remove("read_directory");
        edit(json!({"action":"import","manifest":manifest}))
            .ok()
            .unwrap();
        assert!(load(&path).ok().unwrap()[0].read_directory.is_none());
        let grant =
            |directory| json!({"action":"set-read-directory","id":"bridge","directory":directory});
        assert_eq!(
            edit(grant(json!("/Applications"))).err().unwrap().status(),
            400
        );
        edit(grant(json!(dependency))).ok().unwrap();
        assert_eq!(
            load(&path).ok().unwrap()[0].read_directory.as_ref(),
            Some(&dependency)
        );
        edit(json!({"action":"enable","id":"bridge"})).ok().unwrap();
        assert_eq!(edit(grant(Value::Null)).err().unwrap().status(), 400);
        edit(json!({"action":"disable","id":"bridge"}))
            .ok()
            .unwrap();
        edit(grant(Value::Null)).ok().unwrap();
        assert!(load(&path).ok().unwrap()[0].read_directory.is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn enabling_reserves_session_slots_and_an_old_oversized_catalog_remains_editable() {
        let root =
            std::env::temp_dir().join(format!("nexus-plugin-capacity-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("plugins.json");
        let executor = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut server = Server::new(executor.handle().clone());
        server.set_auth_token(&"a".repeat(64)).unwrap();
        server
            .set_tools_mode(ToolsMode::Development { root: root.clone() })
            .unwrap();
        let manifest = |id: &str, count: usize| {
            let tools: Vec<_> = (0..count)
                .map(|i| json!({"name":format!("echo-{i}"),"description":"Echo","argv":["/bin/echo"]}))
                .collect();
            json!({"version":1,"id":id,"tools":tools})
        };
        let edit = |value: Value| server.manage_plugin_catalog(&path, Some(&value));
        for i in 0..MAX_PLUGINS {
            let id = format!("fixture-{i}");
            edit(json!({"action":"import","manifest":manifest(&id, 1)}))
                .ok()
                .unwrap();
            if i < MAX_ENABLED_PLUGIN_TOOLS {
                edit(json!({"action":"enable","id":id})).ok().unwrap();
            }
        }
        let extra_id = format!("fixture-{MAX_ENABLED_PLUGIN_TOOLS}");
        assert_eq!(
            edit(json!({"action":"enable","id":extra_id}))
                .err()
                .unwrap()
                .status(),
            409
        );
        assert_eq!(
            edit(json!({"action":"import","manifest":manifest("overflow", 1)}))
                .err()
                .unwrap()
                .status(),
            409
        );
        let entries = load(&path).ok().unwrap();
        assert_eq!(entries.len(), MAX_PLUGINS);
        assert_eq!(enabled_tools(&entries), MAX_ENABLED_PLUGIN_TOOLS);
        assert!(!entries[MAX_ENABLED_PLUGIN_TOOLS].grant.is_enabled());
        let (_, tools) = server.session_tools(None).ok().unwrap();
        assert_eq!(
            tools.len() + super::super::exploration::Controls::REGISTRATION_COUNT + 1,
            nexus_core::MAX_TOOL_DEFINITIONS
        );

        // A manually edited over-capacity catalog stays manageable.
        let legacy: Vec<_> = entries
            .iter()
            .take(MAX_ENABLED_PLUGIN_TOOLS + 1)
            .map(|entry| json!({"manifest":entry.manifest,"enabled":true}))
            .collect();
        nexus_config::store::save_sidecar(&path, &serde_json::to_vec(&legacy).unwrap()).unwrap();
        *server.plugins.0.lock().unwrap() = None;
        let reply = server.manage_plugin_catalog(&path, None).ok().unwrap();
        let inventory: Value = serde_json::from_slice(&reply.body).unwrap();
        assert!(
            inventory["warning"]
                .as_str()
                .unwrap()
                .contains("session tool limit")
        );
        assert_eq!(
            server.session_tools(None).ok().unwrap().1.len(),
            LOCAL_TOOL_COUNT
        );
        edit(json!({"action":"disable","id":extra_id}))
            .ok()
            .unwrap();
        assert_eq!(
            server.session_tools(None).ok().unwrap().1.len(),
            LOCAL_TOOL_COUNT + MAX_ENABLED_PLUGIN_TOOLS
        );
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn import_enable_disable_and_restart_preserve_explicit_grants() {
        let root =
            std::env::temp_dir().join(format!("nexus-plugin-catalog-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("plugins.json");
        let executor = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut server = Server::new(executor.handle().clone());
        assert!(server.plugin_path().is_none());
        server.set_auth_token(&"a".repeat(64)).unwrap();
        server
            .set_tools_mode(ToolsMode::Development { root: root.clone() })
            .unwrap();
        let edit = |value| {
            let reply = server
                .manage_plugin_catalog(&path, Some(&value))
                .map_err(|error| error.status())
                .unwrap();
            serde_json::from_slice::<Value>(&reply.body).unwrap()
        };
        let result = edit(
            json!({"action":"import","manifest":{"version":1,"id":"example","tools":[
                {"name":"echo","description":"Echo text","argv":["/bin/echo",{"arg":"text"}]}
            ]}}),
        );
        assert_eq!(result["items"][0]["enabled"], false);
        let duplicate = json!({"action":"import","manifest":r#"{"version":2,"version":1,"id":"example","tools":[]}"#});
        assert_eq!(
            server
                .manage_plugin_catalog(&path, Some(&duplicate))
                .err()
                .unwrap()
                .status(),
            400
        );
        let (_, tools) = server.session_tools(None).map_err(|e| e.message()).unwrap();
        assert!(
            !tools
                .iter()
                .any(|tool| tool.port().describe().id().name() == "plugin_example_echo")
        );
        edit(json!({"action":"enable","id":"example"}));
        let (policy, tools) = server.session_tools(None).map_err(|e| e.message()).unwrap();
        let plugin = tools
            .iter()
            .find(|tool| tool.port().describe().id().name() == "plugin_example_echo")
            .unwrap();
        let call = nexus_core::ToolCall::new(
            nexus_core::RunId::new("run").unwrap(),
            nexus_core::TurnId::new("turn").unwrap(),
            nexus_core::CallId::new("call").unwrap(),
            plugin.port().describe().id().clone(),
            nexus_core::NormalizedArgs::new(r#"{"text":"hello"}"#).unwrap(),
        );
        assert!(
            policy
                .call_requires_approval(&call, &[], plugin.access())
                .unwrap()
        );
        assert_eq!(
            plugin.port().approval_preview(&call).unwrap().as_deref(),
            Some(r#"["/bin/echo","hello"]"#)
        );
        assert!(
            load(&path).map_err(|e| e.message()).unwrap()[0]
                .grant
                .is_enabled()
        );
        let old = server.plugins.0.lock().unwrap().as_ref().unwrap()[0]
            .grant
            .clone();
        edit(json!({"action":"disable","id":"example"}));
        assert!(!old.is_enabled());
        edit(json!({"action":"enable","id":"example"}));
        assert!(!old.is_enabled());
        edit(json!({"action":"disable","id":"example"}));
        edit(json!({"action":"remove","id":"example"}));
        assert!(load(&path).map_err(|e| e.message()).unwrap().is_empty());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
