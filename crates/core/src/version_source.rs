//! Resolve the latest version of an app from the catalog's version source.

use std::time::Duration;

use reqwest::header::HeaderName;
use reqwest::redirect::Policy;
use reqwest::Client;
use serde_json::Value;

use crate::catalog::VersionSource;
use crate::Result;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_BODY: usize = 10 * 1024 * 1024;

/// HTTP client used for version lookups.
///
/// Two clients are kept because `redirect_header` must see the redirect
/// response itself, while the other sources follow redirects normally.
pub struct Fetcher {
    client: Client,
    no_redirect: Client,
    download: Client,
}

impl Fetcher {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .timeout(TIMEOUT)
            .user_agent(user_agent())
            .build()?;
        let no_redirect = Client::builder()
            .redirect(Policy::none())
            .timeout(TIMEOUT)
            .user_agent(user_agent())
            .build()?;
        // Downloads can be hundreds of MB. Do not apply a total request
        // timeout; bound the connection and each read instead.
        let download = Client::builder()
            .connect_timeout(TIMEOUT)
            .read_timeout(Duration::from_secs(60))
            .user_agent(user_agent())
            .build()?;
        Ok(Self {
            client,
            no_redirect,
            download,
        })
    }

    pub(crate) fn download_client(&self) -> &Client {
        &self.download
    }

    /// Fetch a URL as text, failing on a non-2xx status or an oversized body.
    pub async fn text(&self, url: &str) -> Result<String> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?;
        read_text(url, response).await
    }

    async fn post_text(&self, url: &str, body: &str) -> Result<String> {
        let response = self
            .client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .body(body.to_owned())
            .send()
            .await
            .map_err(|e| format!("{url}: {e}"))?;
        read_text(url, response).await
    }

    /// Resolve the latest version for one catalog entry.
    pub async fn latest(&self, source: &VersionSource) -> Result<String> {
        match source {
            VersionSource::VendorJson {
                url,
                json_pointer,
                method,
                body,
                leading_version,
            } => {
                let text = if method
                    .as_deref()
                    .is_some_and(|method| method.eq_ignore_ascii_case("post"))
                {
                    self.post_text(
                        url,
                        body.as_deref().ok_or("vendor_json POST requires a body")?,
                    )
                    .await?
                } else {
                    self.text(url).await?
                };
                let version = latest_from_vendor_json(&text, json_pointer)?;

                if *leading_version {
                    extract_leading_version(&version)
                } else {
                    Ok(version)
                }
            }
            VersionSource::SparkleFeed {
                url,
                prefer_build_version,
            } => {
                let body = self.text(url).await?;
                if *prefer_build_version {
                    latest_from_sparkle_build_version(&body)
                } else {
                    latest_from_sparkle_feed(&body)
                }
            }
            VersionSource::RedirectHeader { url, header } => {
                let response = self
                    .no_redirect
                    .get(url)
                    .send()
                    .await
                    .map_err(|e| format!("{url}: {e}"))?;
                let header_name = HeaderName::from_bytes(header.as_bytes())
                    .map_err(|e| format!("invalid header {header:?}: {e}"))?;
                let value = response.headers().get(&header_name).ok_or_else(|| {
                    format!("{url}: no {header} header (HTTP {})", response.status())
                })?;
                let value = value
                    .to_str()
                    .map_err(|e| format!("{url}: {header}: {e}"))?;
                latest_from_redirect(value)
            }
            VersionSource::FixedUrl { url } => version_from_url(url),
            VersionSource::FixedVersion { version } => Ok(version.clone()),
        }
    }
}

async fn read_text(url: &str, mut response: reqwest::Response) -> Result<String> {
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{url}: HTTP {status}").into());
    }
    if response
        .content_length()
        .is_some_and(|len| len > MAX_BODY as u64)
    {
        return Err(format!("{url}: response larger than {MAX_BODY} bytes").into());
    }

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| format!("{url}: {e}"))? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(format!("{url}: response larger than {MAX_BODY} bytes").into());
        }
        body.extend_from_slice(chunk.as_ref());
    }

    Ok(String::from_utf8(body).map_err(|e| format!("{url}: {e}"))?)
}

fn user_agent() -> String {
    format!("patch-engine/{}", env!("CARGO_PKG_VERSION"))
}

/// Keep the first dotted numeric version and drop a build or channel suffix.
pub fn extract_leading_version(value: &str) -> Result<String> {
    let bytes = value.as_bytes();
    let start = bytes
        .iter()
        .position(|byte| byte.is_ascii_digit())
        .ok_or_else(|| format!("no version found in {value:?}"))?;
    let mut end = start;

    while end < bytes.len() && (bytes[end].is_ascii_digit() || bytes[end] == b'.') {
        end += 1;
    }

    let mut version = &value[start..end];

    while version.ends_with('.') {
        version = &version[..version.len() - 1];
    }

    if version.is_empty() {
        return Err(format!("no version found in {value:?}").into());
    }

    Ok(version.to_string())
}

