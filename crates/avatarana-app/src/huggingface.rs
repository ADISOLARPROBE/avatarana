use avatarana_domain::DomainError;
use avatarana_http::HttpClient;
use avatarana_security::{sanitize_filename, validate_public_url};
use serde::{Deserialize, Serialize};
use url::Url;

const DEFAULT_HF_BASE: &str = "https://huggingface.co";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HfModelFile {
    pub path: String,
    pub size: u64,
    pub sha256: Option<String>,
    pub download_url: String,
    pub is_gguf: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HfModelInfo {
    pub repo_id: String,
    pub revision: String,
    pub mirror_base: String,
    pub files: Vec<HfModelFile>,
}

#[derive(Debug, Deserialize)]
struct HfTreeItem {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    size: Option<u64>,
    lfs: Option<HfLfsInfo>,
}

#[derive(Debug, Deserialize)]
struct HfLfsInfo {
    oid: String,
    size: Option<u64>,
}

/// Resolves an `owner/model` slug or Hugging Face URL into `(repo_id, mirror_base)`.
pub fn parse_hf_repo_input(
    input: &str,
    mirror_override: Option<&str>,
) -> Result<(String, String), DomainError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation(
            "Hugging Face repository or URL cannot be empty".into(),
        ));
    }

    let mut base = match mirror_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(m) => {
            let parsed = validate_public_url(m)?;
            format!("{}://{}", parsed.scheme(), parsed.host_str().unwrap_or(""))
        }
        None => DEFAULT_HF_BASE.to_string(),
    };

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let parsed = validate_public_url(trimmed)?;
        if mirror_override.is_none() {
            if let Some(host) = parsed.host_str() {
                base = format!("{}://{}", parsed.scheme(), host);
            }
        }
        let segs: Vec<&str> = parsed
            .path_segments()
            .map(|s| s.filter(|p| !p.is_empty()).collect())
            .unwrap_or_default();
        if segs.len() < 2 {
            return Err(DomainError::Validation(
                "Hugging Face URL must point to an owner/model repository".into(),
            ));
        }
        return Ok((format!("{}/{}", segs[0], segs[1]), base));
    }

    let clean = trimmed.trim_matches('/');
    let parts: Vec<&str> = clean.split('/').filter(|s| !s.is_empty()).collect();
    if parts.len() != 2 {
        return Err(DomainError::Validation(
            "specify model as 'owner/repo' or full Hugging Face URL".into(),
        ));
    }
    Ok((format!("{}/{}", parts[0], parts[1]), base))
}

/// Fetches the model tree from the Hugging Face Hub API along with LFS SHA-256 hashes.
pub async fn probe_huggingface_model(
    http: &HttpClient,
    repo_or_url: &str,
    mirror_override: Option<&str>,
    token: Option<&str>,
) -> Result<HfModelInfo, DomainError> {
    let (repo_id, mirror_base) = parse_hf_repo_input(repo_or_url, mirror_override)?;
    let revision = "main".to_string();
    let api_url_str = format!("{mirror_base}/api/models/{repo_id}/tree/{revision}?recursive=true");
    let api_url = Url::parse(&api_url_str)
        .map_err(|e| DomainError::Validation(format!("invalid Hugging Face API URL: {e}")))?;

    let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
    if let Some(tok) = token.map(str::trim).filter(|s| !s.is_empty()) {
        headers.push(("Authorization".to_string(), format!("Bearer {tok}")));
    }

    let resp = http.fetch_stream(&api_url, None, None, &headers).await?;
    let body = resp.text().await.map_err(|e| {
        DomainError::RecoverableNetwork(format!("failed reading Hugging Face tree: {e}"))
    })?;

    parse_hf_tree_response(&repo_id, &revision, &mirror_base, &body)
}

pub fn parse_hf_tree_response(
    repo_id: &str,
    revision: &str,
    mirror_base: &str,
    json_body: &str,
) -> Result<HfModelInfo, DomainError> {
    let items: Vec<HfTreeItem> = serde_json::from_str(json_body).map_err(|e| {
        DomainError::Validation(format!("unexpected Hugging Face Hub API response: {e}"))
    })?;

    let mut files = Vec::new();
    for item in items {
        if item.kind != "file" {
            continue;
        }
        let size = item
            .lfs
            .as_ref()
            .and_then(|l| l.size)
            .or(item.size)
            .unwrap_or(0);
        let sha256 = item
            .lfs
            .map(|l| l.oid.trim_start_matches("sha256:").to_string())
            .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()));
        let download_url = format!("{mirror_base}/{repo_id}/resolve/{revision}/{}", item.path);
        let is_gguf = item.path.to_ascii_lowercase().ends_with(".gguf");
        let _ = sanitize_filename(&item.path, "model.bin");

        files.push(HfModelFile {
            path: item.path,
            size,
            sha256,
            download_url,
            is_gguf,
        });
    }

    files.sort_by_key(|a| std::cmp::Reverse(a.size));

    Ok(HfModelInfo {
        repo_id: repo_id.to_string(),
        revision: revision.to_string(),
        mirror_base: mirror_base.to_string(),
        files,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repo_ids_mirrors_and_tree_lfs_hashes() {
        assert_eq!(
            parse_hf_repo_input("Qwen/Qwen3-8B", None).unwrap(),
            ("Qwen/Qwen3-8B".into(), "https://huggingface.co".into())
        );
        assert_eq!(
            parse_hf_repo_input(
                "https://hf-mirror.com/meta-llama/Llama-3-8B/tree/main",
                None
            )
            .unwrap(),
            (
                "meta-llama/Llama-3-8B".into(),
                "https://hf-mirror.com".into()
            )
        );
        assert!(parse_hf_repo_input("invalid", None).is_err());

        let sample_json = r#"[
          {"type":"directory","path":"onnx"},
          {"type":"file","path":"qwen3-q4_k_m.gguf","size":5000000,"lfs":{"oid":"a".repeat_dummy}}
        ]"#
        .replace(
            "\"a\".repeat_dummy",
            "\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"",
        );
        let parsed = parse_hf_tree_response(
            "Qwen/Qwen3-8B",
            "main",
            "https://huggingface.co",
            &sample_json,
        )
        .unwrap();
        assert_eq!(parsed.files.len(), 1);
        assert!(parsed.files[0].is_gguf);
        assert_eq!(
            parsed.files[0].sha256.as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            parsed.files[0].download_url,
            "https://huggingface.co/Qwen/Qwen3-8B/resolve/main/qwen3-q4_k_m.gguf"
        );
    }
}
