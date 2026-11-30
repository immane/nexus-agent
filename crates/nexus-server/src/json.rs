//! JSON encoding for the loopback API.
//!
//! Enum names use the Rust `Debug` forms and are NOT a stable contract.
//! All diagnostics are static; rejected or untrusted text is never echoed,
//! so free-form model/tool content crosses only inside the event stream
//! fields the runtime already bounded and the policy already admitted.

use nexus_core::{
    AgentError, ApprovalNotice, CommandReply, EventPayload, ModelContextItem, OutcomeSummary,
    RunEvent, RunFinished, RunLifecycle, Snapshot, SourceRecord, ToolOutcome, Usage,
};
use serde_json::{Value, json};

/// Lowercase wire name for a terminal execution outcome.
#[must_use]
pub fn health_json() -> Value {
    serde_json::json!({ "status": "ok", "scope": "loopback test-only demo" })
}

/// Lowercase wire name for a terminal execution outcome.
#[must_use]
pub fn outcome_name(outcome: nexus_core::RunOutcome) -> &'static str {
    match outcome {
        nexus_core::RunOutcome::Completed => "completed",
        nexus_core::RunOutcome::Failed => "failed",
        nexus_core::RunOutcome::Refused => "refused",
        nexus_core::RunOutcome::Cancelled => "cancelled",
        nexus_core::RunOutcome::LimitReached => "limit-reached",
    }
}

/// HTTP status for a runtime reply: acceptance succeeds, `Busy` and settled
/// targets conflict, unknown targets are missing, rejections are bad input.
#[must_use]
pub fn reply_status(reply: CommandReply) -> u16 {
    match reply {
        CommandReply::Accepted => 200,
        CommandReply::Busy | CommandReply::AlreadyFinalized => 409,
        CommandReply::Rejected => 400,
        CommandReply::StaleOrUnknownTarget => 404,
    }
}

/// Lowercase wire name for a reply, for machine-readable bodies.
#[must_use]
pub fn reply_name(reply: CommandReply) -> &'static str {
    match reply {
        CommandReply::Accepted => "accepted",
        CommandReply::Busy => "busy",
        CommandReply::Rejected => "rejected",
        CommandReply::StaleOrUnknownTarget => "stale-or-unknown-target",
        CommandReply::AlreadyFinalized => "already-finalized",
    }
}

/// Encodes a typed execution error as category plus retry guidance. The
/// message is static by construction (the core marker net rejects anything
/// else), so it is safe to carry.
#[must_use]
pub fn error_json(error: &AgentError) -> Value {
    json!({
        "category": format!("{:?}", error.category()),
        "retry": format!("{:?}", error.retry()),
        "message": error.message(),
    })
}

/// Encodes usage counters; unknown stays `null`, never zero.
#[must_use]
pub fn usage_json(usage: &Usage) -> Value {
    json!({
        "input": usage.input_tokens(),
        "output": usage.output_tokens(),
        "cache_read": usage.cache_read_input_tokens(),
        "cache_write": usage.cache_write_input_tokens(),
        "finality": format!("{:?}", usage.finality()),
    })
}

/// Encodes a recorded tool outcome with its truncation flag.
#[must_use]
pub fn outcome_json(outcome: &ToolOutcome) -> Value {
    json!({
        "status": format!("{:?}", outcome.status()),
        "effect": format!("{:?}", outcome.effect()),
        "evidence": format!("{:?}", outcome.evidence()),
        "content": outcome.content(),
        "truncated": outcome.is_truncated(),
    })
}

/// Encodes a terminal record with its typed error, if any.
#[must_use]
pub fn finished_json(finished: &RunFinished) -> Value {
    json!({
        "outcome": outcome_name(finished.outcome()),
        "persistence": format!("{:?}", finished.persistence()),
        "error": finished.error().map(error_json),
    })
}

/// Encodes an approval notice: the exact identity a decision must bind,
// plus the pre-redacted safe text the runtime published.
#[must_use]
pub fn notice_json(notice: &ApprovalNotice) -> Value {
    let mut value = json!({
        "approval": notice.approval.as_str(),
        "call": notice.call.as_str(),
        "summary": notice.summary,
        "scope": notice.scope_summary,
        "args_preview": notice.args_preview,
        "session_directory": notice.session_directory,
    });
    if notice.run_tool {
        value["run_tool"] = json!(true);
    }
    value
}