/// Read a version from JSON at `json_pointer` (an RFC 6901 pointer).
pub fn latest_from_vendor_json(body: &str, json_pointer: &str) -> Result<String> {
    let body = body
        .strip_prefix(")]}'")
        .map(|rest| rest.trim_start_matches(['\r', '\n']))
        .unwrap_or(body);
    let value: Value = serde_json::from_str(body)?;
    let selected = if json_pointer.is_empty() {
        &value
    } else {
        value
            .pointer(json_pointer)
            .ok_or_else(|| format!("JSON pointer {json_pointer:?} not found"))?
    };

    let version = match selected {
        Value::String(value) => value.trim().to_string(),
        Value::Number(value) => value.to_string(),
        _ => return Err(format!("JSON pointer {json_pointer:?} is not a string or number").into()),
    };

    if version.is_empty() {
        return Err(format!("JSON pointer {json_pointer:?} is empty").into());
    }
    Ok(version)
}

/// Read the first item's version from a Sparkle appcast.
pub fn latest_from_sparkle_feed(xml: &str) -> Result<String> {
    let mut versions = Vec::new();
    for item in all_items(xml) {
        for tag in ["sparkle:shortVersionString", "sparkle:version"] {
            if let Some(value) = tag_text(item, tag).or_else(|| attr_value(item, tag)) {
                if let Ok(value) = non_empty(value, tag) {
                    versions.push(value);
                    break;
                }
            }
        }
    }
    latest_version(
        versions,
        "sparkle feed has no sparkle:shortVersionString or sparkle:version",
    )
}

/// Read the first item's build number from a Sparkle appcast.
///
/// Some vendors publish a marketing version in `shortVersionString` that does
/// not match the installed bundle; Brave publishes the bundle build as
/// `sparkle:version`.
pub fn latest_from_sparkle_build_version(xml: &str) -> Result<String> {
    let mut versions = Vec::new();
    for item in all_items(xml) {
        if let Some(value) =
            tag_text(item, "sparkle:version").or_else(|| attr_value(item, "sparkle:version"))
        {
            if let Ok(value) = non_empty(value, "sparkle:version") {
                versions.push(value);
            }
        }
    }
    latest_version(versions, "sparkle feed has no sparkle:version")
}

fn latest_version(mut versions: Vec<String>, empty: &str) -> Result<String> {
    versions.sort_by(|a, b| crate::version::compare(a, b));
    versions.pop().ok_or_else(|| empty.to_string().into())
}

fn all_items(xml: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<item") {
        let Some(relative_end) = rest[start..].find("</item>") else {
            break;
        };
        let end = start + relative_end + "</item>".len();
        items.push(&rest[start..end]);
        rest = &rest[end..];
    }
    items
}

/// Read the version from a redirect target or a fixed URL.
pub fn latest_from_redirect(value: &str) -> Result<String> {
    version_from_url(value)
}

/// Extract the first dotted numeric version from a URL or path.
pub fn version_from_url(value: &str) -> Result<String> {
    let path = value.split(['?', '#']).next().unwrap_or(value);
    let segment = path.rsplit('/').next().unwrap_or(path);
    if let Some(version) = find_version(segment) {
        return Ok(version);
    }
    if let Some(version) = find_version(value) {
        return Ok(version);
    }
    Err(format!("no version found in {value:?}").into())
}

fn find_version(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }

        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
            i += 1;
        }

        let mut end = i;
        while end > start && bytes[end - 1] == b'.' {
            end -= 1;
        }
        if end > start {
            let candidate = &value[start..end];
            if candidate.contains('.') && candidate.split('.').all(|part| !part.is_empty()) {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn tag_text<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}");
    let start = xml.find(&open)?;
    let after_start = xml[start..].find('>')? + start + 1;
    if xml[start..after_start].ends_with("/>") {
        return None;
    }
    let close = format!("</{tag}>");
    let end = xml[after_start..].find(&close)? + after_start;
    Some(&xml[after_start..end])
}

fn attr_value<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(start) = xml.find(&needle) {
            let value_start = start + needle.len();
            let end = xml[value_start..].find(quote)? + value_start;
            return Some(&xml[value_start..end]);
        }
    }
    None
}

