use std::io::{self, BufRead, Write};

use crate::json::Json;

const PARSE_ERROR: i32 = -32_700;
const INVALID_REQUEST: i32 = -32_600;
const METHOD_NOT_FOUND: i32 = -32_601;
const FAILED: i32 = -32_000;

pub(crate) type Answer = Option<Result<Json, String>>;

fn error(id: Json, code: i32, message: String) -> Json {
    Json::object([
        ("jsonrpc", "2.0".into()),
        ("id", id),
        (
            "error",
            Json::object([
                ("code", Json::Number(code.to_string())),
                ("message", message.into()),
            ]),
        ),
    ])
}

pub(crate) fn serve(
    input: impl BufRead,
    mut output: impl Write,
    mut handle: impl FnMut(&str, &Json) -> Answer,
) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match Json::parse(&line) {
            Err(_) => error(Json::Null, PARSE_ERROR, "the line is not JSON".to_owned()),
            Ok(message @ Json::Object(_)) => {
                let method = message.get("method").and_then(Json::as_str);
                if method == Some("exit") {
                    return Ok(());
                }
                let Some(id) = message.get("id").cloned() else {
                    continue;
                };
                let params = message.get("params").unwrap_or(&Json::Null);
                match method.and_then(|method| handle(method, params)) {
                    None => error(
                        id,
                        METHOD_NOT_FOUND,
                        format!("the plugin can't answer {}", method.unwrap_or("that")),
                    ),
                    Some(Ok(result)) => {
                        Json::object([("jsonrpc", "2.0".into()), ("id", id), ("result", result)])
                    }
                    Some(Err(message)) => error(id, FAILED, message),
                }
            }
            Ok(_) => error(
                Json::Null,
                INVALID_REQUEST,
                "the message is not an object".to_owned(),
            ),
        };
        writeln!(output, "{answer}")?;
        output.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::serve;

    fn answers(input: &str) -> Vec<String> {
        let mut output = Vec::new();
        serve(
            input.as_bytes(),
            &mut output,
            |method, params| match method {
                "echo" => Some(Ok(params.clone())),
                "fail" => Some(Err("it broke".to_owned())),
                _ => None,
            },
        )
        .expect("served");
        String::from_utf8(output)
            .expect("UTF-8")
            .lines()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn answers_each_request_on_its_own_line() {
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"echo\",\"params\":[\"é\"]}\n",
            "\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"echo\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":\"two\",\"method\":\"fail\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"dependencies\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":[\"echo\"]}\n",
            "[1,2]\n",
            "not json\n",
            "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":5,\"method\":\"echo\"}\n",
        );
        assert_eq!(
            answers(input),
            [
                r#"{"id":1,"jsonrpc":"2.0","result":["é"]}"#,
                r#"{"error":{"code":-32000,"message":"it broke"},"id":"two","jsonrpc":"2.0"}"#,
                r#"{"error":{"code":-32601,"message":"the plugin can't answer dependencies"},"id":3,"jsonrpc":"2.0"}"#,
                r#"{"error":{"code":-32601,"message":"the plugin can't answer that"},"id":4,"jsonrpc":"2.0"}"#,
                r#"{"error":{"code":-32600,"message":"the message is not an object"},"id":null,"jsonrpc":"2.0"}"#,
                r#"{"error":{"code":-32700,"message":"the line is not JSON"},"id":null,"jsonrpc":"2.0"}"#,
            ]
        );
    }
}