/// Encodes one run event. `terminal` is true only for the run's terminal
/// outcome; clients close their stream on it.
#[must_use]
pub fn event_json(event: &RunEvent) -> Value {
    let payload = event.payload();
    let (kind, detail) = match payload {
        EventPayload::RunStarted { request } => {
            ("run-started", json!({ "request": request.as_str() }))
        }
        EventPayload::UserSteered { request, text } => (
            "user-steered",
            json!({ "id": request.as_str(), "text": text }),
        ),
        EventPayload::ChildDelivered(result) => ("child-completion", child_result_json(result)),
        EventPayload::AssistantTextDelta(fragment) => (
            "assistant-text",
            json!({ "turn": fragment.turn.as_str(), "item": fragment.item_key, "text": fragment.text }),
        ),
        EventPayload::AssistantReasoningDelta(fragment) => (
            "assistant-reasoning",
            json!({ "turn": fragment.turn.as_str(), "item": fragment.item_key, "text": fragment.text }),
        ),
        EventPayload::ContextReduced {
            method,
            removed_items,
            retained_items,
            item_limit,
            retained_bytes,
            byte_limit,
        } => (
            "context-reduced",
            json!({
                "removed_items": removed_items,
                "method": method.as_str(),
                "retained_items": retained_items,
                "item_limit": item_limit,
                "retained_bytes": retained_bytes,
                "byte_limit": byte_limit,
                "summarized": false,
            }),
        ),
        EventPayload::ModelRequestStarted {
            turn,
            purpose,
            estimated_input_tokens,
            raw_estimated_input_tokens,
            estimate_scale_millis,
            context_window_tokens,
            context_trigger_percent,
            context_target_percent,
            compaction_strategy,
            max_output_tokens,
            projected_tool_outputs,
        } => (
            "model-request-started",
            json!({
                "turn": turn.as_str(),
                "purpose": match purpose {
                    nexus_core::ModelRequestPurpose::Task => "task",
                    nexus_core::ModelRequestPurpose::Summary => "summary",
                },
                "estimated_input_tokens": estimated_input_tokens,
                "raw_estimated_input_tokens": raw_estimated_input_tokens,
                "estimate_scale_millis": estimate_scale_millis,
                "context_window_tokens": context_window_tokens,
                "context_trigger_percent": context_trigger_percent,
                "context_target_percent": context_target_percent,
                "compaction_strategy": match compaction_strategy {
                    nexus_core::ContextCompactionStrategy::Summarize => "summarize",
                    nexus_core::ContextCompactionStrategy::Truncate => "truncate",
                },
                "max_output_tokens": max_output_tokens,
                "projected_tool_outputs": projected_tool_outputs,
            }),
        ),
        EventPayload::ModelRequestFinished {
            turn,
            response_validated,
        } => (
            "model-request-finished",
            json!({ "turn": turn.as_str(), "response_validated": response_validated }),
        ),
        EventPayload::ModelResponseDiscarded { turn } => {
            ("model-response-discarded", json!({ "turn": turn.as_str() }))
        }
        EventPayload::ToolCallPreview { item_key } => {
            ("tool-call-preview", json!({ "item": item_key }))
        }
        EventPayload::ApprovalRequired(notice) => ("approval-required", notice_json(notice)),
        EventPayload::ToolStarted(info) => (
            "tool-started",
            json!({
                "call": info.call.as_str(),
                "tool": info.tool.name(),
                "revision": info.tool.revision(),
                "args_preview": info.args_preview,
            }),
        ),
        EventPayload::ToolOutput(progress) => (
            "tool-output",
            json!({ "call": progress.call.as_str(), "preview": progress.preview, "truncated": progress.truncated }),
        ),
        EventPayload::ToolFinished(info) => (
            "tool-finished",
            json!({ "call": info.call.as_str(), "outcome": outcome_json(&info.outcome) }),
        ),
        EventPayload::UsageUpdated(usage) => ("usage", usage_json(usage)),
        EventPayload::RunFinished(finished) => ("run-finished", finished_json(finished)),
    };
    json!({
        "seq": event.seq(),
        "run": event.run().as_str(),
        "kind": kind,
        "terminal": event.is_terminal(),
        "detail": detail,
    })
}

