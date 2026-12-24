use crate::process;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generation {
    pub code: String,
    /// The full ID of the model that answered, not the alias that was asked for.
    pub model: String,
}

pub struct Request<'a> {
    pub system: &'a str,
    pub prompt: &'a str,
    pub model: &'a str,
}

/// Something that writes code. Tests use a fake one.
pub trait Provider {
    fn generate(&self, request: &Request) -> Result<Generation, String>;
}

/// Calls the local Claude Code CLI, with no tools and no user settings.
pub struct ClaudeCli {
    pub program: String,
    pub timeout: Duration,
    /// An existing directory for the files of a call.
    pub dir: PathBuf,
}

impl Provider for ClaudeCli {
    fn generate(&self, request: &Request) -> Result<Generation, String> {
        let schema = json!({
            "type": "object",
            "properties": { "code": { "type": "string" } },
            "required": ["code"]
        });
        let mut cmd = Command::new(&self.program);
        cmd.args(["--print", "--safe-mode", "--strict-mcp-config"])
            .args(["--no-session-persistence", "--output-format", "json"])
            .args(["--tools", "", "--model", request.model])
            .args(["--json-schema", &schema.to_string()])
            .args(["--system-prompt", request.system])
            .current_dir(&self.dir);
        let out = process::run(&mut cmd, &self.dir, request.prompt, self.timeout)?;
        let Some(status) = out.status else {
            return Err(format!("the model did not answer in {:?}", self.timeout));
        };
        read_answer(&out.stdout).map_err(|problem| {
            let detail = out.stderr.trim();
            let exit = if status.success() {
                String::new()
            } else {
                format!(" ({status})")
            };
            if detail.is_empty() {
                format!("{}{exit}: {problem}", self.program)
            } else {
                format!("{}{exit}: {problem}\n{detail}", self.program)
            }
        })
    }
}

fn read_answer(stdout: &str) -> Result<Generation, String> {
    let answer: Value = serde_json::from_str(stdout)
        .map_err(|_| format!("the answer is not JSON: {:?}", first_line(stdout)))?;
    if answer["is_error"].as_bool() == Some(true) {
        let message = answer["result"].as_str().unwrap_or("unknown error");
        return Err(message.to_string());
    }
    let code = answer["structured_output"]["code"]
        .as_str()
        .ok_or("the answer has no code")?;
    // Helper models may appear too; the one that wrote most is the author.
    let model = answer["modelUsage"]
        .as_object()
        .and_then(|m| {
            m.iter()
                .max_by_key(|(_, usage)| usage["outputTokens"].as_u64().unwrap_or(0))
        })
        .map(|(id, _)| id.clone())
        .ok_or("the answer does not name its model")?;
    Ok(Generation {
        code: code.to_string(),
        model,
    })
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_code_and_full_model_id() {
        let answer = r#"{"is_error":false,"structured_output":{"code":"x"},
            "modelUsage":{"small":{"outputTokens":3},"claude-big-1":{"outputTokens":90}}}"#;
        let g = read_answer(answer).unwrap();
        assert_eq!((g.code.as_str(), g.model.as_str()), ("x", "claude-big-1"));
    }

    #[test]
    fn bad_answers_are_explained() {
        let e = |s: &str| read_answer(s).unwrap_err();
        assert!(e("oops\nmore").contains("not JSON: \"oops\""));
        assert!(e(r#"{"is_error":true,"result":"Please run /login"}"#).contains("/login"));
        assert!(e(r#"{"is_error":false,"result":"hi"}"#).contains("no code"));
    }
}
