use super::{Error, MAX_TEXT, Result, Source};
use html5ever::tokenizer::{
    BufferQueue, StartTag, Token, TokenSink, TokenSinkResult, Tokenizer, states::RawKind,
};
use reqwest::{Response, StatusCode, header};
use std::{cell::RefCell, time::Duration};
use url::Url;

const DENIED: Error = Error::Denied("Yalnız onaylı, yalın bir HTTPS belge adresi kabul edilir.");
const UNAVAILABLE: Error =
    Error::Unavailable("Kaynağa ulaşılamadı. Eski kopya korunuyor, otomatik tekrar yapılmadı.");
const LIMIT: Error = Error::Usage("Sayfa desteklenmiyor veya boyut sınırını aşıyor.");
const BOT: &str = "MelissaStudio";
pub(super) struct Document {
    pub body: String,
    pub etag: Option<String>,
    pub modified: Option<String>,
}

pub(super) fn address(raw: &str, network: bool) -> Result<Url> {
    if raw.len() > 768
        || raw.contains(['\\', '@', '?', '#'])
        || raw.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(DENIED);
    }
    let url = Url::parse(raw).map_err(|_| DENIED)?;
    if url.scheme() != "https"
        || url.domain().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(DENIED);
    }
    if network {
        let path = url.path();
        let accepted = match url.domain().unwrap() {
            "doc.rust-lang.org" => {
                ["/book/", "/reference/", "/std/", "/cargo/"]
                    .iter()
                    .any(|p| path.starts_with(p))
                    && path.ends_with(".html")
            }
            "docs.python.org" => path.starts_with("/3/") && path.ends_with(".html"),
            "www.rfc-editor.org" => path.starts_with("/rfc/rfc") && path.ends_with(".txt"),
            _ => false,
        };
        if !accepted
            || raw != url.as_str()
            || !path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/-._".contains(&b))
        {
            return Err(DENIED);
        }
    }
    Ok(url)
}

#[derive(Default)]
struct Plain {
    out: String,
    skip: Vec<String>,
    code: bool,
    overflow: bool,
}
impl Plain {
    fn newline(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }
}
impl TokenSink for RefCellSink {
    type Handle = ();
    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        let mut data = self.0.borrow_mut();
        if data.out.len() > MAX_TEXT || data.skip.len() > 128 {
            data.overflow = true;
            return TokenSinkResult::Continue;
        }
        match token {
            Token::TagToken(tag) => {
                let name = tag.name.as_ref();
                let start = tag.kind == StartTag;
                if matches!(
                    name,
                    "head"
                        | "script"
                        | "style"
                        | "nav"
                        | "footer"
                        | "noscript"
                        | "template"
                        | "svg"
                        | "iframe"
                        | "form"
                ) {
                    if start {
                        data.skip.push(name.to_owned());
                        if name == "script" {
                            return TokenSinkResult::RawData(RawKind::ScriptData);
                        }
                        if name == "style" {
                            return TokenSinkResult::RawData(RawKind::Rawtext);
                        }
                    } else if data.skip.last().is_some_and(|s| s == name) {
                        data.skip.pop();
                    }
                }
                if !data.skip.is_empty() {
                    return TokenSinkResult::Continue;
                }
                if name == "pre" {
                    data.code = start;
                }
                if matches!(
                    name,
                    "p" | "div"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "h5"
                        | "h6"
                        | "section"
                        | "li"
                        | "br"
                        | "hr"
                        | "pre"
                        | "tr"
                        | "article"
                        | "main"
                ) {
                    data.newline();
                    if !start
                        && matches!(name, "p" | "pre" | "article" | "section")
                        && !data.out.ends_with("\n\n")
                    {
                        data.out.push('\n');
                    }
                } else if name == "td" || name == "th" {
                    data.out.push(' ');
                }
            }
            Token::CharacterTokens(s) if data.skip.is_empty() => {
                if data.code {
                    data.out.push_str(&s);
                } else {
                    for c in s.chars() {
                        if c.is_whitespace() {
                            if !data.out.is_empty() && !data.out.ends_with([' ', '\n']) {
                                data.out.push(' ');
                            }
                        } else {
                            data.out.push(c);
                        }
                    }
                }
            }
            _ => (),
        }
        TokenSinkResult::Continue
    }
}
struct RefCellSink(RefCell<Plain>);

pub(super) fn extract(html: &str) -> Result<String> {
    if html.len() > 1024 * 1024 || html.contains('\0') {
        return Err(LIMIT);
    }
    let queue = BufferQueue::default();
    queue.push_back(html.into());
    let tokenizer = Tokenizer::new(RefCellSink(RefCell::default()), Default::default());
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    let data = tokenizer.sink.0.into_inner();
    if data.overflow || data.out.len() > MAX_TEXT || !queue.is_empty() {
        return Err(LIMIT);
    }
    Ok(data.out.trim().to_owned())
}

