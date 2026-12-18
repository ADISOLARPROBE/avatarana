use avatarana_domain::DomainError;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BValue {
    Int(i64),
    Bytes(Vec<u8>),
    List(Vec<BValue>),
    Dict(BTreeMap<Vec<u8>, BValue>),
}

impl BValue {
    #[must_use]
    pub fn as_dict(&self) -> Option<&BTreeMap<Vec<u8>, BValue>> {
        match self {
            Self::Dict(d) => Some(d),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_list(&self) -> Option<&[BValue]> {
        match self {
            Self::List(l) => Some(l),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(b) => Some(b),
            _ => None,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        self.as_bytes().and_then(|b| std::str::from_utf8(b).ok())
    }

    #[must_use]
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            _ => None,
        }
    }

    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode_into(&mut out);
        out
    }

    fn encode_into(&self, out: &mut Vec<u8>) {
        match self {
            Self::Int(n) => {
                out.push(b'i');
                out.extend_from_slice(n.to_string().as_bytes());
                out.push(b'e');
            }
            Self::Bytes(b) => {
                out.extend_from_slice(b.len().to_string().as_bytes());
                out.push(b':');
                out.extend_from_slice(b);
            }
            Self::List(items) => {
                out.push(b'l');
                for item in items {
                    item.encode_into(out);
                }
                out.push(b'e');
            }
            Self::Dict(map) => {
                out.push(b'd');
                for (k, v) in map {
                    out.extend_from_slice(k.len().to_string().as_bytes());
                    out.push(b':');
                    out.extend_from_slice(k);
                    v.encode_into(out);
                }
                out.push(b'e');
            }
        }
    }
}

pub fn decode(input: &[u8]) -> Result<BValue, DomainError> {
    let (val, rest) = decode_one(input)?;
    if !rest.is_empty() {
        return Err(DomainError::Validation(
            "trailing bytes after bencode value".into(),
        ));
    }
    Ok(val)
}

/// Decodes a bencoded torrent root dict and also returns the exact raw byte slice of the `"info"` dict
/// when present so SHA-1 `info_hash` can be computed identically to the original bytes.
pub fn decode_with_info_slice(input: &[u8]) -> Result<(BValue, Option<&[u8]>), DomainError> {
    if !input.starts_with(b"d") {
        return Err(DomainError::Validation(
            "torrent root must be a bencode dict".into(),
        ));
    }
    let mut pos = 1;
    let mut map = BTreeMap::new();
    let mut info_slice: Option<&[u8]> = None;

    while pos < input.len() && input[pos] != b'e' {
        let (k, after_k) = decode_bytes(&input[pos..])?;
        let k_consumed = input[pos..].len() - after_k.len();
        pos += k_consumed;

        let val_start = pos;
        let (v, after_v) = decode_one(&input[pos..])?;
        let v_consumed = input[pos..].len() - after_v.len();
        pos += v_consumed;

        if k == b"info" {
            info_slice = Some(&input[val_start..pos]);
        }
        map.insert(k, v);
    }

    if pos >= input.len() || input[pos] != b'e' {
        return Err(DomainError::Validation("unterminated bencode dict".into()));
    }
    Ok((BValue::Dict(map), info_slice))
}

fn decode_one(input: &[u8]) -> Result<(BValue, &[u8]), DomainError> {
    if input.is_empty() {
        return Err(DomainError::Validation("unexpected EOF in bencode".into()));
    }
    match input[0] {
        b'i' => {
            let end = input[1..]
                .iter()
                .position(|&b| b == b'e')
                .ok_or_else(|| DomainError::Validation("unterminated bencode integer".into()))?;
            let s = std::str::from_utf8(&input[1..1 + end])
                .map_err(|_| DomainError::Validation("invalid UTF-8 in bencode int".into()))?;
            let n: i64 = s
                .parse()
                .map_err(|e| DomainError::Validation(format!("invalid bencode int '{s}': {e}")))?;
            Ok((BValue::Int(n), &input[2 + end..]))
        }
        b'l' => {
            let mut rest = &input[1..];
            let mut items = Vec::new();
            while !rest.is_empty() && rest[0] != b'e' {
                let (v, next) = decode_one(rest)?;
                items.push(v);
                rest = next;
            }
            if rest.is_empty() {
                return Err(DomainError::Validation("unterminated bencode list".into()));
            }
            Ok((BValue::List(items), &rest[1..]))
        }
        b'd' => {
            let mut rest = &input[1..];
            let mut map = BTreeMap::new();
            while !rest.is_empty() && rest[0] != b'e' {
                let (k, after_k) = decode_bytes(rest)?;
                let (v, after_v) = decode_one(after_k)?;
                map.insert(k, v);
                rest = after_v;
            }
            if rest.is_empty() {
                return Err(DomainError::Validation("unterminated bencode dict".into()));
            }
            Ok((BValue::Dict(map), &rest[1..]))
        }
        b'0'..=b'9' => {
            let (bytes, rest) = decode_bytes(input)?;
            Ok((BValue::Bytes(bytes), rest))
        }
        other => Err(DomainError::Validation(format!(
            "unexpected bencode token byte 0x{other:02x}"
        ))),
    }
}

fn decode_bytes(input: &[u8]) -> Result<(Vec<u8>, &[u8]), DomainError> {
    let colon = input
        .iter()
        .position(|&b| b == b':')
        .ok_or_else(|| DomainError::Validation("bencode byte string missing ':'".into()))?;
    let len_str = std::str::from_utf8(&input[..colon])
        .map_err(|_| DomainError::Validation("invalid bencode length".into()))?;
    let len: usize = len_str
        .parse()
        .map_err(|_| DomainError::Validation(format!("invalid bencode length '{len_str}'")))?;
    let start = colon + 1;
    let end = start
        .checked_add(len)
        .ok_or_else(|| DomainError::Validation("bencode length overflow".into()))?;
    if end > input.len() {
        return Err(DomainError::Validation(
            "bencode byte string exceeds input".into(),
        ));
    }
    Ok((input[start..end].to_vec(), &input[end..]))
}
