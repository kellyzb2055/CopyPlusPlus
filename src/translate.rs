use md5::{Digest, Md5};
use serde::Deserialize;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TIMEOUT_SECS: u64 = 6;

pub fn google_code(name: &str) -> &'static str {
    match name {
        "检测语言" => "auto",
        "中文" => "zh-CN",
        "英语" => "en",
        "日语" => "ja",
        "韩语" => "ko",
        "法语" => "fr",
        "德语" => "de",
        "俄语" => "ru",
        "繁体中文" => "zh-TW",
        _ => "auto",
    }
}

pub fn baidu_code(name: &str) -> &'static str {
    match name {
        "检测语言" => "auto",
        "中文" => "zh",
        "英语" => "en",
        "日语" => "jp",
        "韩语" => "kor",
        "法语" => "fra",
        "德语" => "de",
        "俄语" => "ru",
        "繁体中文" => "cht",
        "文言文" => "wyw",
        _ => "auto",
    }
}

pub fn deepl_code(name: &str) -> &'static str {
    match name {
        "检测语言" => "auto",
        "中文" => "zh",
        "英语" => "en",
        "日语" => "ja",
        "法语" => "fr",
        "德语" => "de",
        "俄语" => "ru",
        _ => "auto",
    }
}

/// RFC 3986 percent-encoding for URL query parameters.
pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 3 / 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(hex_upper(b >> 4));
                out.push(hex_upper(b & 0x0f));
            }
        }
    }
    out
}

#[inline]
fn hex_upper(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        10..=15 => (b'A' + (n - 10)) as char,
        _ => '0',
    }
}

pub fn md5_hex(input: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(32);
    for b in digest {
        hex.push(hex_lower(b >> 4));
        hex.push(hex_lower(b & 0x0f));
    }
    hex
}

#[inline]
fn hex_lower(n: u8) -> char {
    match n {
        0..=9 => (b'0' + n) as char,
        10..=15 => (b'a' + (n - 10)) as char,
        _ => '0',
    }
}

fn build_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(TIMEOUT_SECS))
        .build()
}

/// Google Translate using the public `translate_a/single` endpoint.
pub fn google_translate(text: &str, from_name: &str, to_name: &str) -> Result<String, String> {
    let sl = google_code(from_name);
    let tl = google_code(to_name);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl={sl}&tl={tl}&dt=t&q={}",
        url_encode(text)
    );

    let resp = build_agent()
        .get(&url)
        .call()
        .map_err(|e| format!("翻译超时或网络错误: {e}"))?;

    let body = resp
        .into_string()
        .map_err(|e| format!("读取响应失败: {e}"))?;

    parse_google_response(&body)
}

fn parse_google_response(body: &str) -> Result<String, String> {
    let root: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("解析谷歌翻译结果失败: {e}"))?;

    let segments = root
        .get(0)
        .and_then(|v| v.as_array())
        .ok_or_else(|| "谷歌翻译返回格式异常".to_owned())?;

    let mut result = String::new();
    for seg in segments {
        if let Some(part) = seg.get(0).and_then(|v| v.as_str()) {
            result.push_str(part);
        }
    }

    if result.is_empty() {
        Err("谷歌翻译返回为空".to_owned())
    } else {
        Ok(result)
    }
}

#[derive(Deserialize)]
struct BaiduResponse {
    trans_result: Option<Vec<BaiduSegment>>,
    error_code: Option<String>,
    error_msg: Option<String>,
}

#[derive(Deserialize)]
struct BaiduSegment {
    dst: String,
}

/// Baidu Translate API. Requires user-supplied `app_id` and `secret_key`.
pub fn baidu_translate(
    text: &str,
    from_name: &str,
    to_name: &str,
    app_id: &str,
    secret_key: &str,
) -> Result<String, String> {
    let app_id = app_id.trim();
    let secret_key = secret_key.trim();
    if app_id.is_empty() || secret_key.is_empty() {
        return Err("请先配置百度翻译 AppID 与 SecretKey（点击“百度Key设置”）".to_owned());
    }

    let from = baidu_code(from_name);
    let to = baidu_code(to_name);
    let salt = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos()
        .to_string();
    let sign = md5_hex(&format!("{app_id}{text}{salt}{secret_key}"));

    let url = format!(
        "https://fanyi-api.baidu.com/api/trans/vip/translate?q={}&from={from}&to={to}&appid={}&salt={salt}&sign={sign}",
        url_encode(text),
        url_encode(app_id)
    );

    let resp = build_agent()
        .get(&url)
        .call()
        .map_err(|e| format!("翻译超时或网络错误: {e}"))?;

    let body = resp
        .into_string()
        .map_err(|e| format!("读取响应失败: {e}"))?;

    parse_baidu_response(&body)
}

fn parse_baidu_response(body: &str) -> Result<String, String> {
    let parsed: BaiduResponse =
        serde_json::from_str(body).map_err(|e| format!("解析百度翻译结果失败: {e}"))?;

    if let Some(code) = parsed.error_code {
        let msg = parsed.error_msg.unwrap_or_default();
        return Err(format!("百度翻译错误 ({code}): {msg}"));
    }

    let segments = parsed
        .trans_result
        .ok_or_else(|| "百度翻译返回格式异常".to_owned())?;

    let mut out = String::new();
    for (i, seg) in segments.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&seg.dst);
    }
    Ok(out)
}

/// Builds the DeepL web translator URL matching the original behavior.
pub fn deepl_url(text: &str, from_name: &str, to_name: &str) -> String {
    let from = deepl_code(from_name);
    let to = deepl_code(to_name);
    let encoded = url_encode(text);
    format!("https://www.deepl.com/translator#{from}/{to}/{encoded}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_matches_known_vector() {
        assert_eq!(md5_hex("hello"), "5d41402abc4b2a76b9719d911017c592");
    }

    #[test]
    fn parses_google_response_segments() {
        let sample = r#"[[["你好","hello",null,null,10],["世界"," world",null,null,10]],null,"en"]"#;
        assert_eq!(parse_google_response(sample).unwrap(), "你好世界");
    }

    #[test]
    fn parses_baidu_response_and_errors() {
        let ok = r#"{"from":"en","to":"zh","trans_result":[{"src":"hello","dst":"你好"},{"src":"world","dst":"世界"}]}"#;
        assert_eq!(parse_baidu_response(ok).unwrap(), "你好\n世界");

        let err = r#"{"error_code":"52003","error_msg":"UNAUTHORIZED USER"}"#;
        assert!(parse_baidu_response(err).unwrap_err().contains("52003"));
    }

    #[test]
    fn builds_deepl_url() {
        let url = deepl_url("hello world", "英语", "中文");
        assert_eq!(
            url,
            "https://www.deepl.com/translator#en/zh/hello%20world"
        );
    }
}
