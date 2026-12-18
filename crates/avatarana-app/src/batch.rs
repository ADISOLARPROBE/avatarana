use avatarana_domain::DomainError;
use avatarana_security::validate_download_url;

pub const MAX_BATCH_URLS: usize = 500;

/// Expands a URL template containing one numeric `[001..020]` or single-character alphabetic
/// `[a..z]`/`[A..Z]` range into a validated list of concrete download URLs.
pub fn expand_batch_pattern(pattern: &str, max_items: usize) -> Result<Vec<String>, DomainError> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Validation(
            "batch URL pattern cannot be empty".into(),
        ));
    }
    let cap = max_items.clamp(1, MAX_BATCH_URLS);

    let Some(open) = trimmed.find('[') else {
        let valid = validate_download_url(trimmed)?;
        return Ok(vec![valid.to_string()]);
    };
    let Some(rel_close) = trimmed[open + 1..].find(']') else {
        return Err(DomainError::Validation(
            "unclosed '[' in batch URL pattern".into(),
        ));
    };
    let close = open + 1 + rel_close;
    let inner = &trimmed[open + 1..close];
    let prefix = &trimmed[..open];
    let suffix = &trimmed[close + 1..];

    let Some((raw_start, raw_end)) = inner.split_once("..") else {
        return Err(DomainError::Validation(
            "batch range must use '..' syntax such as [001..020] or [a..f]".into(),
        ));
    };

    let mut tokens = Vec::new();
    if let (Ok(start_num), Ok(end_num)) = (raw_start.parse::<u64>(), raw_end.parse::<u64>()) {
        if start_num > end_num {
            return Err(DomainError::Validation(
                "batch numeric range start must be <= end".into(),
            ));
        }
        let width = raw_start.len().max(raw_end.len());
        let count = end_num - start_num + 1;
        if count as usize > cap {
            return Err(DomainError::Validation(format!(
                "batch range produces {count} URLs, exceeding limit of {cap}"
            )));
        }
        for n in start_num..=end_num {
            tokens.push(format!("{n:0width$}"));
        }
    } else if raw_start.len() == 1 && raw_end.len() == 1 {
        let a = raw_start.chars().next().unwrap();
        let b = raw_end.chars().next().unwrap();
        if !a.is_ascii_alphabetic()
            || !b.is_ascii_alphabetic()
            || a.is_uppercase() != b.is_uppercase()
            || a > b
        {
            return Err(DomainError::Validation(
                "alphabetic batch range must be ascending ASCII letters of matching case".into(),
            ));
        }
        for c in a..=b {
            if tokens.len() >= cap {
                return Err(DomainError::Validation(format!(
                    "batch range exceeds limit of {cap} URLs"
                )));
            }
            tokens.push(c.to_string());
        }
    } else {
        return Err(DomainError::Validation(
            "unsupported batch range; use digits [01..10] or letters [a..z]".into(),
        ));
    }

    let mut urls = Vec::with_capacity(tokens.len());
    for tok in tokens {
        let candidate = format!("{prefix}{tok}{suffix}");
        let valid = validate_download_url(&candidate)?;
        urls.push(valid.to_string());
    }
    Ok(urls)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_numeric_and_alpha_batch_patterns() {
        let nums = expand_batch_pattern("https://cdn.example.com/archive/part-[001..003].zip", 50)
            .unwrap();
        assert_eq!(
            nums,
            vec![
                "https://cdn.example.com/archive/part-001.zip",
                "https://cdn.example.com/archive/part-002.zip",
                "https://cdn.example.com/archive/part-003.zip",
            ]
        );

        let chars = expand_batch_pattern("https://cdn.example.com/vol-[a..c].bin", 50).unwrap();
        assert_eq!(
            chars,
            vec![
                "https://cdn.example.com/vol-a.bin",
                "https://cdn.example.com/vol-b.bin",
                "https://cdn.example.com/vol-c.bin",
            ]
        );

        assert!(expand_batch_pattern("https://cdn.example.com/[1..999].zip", 10).is_err());
    }
}