fn non_empty(value: &str, what: &str) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        Err(format!("{what} is empty").into())
    } else {
        Ok(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_the_leading_version_from_build_suffixes() {
        assert_eq!(extract_leading_version("9.6.0,46406").unwrap(), "9.6.0");
        assert_eq!(extract_leading_version("4.42,2026-12").unwrap(), "4.42");
        assert_eq!(extract_leading_version("5.0.9-2").unwrap(), "5.0.9");
        assert_eq!(extract_leading_version("v1.2.3").unwrap(), "1.2.3");
        assert!(extract_leading_version("none").is_err());
    }

    #[tokio::test]
    async fn fixed_version_returns_without_a_request() {
        let fetcher = Fetcher::new().unwrap();
        let source = VersionSource::FixedVersion {
            version: "1.2.3".into(),
        };

        assert_eq!(fetcher.latest(&source).await.unwrap(), "1.2.3");
    }

    #[test]
    fn reads_vendor_json_pointer() {
        let body = r#"{"current":{"version":"1.2.3"},"other":1}"#;
        assert_eq!(
            latest_from_vendor_json(body, "/current/version").unwrap(),
            "1.2.3"
        );
    }

    #[test]
    fn strips_the_google_json_prefix() {
        let body = ")]}'\n{\"version\":\"1.2.3\"}";
        assert_eq!(latest_from_vendor_json(body, "/version").unwrap(), "1.2.3");
    }

    #[test]
    fn reads_vendor_json_root_and_numbers() {
        assert_eq!(latest_from_vendor_json(r#""1.2.3""#, "").unwrap(), "1.2.3");
        assert_eq!(latest_from_vendor_json("42", "").unwrap(), "42");
    }

    #[test]
    fn rejects_a_missing_json_pointer() {
        let body = r#"{"current":{"version":"1.2.3"}}"#;
        assert!(latest_from_vendor_json(body, "/missing").is_err());
    }

    #[test]
    fn reads_sparkle_short_version_tag() {
        let xml = r#"
            <rss xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
              <channel>
                <item>
                  <sparkle:shortVersionString>1.2.3</sparkle:shortVersionString>
                  <enclosure url="https://example.com/App-1.2.3.zip" sparkle:version="123" />
                </item>
              </channel>
            </rss>
        "#;
        assert_eq!(latest_from_sparkle_feed(xml).unwrap(), "1.2.3");
    }

    #[test]
    fn reads_sparkle_attribute_when_tag_is_missing() {
        let xml = r#"
            <rss xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
              <channel>
                <item>
                  <enclosure url="https://example.com/App-1.2.3.zip" sparkle:version="1.2.3" />
                </item>
              </channel>
            </rss>
        "#;
        assert_eq!(latest_from_sparkle_feed(xml).unwrap(), "1.2.3");
    }

    #[test]
    fn picks_the_highest_sparkle_item_not_the_first() {
        let xml = r#"
            <rss xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
              <channel>
                <item>
                  <sparkle:shortVersionString>3.6.11</sparkle:shortVersionString>
                  <enclosure url="https://example.com/App-3.6.11.zip" sparkle:version="3.6.11" />
                </item>
                <item>
                  <sparkle:shortVersionString>3.7.9</sparkle:shortVersionString>
                  <enclosure url="https://example.com/App-3.7.9.zip" sparkle:version="3.7.9" />
                </item>
              </channel>
            </rss>
        "#;
        assert_eq!(latest_from_sparkle_feed(xml).unwrap(), "3.7.9");
        assert_eq!(latest_from_sparkle_build_version(xml).unwrap(), "3.7.9");
    }

    #[test]
    fn reads_sparkle_build_version_on_request() {
        let xml = r#"
            <rss xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
              <channel>
                <item>
                  <title>Brave-Browser 200.62</title>
                  <enclosure url="https://example.com/Brave-Browser.dmg"
                    sparkle:version="200.62"
                    sparkle:shortVersionString="1.100.62.0" />
                </item>
              </channel>
            </rss>
        "#;
        assert_eq!(latest_from_sparkle_feed(xml).unwrap(), "1.100.62.0");
        assert_eq!(latest_from_sparkle_build_version(xml).unwrap(), "200.62");
    }

    #[test]
    fn reads_version_from_a_download_url() {
        assert_eq!(
            version_from_url("https://example.com/Slack-4.53.304-macOS.pkg").unwrap(),
            "4.53.304"
        );
        assert_eq!(
            version_from_url("https://example.com/App-1.2.3.dmg?token=abc").unwrap(),
            "1.2.3"
        );
        assert_eq!(
            version_from_url("https://example.com/python-3.13.1-macos11.pkg").unwrap(),
            "3.13.1"
        );
    }

    #[test]
    fn reads_version_from_a_redirect_header() {
        assert_eq!(
            latest_from_redirect("https://example.com/App-2.0.1.dmg").unwrap(),
            "2.0.1"
        );
    }

    #[test]
    fn reads_version_from_a_query_when_the_path_has_none() {
        assert_eq!(
            version_from_url("https://example.com/download?version=2.0.1").unwrap(),
            "2.0.1"
        );
    }

    #[test]
    fn rejects_a_url_without_a_version() {
        assert!(version_from_url("https://example.com/App.dmg").is_err());
        assert!(version_from_url("https://example.com/App-macOS11.dmg").is_err());
    }
}