/// Encodes one durable source record for historical display. Reasoning text is
/// never exposed; tool arguments and outcomes are the bounded values already
/// accepted by the runtime.
#[must_use]
pub fn history_item_json(record: &SourceRecord) -> Value {
    let base = |kind: &str| {
        json!({
            "kind": kind,
            "sequence": record.sequence(),
            "run": record.run().as_str(),
        })
    };
    match record.item() {
        ModelContextItem::UserText(text) => {
            let mut value = base("user");
            value["text"] = Value::String(text.as_str().to_owned());
            value
        }
        ModelContextItem::UserImage { text, images } => {
            let mut value = base("user");
            let mut text = text
                .as_ref()
                .map_or_else(String::new, |text| text.as_str().to_owned());
            for image in images {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&format!("[Image attachment: {}]", image.mime()));
            }
            value["text"] = Value::String(text);
            value
        }
        ModelContextItem::ChildCompletion(result) => {
            let mut value = base("child-completion");
            if let (Some(value), Value::Object(result)) =
                (value.as_object_mut(), child_result_json(result))
            {
                value.extend(result);
            }
            value
        }
        ModelContextItem::AssistantText { text, .. } => {
            let mut value = base("assistant");
            value["text"] = Value::String(text.as_str().to_owned());
            value
        }
        ModelContextItem::AssistantCall { call, .. } => {
            let mut value = base("tool-call");
            value["call"] = Value::String(call.call().as_str().to_owned());
            value["tool"] = Value::String(call.tool().name().to_owned());
            value["args"] = Value::String(call.args().as_str().to_owned());
            value
        }
        ModelContextItem::AssistantDeniedCall {
            call, candidate, ..
        } => {
            let mut value = base("tool-denied");
            value["call"] = Value::String(call.as_str().to_owned());
            value["tool"] = Value::String(candidate.tool_name().to_owned());
            value["args"] = Value::String(candidate.arguments_json().to_owned());
            value
        }
        ModelContextItem::AssistantReasoning { .. } => base("reasoning"),
        ModelContextItem::ToolResult {
            call,
            tool,
            outcome,
            ..
        } => {
            let mut value = base("tool-result");
            value["call"] = Value::String(call.as_str().to_owned());
            value["tool"] = Value::String(tool.name().to_owned());
            value["status"] = Value::String(format!("{:?}", outcome.status()));
            value["effect"] = Value::String(format!("{:?}", outcome.effect()));
            value["evidence"] = Value::String(format!("{:?}", outcome.evidence()));
            value["content"] = Value::String(outcome.content().to_owned());
            value["truncated"] = Value::Bool(outcome.is_truncated());
            value
        }
    }
}

fn child_result_json(result: &nexus_core::provider::ChildCompletion) -> Value {
    let mut value = json!({
        "parent_run": result.parent().as_str(), "job_id": result.job().as_str(),
        "status": result.status().as_str(), "text": result.text(),
        "truncated": result.truncated(),
    });
    if let Some(usage) = result.usage() {
        value["input_tokens"] = json!(usage.input_tokens());
        value["output_tokens"] = json!(usage.output_tokens());
    }
    value
}

/// Encodes a bounded snapshot: lifecycle, last sequence, pending approval
/// identities, and known outcome summaries. Never a replay log.
#[must_use]
pub fn snapshot_json(snapshot: &Snapshot) -> Value {
    let (lifecycle, outcome) = match snapshot.lifecycle() {
        RunLifecycle::Active => ("active", Value::Null),
        RunLifecycle::Finalized(finished) => (
            "finalized",
            Value::String(outcome_name(finished).to_owned()),
        ),
    };
    json!({
        "run": snapshot.run().as_str(),
        "lifecycle": lifecycle,
        "outcome": outcome,
        "last_sequence": snapshot.last_sequence(),
        "pending_approvals": snapshot.pending_approvals().iter().map(|id| id.as_str()).collect::<Vec<_>>(),
        "known_outcomes": snapshot.known_outcomes().iter().map(outcome_summary_json).collect::<Vec<_>>(),
        "content_truncated": snapshot.is_content_truncated(),
    })
}

/// Encodes one known outcome summary from a snapshot.
#[must_use]
pub fn outcome_summary_json(summary: &OutcomeSummary) -> Value {
    json!({
        "call": summary.call.as_str(),
        "status": format!("{:?}", summary.status),
        "effect": format!("{:?}", summary.effect),
        "evidence": format!("{:?}", summary.evidence),
    })
}

/// Builds a static client-error body.
#[must_use]
pub fn error_body(message: &'static str) -> Vec<u8> {
    serde_json::to_vec(&json!({ "error": message })).expect("static error body encodes")
}