async fn body(mut response: Response, limit: usize) -> Result<String> {
    let mut buf = Vec::new();
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(LIMIT);
    }
    while let Some(bytes) = response.chunk().await.map_err(|_| UNAVAILABLE)? {
        if buf.len() + bytes.len() > limit {
            return Err(LIMIT);
        }
        buf.extend_from_slice(&bytes);
    }
    String::from_utf8(buf).map_err(|_| LIMIT)
}
fn header_text(r: &Response, name: header::HeaderName) -> Option<String> {
    r.headers()
        .get(name)?
        .to_str()
        .ok()
        .filter(|s| s.len() <= 128)
        .map(str::to_owned)
}
fn permits(rules: &str, url: &Url) -> bool {
    robotstxt::DefaultMatcher::default().one_agent_allowed_by_robots(rules, BOT, url.as_str())
}
pub(super) async fn fetch(url: Url, previous: Option<&Source>) -> Result<Option<Document>> {
    address(url.as_str(), true)?;
    let mut builder = reqwest::Client::builder()
        .user_agent("MelissaStudio/0.3")
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(15));
    // The CLI builds reqwest without default system proxy auto-discovery.
    // Honor the user's HTTPS proxy exclusions and configured PEM roots only
    // on this explicit web request. Local model traffic never uses this client.
    if let Ok(proxy) = std::env::var("https_proxy").or_else(|_| std::env::var("HTTPS_PROXY"))
        && !proxy.is_empty()
    {
        builder = builder.proxy(
            reqwest::Proxy::https(&proxy)
                .map_err(|_| UNAVAILABLE)?
                .no_proxy(reqwest::NoProxy::from_env()),
        );
    }
    if let Some(path) = std::env::var_os("SSL_CERT_FILE").filter(|s| !s.is_empty()) {
        let meta = std::fs::metadata(&path).map_err(|_| UNAVAILABLE)?;
        if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
            return Err(UNAVAILABLE);
        }
        let pem = std::fs::read(path).map_err(|_| UNAVAILABLE)?;
        for root in reqwest::Certificate::from_pem_bundle(&pem).map_err(|_| UNAVAILABLE)? {
            builder = builder.add_root_certificate(root);
        }
    }
    let client = builder.build().map_err(|_| UNAVAILABLE)?;
    let robots = client
        .get(url.join("/robots.txt").map_err(|_| DENIED)?)
        .send()
        .await
        .map_err(|_| UNAVAILABLE)?;
    match robots.status() {
        StatusCode::NOT_FOUND | StatusCode::GONE => (),
        StatusCode::OK => {
            if !header_text(&robots, header::CONTENT_TYPE)
                .is_some_and(|s| s.starts_with("text/plain"))
                || !permits(&body(robots, 512000).await?, &url)
            {
                return Err(Error::Denied(
                    "Site erişim kuralları bu güncellemeye izin vermedi.",
                ));
            }
        }
        _ => return Err(UNAVAILABLE),
    }
    let mut req = client
        .get(url)
        .header(header::ACCEPT, "text/plain, text/html");
    let mut conditional = false;
    if let Some(src) = previous {
        if let Some(etag) = &src.etag {
            req = req.header(header::IF_NONE_MATCH, etag);
            conditional = true;
        }
        if let Some(changed) = &src.last_modified {
            req = req.header(header::IF_MODIFIED_SINCE, changed);
            conditional = true;
        }
    }
    let reply = req.send().await.map_err(|_| UNAVAILABLE)?;
    if conditional && reply.status() == StatusCode::NOT_MODIFIED {
        return Ok(None);
    }
    if reply.status() != StatusCode::OK {
        return Err(UNAVAILABLE);
    }
    let content_type = header_text(&reply, header::CONTENT_TYPE).ok_or(LIMIT)?;
    let etag = header_text(&reply, header::ETAG);
    let modified = header_text(&reply, header::LAST_MODIFIED);
    let text = match content_type.split(';').next().unwrap().trim() {
        "text/plain" => body(reply, MAX_TEXT).await?,
        "text/html" => extract(&body(reply, 1024 * 1024).await?)?,
        _ => return Err(LIMIT),
    };
    Ok(Some(Document {
        body: text,
        etag,
        modified,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obey_site_and_agent_restrictions() {
        let url = address("https://docs.python.org/3/library/os.html", true).unwrap();
        assert!(!permits("User-agent: *\nDisallow: /3/library/\n", &url));
        assert!(!permits(
            "User-agent: *\nAllow: /\nUser-agent: MelissaStudio\nDisallow: /\n",
            &url
        ));
        assert!(permits(
            "User-agent: *\nDisallow: /3/\nAllow: /3/library/\n",
            &url
        ));
    }
}
