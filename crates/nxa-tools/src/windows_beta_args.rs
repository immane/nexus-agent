//! The first Windows Beta accepts one explicit invocation shape.

use serde_json::Value;

pub(crate) const POWERSHELL_OPTIONS: [&str; 4] =
    ["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"];

pub(crate) fn validate<'a>(
    args: &'a Value,
    program: &str,
    approved_scope: &str,
) -> Option<[&'a str; 5]> {
    let object = args.as_object()?;
    if object.len() != 1 {
        return None;
    }
    let [image, no_logo, no_profile, non_interactive, command, script] =
        object.get("argv")?.as_array()?.as_slice()
    else {
        return None;
    };
    let supplied = [
        no_logo.as_str()?,
        no_profile.as_str()?,
        non_interactive.as_str()?,
        command.as_str()?,
        script.as_str()?,
    ];
    if image.as_str()? != program
        || supplied[..4] != POWERSHELL_OPTIONS
        || supplied[4].trim().is_empty()
        || supplied[4].chars().any(char::is_control)
    {
        return None;
    }
    // Runtime uses this command scope plus the exact immutable call and
    // separately displays its full JSON preview. Fixed argument slots and
    // a single script make this particular scope unambiguous.
    let scope = format!("command:{program} {}", supplied.join(" "));
    (scope == approved_scope).then_some(supplied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PROGRAM: &str = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    const SCRIPT: &str = "Write-Output 'fixture'";

    fn call(script: &str) -> Value {
        json!({"argv": [PROGRAM, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command", script]})
    }

    fn scope(script: &str) -> String {
        format!(
            "command:{PROGRAM} {} {script}",
            POWERSHELL_OPTIONS.join(" ")
        )
    }

    #[test]
    fn requires_fixed_executable_and_the_exact_approved_command_scope() {
        assert!(validate(&call(SCRIPT), PROGRAM, &scope(SCRIPT)).is_some());
        assert!(validate(&call(SCRIPT), PROGRAM, &scope("different script")).is_none());
        assert!(validate(&call(SCRIPT), "powershell.exe", &scope(SCRIPT)).is_none());
        assert!(validate(&call(SCRIPT), PROGRAM, "tool:host_exec").is_none());
    }

    #[test]
    fn refuses_other_shapes_options_and_controls_even_with_an_approval_label() {
        for script in ["", "  ", "Write-Output 'first'\nWrite-Output 'second'"] {
            assert!(validate(&call(script), PROGRAM, &scope(script)).is_none());
        }
        let mut args = call(SCRIPT);
        args["argv"][2] = json!("-NoExit");
        assert!(validate(&args, PROGRAM, &scope(SCRIPT)).is_none());
        let mut args = call(SCRIPT);
        args["network"] = json!(true);
        assert!(validate(&args, PROGRAM, &scope(SCRIPT)).is_none());
        assert!(validate(&json!({"argv": PROGRAM}), PROGRAM, &scope(SCRIPT)).is_none());
    }
}
