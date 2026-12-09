use std::fmt::Write;
use std::time::{Duration, SystemTime};

use axle_run::Notice;
use serde_json::{Value, json};
use ureq::Agent;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
const SERVICE: &str = "axle";
const INTERNAL: u8 = 1;
const ERROR: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attribute {
    Text(String),
    Number(u64),
    Flag(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub name: String,
    pub start: SystemTime,
    pub end: SystemTime,
    pub failed: bool,
    pub attributes: Vec<(&'static str, Attribute)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exporter {
    pub endpoint: String,
    pub headers: Vec<(String, String)>,
    pub resource: Vec<(String, String)>,
    pub timeout: Duration,
}

fn chosen(variable: &impl Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    variable(&format!("OTEL_EXPORTER_OTLP_TRACES_{name}"))
        .or_else(|| variable(&format!("OTEL_EXPORTER_OTLP_{name}")))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut place = 0;
    while place < bytes.len() {
        let hex = bytes
            .get(place + 1..place + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[place], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                place += 3;
            }
            (byte, _) => {
                out.push(byte);
                place += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn pairs(text: &str) -> Vec<(String, String)> {
    text.split(',')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (decoded(key.trim()), decoded(value.trim())))
        .filter(|(key, _)| !key.is_empty())
        .collect()
}

impl Exporter {
    pub fn from_env(variable: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, Notice> {
        let off = |name: &str, value: &str| {
            variable(name).is_some_and(|found| found.trim().eq_ignore_ascii_case(value))
        };
        if off("OTEL_SDK_DISABLED", "true") || off("OTEL_TRACES_EXPORTER", "none") {
            return Ok(None);
        }
        let endpoint = match variable("OTEL_EXPORTER_OTLP_TRACES_ENDPOINT")
            .filter(|value| !value.trim().is_empty())
        {
            Some(endpoint) => endpoint.trim().to_owned(),
            None => match variable("OTEL_EXPORTER_OTLP_ENDPOINT")
                .filter(|value| !value.trim().is_empty())
            {
                Some(base) => format!("{}/v1/traces", base.trim().trim_end_matches('/')),
                None => return Ok(None),
            },
        };
        if let Some(protocol) = chosen(&variable, "PROTOCOL")
            && protocol != "http/json"
            && protocol != "http/protobuf"
        {
            return Err(Notice {
                code: "telemetry-protocol-unsupported",
                message: format!(
                    "Axle sends traces over HTTP, but the OpenTelemetry protocol is {protocol}, so it sent none"
                ),
                hint: "Point OTEL_EXPORTER_OTLP_ENDPOINT at the collector's HTTP port, usually 4318, and set OTEL_EXPORTER_OTLP_PROTOCOL to http/json.".to_owned(),
            });
        }
        let mut headers =
            variable("OTEL_EXPORTER_OTLP_HEADERS").map_or_default(|text| pairs(&text));
        for (name, value) in
            variable("OTEL_EXPORTER_OTLP_TRACES_HEADERS").map_or_default(|text| pairs(&text))
        {
            headers.retain(|(found, _)| !found.eq_ignore_ascii_case(&name));
            headers.push((name, value));
        }
        let mut resource = variable("OTEL_RESOURCE_ATTRIBUTES").map_or_default(|text| pairs(&text));
        let service = variable("OTEL_SERVICE_NAME")
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                resource
                    .iter()
                    .find(|(key, _)| key == "service.name")
                    .map(|(_, value)| value.clone())
            })
            .unwrap_or_else(|| SERVICE.to_owned());
        resource.retain(|(key, _)| key != "service.name");
        resource.insert(0, ("service.name".to_owned(), service));
        let timeout = chosen(&variable, "TIMEOUT")
            .and_then(|text| text.parse::<u64>().ok())
            .filter(|milliseconds| *milliseconds > 0)
            .map_or(DEFAULT_TIMEOUT, Duration::from_millis);
        Ok(Some(Self {
            endpoint,
            headers,
            resource,
            timeout,
        }))
    }

    #[must_use]
    pub fn body(&self, run: &Span, tasks: &[Span], random: &mut impl FnMut(&mut [u8])) -> Value {
        let trace = hex(random, 16);
        let parent = hex(random, 8);
        let mut spans = vec![span(run, &trace, &parent, None)];
        spans.extend(
            tasks
                .iter()
                .map(|task| span(task, &trace, &hex(random, 8), Some(&parent))),
        );
        let resource: Vec<Value> = self
            .resource
            .iter()
            .map(|(key, value)| attribute(key, &Attribute::Text(value.clone())))
            .collect();
        json!({
            "resourceSpans": [{
                "resource": { "attributes": resource },
                "scopeSpans": [{
                    "scope": { "name": "axle", "version": env!("CARGO_PKG_VERSION") },
                    "spans": spans,
                }],
            }],
        })
    }

    pub fn send(&self, body: &Value) -> Result<(), Notice> {
        let agent: Agent = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(self.timeout))
            .tls_config(axle_cache::tls())
            .user_agent(concat!("axle/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let mut request = agent
            .post(&self.endpoint)
            .header("content-type", "application/json");
        for (name, value) in &self.headers {
            request = request.header(name, value);
        }
        let failed = |reason: String| {
            Notice {
            code: "telemetry-not-sent",
            message: format!(
                "Axle couldn't send the run's trace to {}: {reason}",
                self.endpoint
            ),
            hint: "Check OTEL_EXPORTER_OTLP_ENDPOINT, the headers in OTEL_EXPORTER_OTLP_HEADERS, and that the collector is running. The tasks' results aren't affected.".to_owned(),
        }
        };
        match request.send(body.to_string()) {
            Ok(response) if response.status().is_success() => Ok(()),
            Ok(response) => Err(failed(format!(
                "the collector answered {}",
                response.status()
            ))),
            Err(error) => Err(failed(error.to_string())),
        }
    }
}

fn hex(random: &mut impl FnMut(&mut [u8]), length: usize) -> String {
    let mut bytes = vec![0; length];
    random(&mut bytes);
    if bytes.iter().all(|byte| *byte == 0) {
        bytes[length - 1] = 1;
    }
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

fn nanoseconds(time: SystemTime) -> String {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .to_string()
}

fn attribute(key: &str, value: &Attribute) -> Value {
    let value = match value {
        Attribute::Text(text) => json!({ "stringValue": text }),
        Attribute::Number(number) => json!({ "intValue": number.to_string() }),
        Attribute::Flag(flag) => json!({ "boolValue": flag }),
    };
    json!({ "key": key, "value": value })
}

fn span(span: &Span, trace: &str, id: &str, parent: Option<&str>) -> Value {
    let mut value = json!({
        "traceId": trace,
        "spanId": id,
        "name": span.name,
        "kind": INTERNAL,
        "startTimeUnixNano": nanoseconds(span.start),
        "endTimeUnixNano": nanoseconds(span.end),
        "attributes": span
            .attributes
            .iter()
            .map(|(key, value)| attribute(key, value))
            .collect::<Vec<_>>(),
    });
    if let Some(parent) = parent {
        value["parentSpanId"] = json!(parent);
    }
    if span.failed {
        value["status"] = json!({ "code": ERROR });
    }
    value
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::{Duration, SystemTime};

    use super::{Attribute, Exporter, Span};

    fn exporter(variables: &[(&str, &str)]) -> Result<Option<Exporter>, String> {
        let variables: HashMap<String, String> = variables
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        Exporter::from_env(|name| variables.get(name).cloned()).map_err(|notice| notice.message)
    }

    #[test]
    fn sends_nothing_without_an_endpoint_or_when_turned_off() {
        assert_eq!(exporter(&[]), Ok(None));
        let endpoint = ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318");
        assert_eq!(
            exporter(&[endpoint, ("OTEL_SDK_DISABLED", "true")]),
            Ok(None)
        );
        assert_eq!(
            exporter(&[endpoint, ("OTEL_TRACES_EXPORTER", "none")]),
            Ok(None)
        );
    }

    #[test]
    fn reads_the_standard_variables() {
        let found = exporter(&[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "https://collector:4318/"),
            (
                "OTEL_EXPORTER_OTLP_HEADERS",
                "x-team=web,authorization=Bearer%20one",
            ),
            (
                "OTEL_EXPORTER_OTLP_TRACES_HEADERS",
                "Authorization=Bearer%20two",
            ),
            ("OTEL_EXPORTER_OTLP_TIMEOUT", "2500"),
            (
                "OTEL_RESOURCE_ATTRIBUTES",
                "service.name=ci,deployment.environment=ci",
            ),
        ])
        .expect("the variables are valid")
        .expect("an endpoint is set");
        assert_eq!(found.endpoint, "https://collector:4318/v1/traces");
        assert_eq!(
            found.headers,
            [
                ("x-team".to_owned(), "web".to_owned()),
                ("Authorization".to_owned(), "Bearer two".to_owned())
            ]
        );
        assert_eq!(found.timeout, Duration::from_millis(2500));
        assert_eq!(
            found.resource,
            [
                ("service.name".to_owned(), "ci".to_owned()),
                ("deployment.environment".to_owned(), "ci".to_owned())
            ]
        );
        let traces = exporter(&[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "https://ignored"),
            (
                "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT",
                "https://traces.example/otlp",
            ),
            ("OTEL_SERVICE_NAME", "builds"),
        ])
        .expect("the variables are valid")
        .expect("an endpoint is set");
        assert_eq!(traces.endpoint, "https://traces.example/otlp");
        assert_eq!(
            traces.resource,
            [("service.name".to_owned(), "builds".to_owned())]
        );
    }

    #[test]
    fn refuses_grpc() {
        let refused = exporter(&[
            ("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4317"),
            ("OTEL_EXPORTER_OTLP_PROTOCOL", "grpc"),
        ])
        .expect_err("gRPC isn't sent");
        assert!(
            refused.contains("the OpenTelemetry protocol is grpc"),
            "{refused}"
        );
    }

    #[test]
    fn makes_a_trace_with_a_span_for_the_run_and_each_task() {
        let found = exporter(&[("OTEL_EXPORTER_OTLP_ENDPOINT", "http://collector:4318")])
            .expect("the variables are valid")
            .expect("an endpoint is set");
        let at = |seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let run = Span {
            name: "axle run build".to_owned(),
            start: at(10),
            end: at(14),
            failed: true,
            attributes: vec![("axle.tasks", Attribute::Number(1))],
        };
        let task = Span {
            name: "web#build".to_owned(),
            start: at(11),
            end: at(13),
            failed: false,
            attributes: vec![
                ("axle.status", Attribute::Text("cached".to_owned())),
                ("axle.cache.hit", Attribute::Flag(true)),
            ],
        };
        let mut next = 0_u8;
        let body = found.body(&run, &[task], &mut |bytes: &mut [u8]| {
            next += 1;
            bytes.fill(next);
        });
        let spans = &body["resourceSpans"][0]["scopeSpans"][0]["spans"];
        assert_eq!(spans[0]["traceId"], "01".repeat(16));
        assert_eq!(spans[0]["spanId"], "02".repeat(8));
        assert_eq!(spans[0]["status"]["code"], 2);
        assert_eq!(spans[0]["startTimeUnixNano"], "10000000000");
        assert_eq!(spans[1]["parentSpanId"], "02".repeat(8));
        assert_eq!(spans[1]["spanId"], "03".repeat(8));
        assert_eq!(spans[1]["name"], "web#build");
        assert!(spans[1].get("status").is_none());
        assert_eq!(
            spans[1]["attributes"][1],
            serde_json::json!({ "key": "axle.cache.hit", "value": { "boolValue": true } })
        );
        assert_eq!(
            body["resourceSpans"][0]["resource"]["attributes"][0]["value"]["stringValue"],
            "axle"
        );
    }
}
