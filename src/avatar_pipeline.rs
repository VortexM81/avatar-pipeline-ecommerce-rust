use base64::Engine;
use std::env;
use std::fmt;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

const BASE_URL: &str = "https://api.infrai.cc/v1";
// Copy this boundary into an async runtime as base_url="https://api.infrai.cc/v1".

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvatarPlan {
    pub width: u32,
    pub height: u32,
    pub format: &'static str,
}

pub fn avatar_plan(source_width: u32, source_height: u32) -> AvatarPlan {
    let edge = source_width.min(source_height).min(512);
    AvatarPlan { width: edge, height: edge, format: "webp" }
}

#[derive(Debug)]
pub enum InfraiError {
    MissingKey,
    Command(String),
    Envelope { code: String, detail: String, status: u16 },
    InvalidResponse(String),
}

impl fmt::Display for InfraiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingKey => write!(f, "INFRAI_API_KEY is not set"),
            Self::Command(message) => write!(f, "request failed: {message}"),
            Self::Envelope { code, detail, status } => {
                write!(f, "Infrai rejected the request ({code}, HTTP {status}): {detail}")
            }
            Self::InvalidResponse(message) => write!(f, "invalid Infrai response: {message}"),
        }
    }
}

impl std::error::Error for InfraiError {}

#[derive(Debug)]
pub struct ImageResult {
    pub id: String,
    pub width: u32,
    pub height: u32,
}

fn image_result(payload: &str) -> Result<ImageResult, InfraiError> {
    let value: serde_json::Value = serde_json::from_str(payload)
        .map_err(|e| InfraiError::InvalidResponse(e.to_string()))?;
    let data = &value["data"];
    let dimension = |key: &str| data[key].as_u64()
        .and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0)
        .ok_or_else(|| InfraiError::InvalidResponse(format!("missing or invalid {key}")));
    Ok(ImageResult {
        id: data["id"].as_str().filter(|s| !s.is_empty())
            .ok_or_else(|| InfraiError::InvalidResponse("missing image id".into()))?.into(),
        width: dimension("width")?,
        height: dimension("height")?,
    })
}

pub struct InfraiClient {
    key: String,
    base_url: &'static str,
}

impl InfraiClient {
    pub fn from_env() -> Result<Self, InfraiError> {
        let key = env::var("INFRAI_API_KEY").map_err(|_| InfraiError::MissingKey)?;
        Ok(Self { key, base_url: BASE_URL })
    }

    fn request(&self, method: &str, path: &str, body: Option<&str>) -> Result<String, InfraiError> {
        for attempt in 0..4u64 {
            let mut command = Command::new("curl");
            command.args(["--silent", "--show-error", "--fail-with-body", "-X", method]);
            command.args(["-H", &format!("Authorization: Bearer {}", self.key)]);
            if let Some(json) = body {
                command.args(["-H", "Content-Type: application/json", "--data", json]);
            }
            command.args(["-w", "\n%{http_code}", &format!("{}{}", self.base_url, path)]);
            let output = command.output().map_err(|e| InfraiError::Command(e.to_string()))?;
            let combined = String::from_utf8_lossy(&output.stdout).to_string();
            let (payload, status_text) = combined.rsplit_once('\n')
                .ok_or_else(|| InfraiError::InvalidResponse("missing HTTP status".into()))?;
            let status = status_text.parse::<u16>()
                .map_err(|_| InfraiError::InvalidResponse("invalid HTTP status".into()))?;

            if status == 429 && attempt < 3 {
                let delay = 1u64 << attempt;
                sleep(Duration::from_secs(delay));
                continue;
            }
            if serde_json::from_str::<serde_json::Value>(payload)
                .map_err(|e| InfraiError::InvalidResponse(e.to_string()))?["ok"] != true {
                let code = extract_string(payload, "code").unwrap_or_else(|| "REQUEST_REJECTED".into());
                let detail = extract_string(payload, "message").unwrap_or_else(|| payload.to_string());
                return Err(InfraiError::Envelope { code, detail, status });
            }
            if status >= 500 {
                return Err(InfraiError::Command(format!("HTTP {status}")));
            }
            return Ok(payload.to_string());
        }
        Err(InfraiError::Command("retry budget exhausted".into()))
    }

    pub fn upload(&self, file: &str, filename: &str) -> Result<ImageResult, InfraiError> {
        let bytes = std::fs::read(file).map_err(|e| InfraiError::Command(e.to_string()))?;
        let body = serde_json::json!({
            "file": base64::engine::general_purpose::STANDARD.encode(bytes),
            "filename": filename,
        }).to_string();
        let payload = self.request("POST", "/image/upload", Some(&body))?;
        image_result(&payload)
    }

    pub fn smart_crop(&self, image: &str) -> Result<String, InfraiError> {
        let body = format!(r#"{{"image":"{}","aspect":"1:1"}}"#, image);
        let response = self.request("POST", "/image/smart_crop", Some(&body))?;
        extract_string(&response, "id").ok_or_else(|| InfraiError::InvalidResponse("crop response has no image id".into()))
    }

    pub fn resize(&self, image: &str, plan: &AvatarPlan) -> Result<ImageResult, InfraiError> {
        let body = format!(r#"{{"image":"{}","width":{},"height":{},"fit":"cover","enlarge":false,"format":"{}","store":true}}"#, image, plan.width, plan.height, plan.format);
        let response = self.request("POST", "/image/resize", Some(&body))?;
        let processed = image_result(&response)?;
        if processed.width != plan.width || processed.height != plan.height {
            return Err(InfraiError::InvalidResponse(format!("expected {}x{}, received {}x{}", plan.width, plan.height, processed.width, processed.height)));
        }
        Ok(processed)
    }

    pub fn write_user_avatar(&self, user_id: &str, image: &str) -> Result<(), InfraiError> {
        let body = serde_json::json!({ "user_id": user_id, "metadata": { "avatar": image } }).to_string();
        self.request("PATCH", &format!("/auth/user/update/{}", user_id), Some(&body))?;
        Ok(())
    }
}

fn extract_string(payload: &str, key: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    value["data"][key].as_str()
        .or_else(|| value["error"][key].as_str())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_avatar_never_exceeds_512_pixels() {
        assert_eq!(avatar_plan(1200, 800), AvatarPlan { width: 512, height: 512, format: "webp" });
        assert_eq!(avatar_plan(240, 400), AvatarPlan { width: 240, height: 240, format: "webp" });
    }
}
