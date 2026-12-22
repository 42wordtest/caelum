//! Live OpenCode evidence. Keep correlation keys only until the turn closes;
//! neither the usage queue nor the exporter needs an event payload or raw ID.
use super::{
    attr, Record, Span,
    Value::{IntValue, StringValue},
};
use opentelemetry_proto::tonic::trace::v1::span::Event;
use serde_json::Value;
use std::collections::BTreeMap;

const LIMIT: usize = 256;

#[derive(Default)]
pub(in crate::telemetry) struct Tracker {
    requests: BTreeMap<String, Request>,
    tools: BTreeMap<String, Tool>,
    evidence: Box<Evidence>,
}

struct Request {
    start: u64,
    first: Option<u64>,
}

#[derive(Default)]
struct Tool {
    start: Option<u64>,
    class: Option<&'static str>,
    background: Option<bool>,
}

#[derive(Clone, Debug, Default)]
pub(in crate::telemetry) struct Evidence {
    requests: i64,
    tool_calls: i64,
    compactions: i64,
    timings: Vec<Timing>,
}

#[derive(Clone, Debug)]
struct Timing {
    start: u64,
    end: u64,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Kind {
    Request {
        first: Option<u64>,
    },
    Tool {
        class: Option<&'static str>,
        success: bool,
        background: Option<bool>,
    },
}

impl Tracker {
    pub(in crate::telemetry) fn finish(self) -> Box<Evidence> {
        self.evidence
    }

    pub(in crate::telemetry) fn observe(&mut self, method: &str, v: &Value) {
        // Workspace already deduplicates event IDs. Count observed starts
        // independently of timing coverage, including after truncation.
        match method {
            "session.step.started" => self.evidence.requests += 1,
            "session.tool.called" => self.evidence.tool_calls += 1,
            "session.compaction.started" => self.evidence.compactions += 1,
            _ => {}
        }
        if self.evidence.timings.len() == LIMIT {
            return;
        }
        if method.starts_with("session.step.") {
            if let Some(id) = key(v["assistantMessageID"].as_str()) {
                self.step(method, id, v);
            }
        } else if method.starts_with("session.tool.") {
            let id = v["id"]
                .as_str()
                .or(v["toolCallID"].as_str())
                .or(v["partID"].as_str());
            if let Some(id) = key(id) {
                self.tool(method, id, v);
            }
        }
    }

    fn step(&mut self, method: &str, id: &str, v: &Value) {
        let at = v["_created"].as_u64();
        match method {
            "session.step.started" if self.requests.len() < LIMIT => {
                if let Some(start) = v["started"].as_u64().or(at) {
                    self.requests
                        .insert(id.into(), Request { start, first: None });
                }
            }
            "session.step.first-token" => {
                if let Some(request) = self.requests.get_mut(id) {
                    request.first = request.first.or(at);
                }
            }
            "session.step.ended" => {
                if let (Some(request), Some(end)) = (self.requests.remove(id), at) {
                    self.evidence.timings.push(Timing {
                        start: request.start,
                        end,
                        kind: Kind::Request {
                            first: request.first,
                        },
                    });
                }
            }
            _ => {}
        }
    }

    fn tool(&mut self, method: &str, id: &str, v: &Value) {
        let at = v["_created"].as_u64();
        let background = v["metadata"]["background"].as_bool();
        let class = v["name"].as_str().or(v["tool"].as_str()).map(tool_class);
        match method {
            "session.tool.input.started" | "session.tool.called" => {
                if self.tools.len() == LIMIT && !self.tools.contains_key(id) {
                    return;
                }
                let tool = self.tools.entry(id.into()).or_default();
                tool.class = class.or(tool.class);
                if method == "session.tool.called" {
                    tool.start = v["started"].as_u64().or(at);
                    tool.background = background.or(v["input"]["background"].as_bool());
                }
            }
            "session.tool.success" | "session.tool.failed" => {
                let (Some(tool), Some(end)) = (self.tools.remove(id), at) else {
                    return;
                };
                if let Some(start) = tool.start {
                    self.evidence.timings.push(Timing {
                        start,
                        end,
                        kind: Kind::Tool {
                            class: tool.class.or(class),
                            success: method == "session.tool.success",
                            background: background.or(tool.background),
                        },
                    });
                }
            }
            _ => {}
        }
    }
}

fn key(id: Option<&str>) -> Option<&str> {
    id.filter(|s| !s.is_empty() && s.len() <= 256)
}

fn tool_class(name: &str) -> &'static str {
    match name {
        "read" | "read_file" => "read",
        "glob" | "grep" | "search" => "search",
        "edit" | "write" | "write_file" | "patch" | "apply_patch" => "edit",
        "bash" | "shell" => "shell",
        "task" | "subagent" => "agent",
        "webfetch" | "websearch" => "network",
        _ => "other",
    }
}

pub(super) fn append(row: &Record, span: &mut Span) {
    // encode already checked that both sums fit in an OTLP IntValue.
    let m = &row.meter;
    if m.input_split {
        span.attributes.extend([
            attr("resonance.fresh_input_tokens", IntValue(m.input as i64)),
            attr("resonance.cache_read_tokens", IntValue(m.read as i64)),
            attr("resonance.cache_write_tokens", IntValue(m.write as i64)),
        ]);
    }
    if m.output_split {
        span.attributes.extend([
            attr("resonance.text_output_tokens", IntValue(m.output as i64)),
            attr("resonance.reasoning_tokens", IntValue(m.reasoning as i64)),
        ]);
    }
    let Some(evidence) = &row.execution else {
        return;
    };
    for (key, count) in [
        ("resonance.requests", evidence.requests),
        ("resonance.tool_calls", evidence.tool_calls),
        ("resonance.compactions", evidence.compactions),
    ] {
        if count > 0 {
            span.attributes.push(attr(key, IntValue(count)));
        }
    }
    span.events = evidence
        .timings
        .iter()
        .filter_map(|t| t.event(span))
        .collect();
    span.events.sort_by_key(|e| e.time_unix_nano);
}

impl Timing {
    fn event(&self, span: &Span) -> Option<Event> {
        let start = self.start.checked_mul(1_000_000)?;
        let end = self.end.checked_mul(1_000_000)?;
        if start < span.start_time_unix_nano || end > span.end_time_unix_nano {
            return None;
        }
        let duration = end.checked_sub(start)? / 1000;
        let mut attributes = vec![attr("resonance.duration_us", IntValue(duration as i64))];
        let name = match self.kind {
            Kind::Request { first } => {
                if let Some(at) = first.filter(|at| (self.start..=self.end).contains(at)) {
                    attributes.push(attr(
                        "resonance.first_token_us",
                        IntValue(((at - self.start) * 1000) as i64),
                    ));
                }
                "request"
            }
            Kind::Tool {
                class,
                success,
                background,
            } => {
                if let Some(class) = class {
                    attributes.push(attr("resonance.class", StringValue(class.into())));
                }
                let outcome = if success { "success" } else { "failure" };
                attributes.push(attr("resonance.outcome", StringValue(outcome.into())));
                if let Some(background) = background {
                    let mode = if background {
                        "background"
                    } else {
                        "foreground"
                    };
                    attributes.push(attr("resonance.mode", StringValue(mode.into())));
                }
                "tool"
            }
        };
        Some(Event {
            name: name.into(),
            time_unix_nano: start,
            attributes,
            ..Default::default()
        })
    }
}
