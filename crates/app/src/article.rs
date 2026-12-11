//! Fetch only a user-selected document. Images require an explicit preference.
use anyhow::{anyhow, ensure, Result};
use dom_query::{Document, NodeRef};
use dom_smoothie::{Config, Readability};
use reqwest::{blocking::Client, Url};
use std::{
    io::Read,
    net::{IpAddr, ToSocketAddrs},
    time::Duration,
};

const LIMIT: usize = 2 * 1024 * 1024;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Body,
    Heading,
    Quote,
    Code,
    Bullet,
    Image,
}
pub struct Article {
    pub title: String,
    pub url: String,
    pub parts: Vec<(Kind, String)>,
    pub links: Vec<(String, String)>,
    pub minutes: usize,
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_documentation()
                || a == 0
                || a >= 224
                || a == 100 && (64..128).contains(&b)
                || a == 198 && (18..=19).contains(&b)
                || a == 192 && (b == 0 && c == 0 || b == 88 && c == 99))
        }
        IpAddr::V6(v) => {
            let [a, b, ..] = v.segments();
            (0x2000..0x4000).contains(&a)
                && a != 0x2002
                && !(a == 0x2001 && (b < 0x200 || b == 0xdb8))
        }
    }
}
fn checked(raw: &str) -> Result<Url> {
    let u = Url::parse(raw)?;
    ensure!(
        matches!(u.scheme(), "http" | "https")
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none(),
        "unsupported address"
    );
    Ok(u)
}
fn download(raw: &str, image: bool) -> Result<(String, String, Vec<u8>)> {
    let mut url = checked(raw)?;
    for _ in 0..5 {
        let name = url.host_str().ok_or_else(|| anyhow!("no host"))?;
        let host = name.trim_matches(&['[', ']'][..]);
        let port = url.port_or_known_default().unwrap();
        let addrs: Vec<_> = (host, port).to_socket_addrs()?.collect();
        ensure!(
            !addrs.is_empty() && addrs.iter().all(|a| public(a.ip())),
            "non-public address"
        );
        // Pin the validated answers for this request, then recheck each redirect.
        let c = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(5))
            .resolve_to_addrs(host, &addrs)
            .user_agent("hnnative/0.14 (LG webOS; article reader)")
            .build()?;
        let res = c
            .get(url.clone())
            .header(
                "Accept",
                if image {
                    "image/png, image/jpeg"
                } else {
                    "text/html, application/xhtml+xml, text/plain"
                },
            )
            .send()?
            .error_for_status()?;
        if res.status().is_redirection() {
            let target = url.join(
                res.headers()
                    .get("location")
                    .ok_or_else(|| anyhow!("missing redirect"))?
                    .to_str()?,
            )?;
            ensure!(
                url.scheme() != "https" || target.scheme() == "https",
                "insecure redirect"
            );
            url = checked(target.as_str())?;
            continue;
        }
        let ty = res
            .headers()
            .get("content-type")
            .and_then(|s| s.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mime = ty.split(';').next().unwrap_or("").trim();
        ensure!(
            if image {
                matches!(mime, "image/png" | "image/jpeg")
            } else {
                matches!(mime, "text/html" | "application/xhtml+xml" | "text/plain")
            },
            "unsupported document"
        );
        ensure!(
            res.content_length().unwrap_or(0) <= LIMIT as u64,
            "large document"
        );
        let mut bytes = Vec::new();
        res.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= LIMIT, "large document");
        return Ok((url.to_string(), ty, bytes));
    }
    Err(anyhow!("too many redirects"))
}
pub fn photo(raw: &str) -> Result<image::RgbaImage> {
    let (_, _, bytes) = download(raw, true)?;
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4800);
    limits.max_image_height = Some(4800);
    limits.max_alloc = Some(48 * 1024 * 1024);
    decoder.limits(limits);
    let pic = decoder.decode()?;
    ensure!(pic.width() >= 48 && pic.height() >= 48, "tiny image");
    Ok(if pic.width() > 1920 || pic.height() > 1080 {
        pic.thumbnail(1920, 1080)
    } else {
        pic
    }
    .to_rgba8())
}
fn fetch(raw: &str) -> Result<(String, String)> {
    let (url, ty, bytes) = download(raw, false)?;
    let mime = ty.split(';').next().unwrap_or("").trim();
    let charset = ty
        .split_once("charset=")
        .and_then(|(_, v)| {
            encoding_rs::Encoding::for_label(
                v.split(';').next()?.trim().trim_matches('"').as_bytes(),
            )
        })
        .unwrap_or(encoding_rs::UTF_8);
    let text = charset.decode(&bytes).0;
    let body = if mime == "text/plain" {
        format!(
            "<article><pre>{}</pre></article>",
            html_escape::encode_text(&text)
        )
    } else {
        text.into_owned()
    };
    Ok((url, body))
}
fn clean(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn flush(a: &mut Article, buf: &mut String, k: Kind) {
    let s = clean(buf);
    buf.clear();
    if s.is_empty() || s.eq_ignore_ascii_case(&a.title) {
        return;
    }
    a.parts.push((k, s))
}
fn walk(n: NodeRef<'_>, a: &mut Article, buf: &mut String, k: Kind, depth: usize) {
    if depth > 80 || a.parts.len() >= 4000 {
        return;
    }
    if n.is_text() {
        buf.push_str(&n.text());
        return;
    }
    let tag = n.node_name().unwrap_or_default();
    let name: &str = tag.as_ref();
    let kind = match name {
        "nav" | "header" | "footer" | "aside" | "script" | "style" | "form" | "button"
        | "noscript" | "iframe" | "svg" | "video" | "audio" | "template" => return,
        "img" => {
            if let Some(src) = n.attr("data-src").or_else(|| n.attr("src")) {
                if let Ok(url) = Url::parse(&a.url).and_then(|u| u.join(&src)) {
                    if checked(url.as_str()).is_ok()
                        && url.scheme() == "https"
                        && a.parts.iter().filter(|(k, _)| *k == Kind::Image).count() < 32
                    {
                        flush(a, buf, k);
                        a.parts.push((Kind::Image, url.to_string()))
                    }
                }
            }
            return;
        }
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Kind::Heading,
        "li" => Kind::Bullet,
        "blockquote" => Kind::Quote,
        "pre" => {
            flush(a, buf, k);
            a.parts.push((Kind::Code, n.text().trim_end().to_string()));
            return;
        }
        "a" => {
            if a.links.len() < 100 {
                if let Some(href) = n.attr("href") {
                    if let Ok(url) = Url::parse(&a.url).and_then(|base| base.join(&href)) {
                        let label = clean(&n.text());
                        if !label.is_empty()
                            && checked(url.as_str()).is_ok()
                            && url.as_str().split('#').next() != a.url.split('#').next()
                            && !a.links.iter().any(|(_, v)| v == url.as_str())
                        {
                            a.links.push((label, url.to_string()))
                        }
                    }
                }
            }
            k
        }
        "td" | "th" => {
            buf.push(' ');
            k
        }
        _ => k,
    };
    let boundary = kind != k
        || matches!(
            name,
            "p" | "div" | "section" | "article" | "br" | "hr" | "li" | "tr" | "dt" | "dd"
        );
    if boundary {
        flush(a, buf, k)
    }
    for child in n.children_it(false) {
        walk(child, a, buf, kind, depth + 1)
    }
    if boundary {
        flush(a, buf, kind)
    }
}
fn parse(html: &str, url: &str, title: &str, post: bool) -> Result<Article> {
    let doc = Document::from(html);
    ensure!(
        doc.root().descendants_it().take(35001).count() <= 35000,
        "complex document"
    );
    doc.select("nav,aside,footer,body > header,form,dialog,script,style,noscript,iframe,button,svg,template,[hidden],[aria-hidden=true],[role=navigation],[role=banner],[role=contentinfo],.sidebar,.menu,.newsletter,.advertisement,.cookie-banner,.social-share,.related-posts,.comments,#comments").remove();
    let host = Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    if host.ends_with(".wikipedia.org") {
        doc.select(".hatnote,.infobox,.metadata,.reference,.mw-editsection,.sistersitebox")
            .remove();
    }
    if host == "arxiv.org" {
        doc.select("#abs .descriptor,#abs .mobile-submission-download,#abs .mobile-submission-download-links").remove();
    }
    let selector=match host.as_str(){
 "github.com"=>"#readme article,article.markdown-body,.readme article",
 "arxiv.org"|"www.arxiv.org"=>"#abs,article.ltx_document",
 h if h.ends_with(".wikipedia.org")=>"main #mw-content-text,body.mw-parser-output,.mw-parser-output",
 _=>"article .post-content, article .entry-content, .markdown-body, .post-content, .entry-content, article .prose"
 };
    doc.select(".mw-editsection,.navbox,.reflist,.mw-references-wrap,.ambox,.shortdescription,.printfooter,.toc,.ltx_page_footer,.ltx_page_header,.submission-history,.full-text,.extra-services,.highlight .lineno,.post-share,.post-footer").remove();
    let section = doc.select(selector).first();
    let (doc, headline) = if !post && section.text().len() > 140 {
        let name = if title.is_empty() {
            clean(&doc.select("title").text())
        } else {
            title.to_owned()
        };
        (Document::from(section.html().as_ref() as &str), name)
    } else if post {
        (doc, title.to_string())
    } else {
        let mut reader = Readability::with_document(
            doc,
            Some(url),
            Some(Config {
                max_elements_to_parse: 35000,
                ..Default::default()
            }),
        )?;
        let article = reader.parse()?;
        let headline = clean(&article.title);
        (
            Document::from(article.content.as_ref() as &str),
            if title.is_empty() {
                headline
            } else {
                title.to_string()
            },
        )
    };
    let mut a = Article {
        title: headline,
        url: url.to_string(),
        parts: vec![],
        links: vec![],
        minutes: 0,
    };
    let mut buf = String::new();
    walk(doc.root(), &mut a, &mut buf, Kind::Body, 0);
    flush(&mut a, &mut buf, Kind::Body);
    let words = a
        .parts
        .iter()
        .map(|(_, s)| s.split_whitespace().count())
        .sum::<usize>();
    let chars = a
        .parts
        .iter()
        .filter(|(k, _)| !matches!(k, Kind::Heading | Kind::Image))
        .map(|(_, s)| s.chars().count())
        .sum::<usize>();
    ensure!(chars > 0 && (post || chars >= 140), "no article");
    let start = a
        .parts
        .iter()
        .take(3)
        .map(|(_, s)| s.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    ensure!(
        post || ![
            "enable javascript to",
            "verify you are human",
            "checking your browser",
            "just a moment...",
            "please enable cookies"
        ]
        .iter()
        .any(|m| start.contains(m)),
        "interstitial"
    );
    a.minutes = words.div_ceil(220).max(1);
    Ok(a)
}
fn hn_id(url: &Url) -> Option<u64> {
    if url.host_str() != Some("news.ycombinator.com") || url.path() != "/item" {
        return None;
    }
    url.fragment()
        .and_then(|v| v.parse().ok())
        .or_else(|| url.query_pairs().find(|(k, _)| k == "id")?.1.parse().ok())
        .filter(|id| *id > 0)
}

fn add_link(links: &mut Vec<(String, String)>, label: &str, raw: &str) -> Option<usize> {
    let Ok(url) = checked(raw) else { return None };
    let Some(host) = url.host_str() else {
        return None;
    };
    let host = host.trim_matches(['[', ']']).trim_end_matches('.');
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.parse::<IpAddr>().is_ok_and(|ip| !public(ip))
    {
        return None;
    }
    if !(url.host_str() == Some("arxiv.org") && url.path().starts_with("/pdf/"))
        && matches!(
            url.path()
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "pdf" | "gif" | "jpg" | "jpeg" | "png" | "webp" | "mp4" | "mp3" | "zip" | "svg"
        )
    {
        return None;
    }
    let target = hn_id(&url)
        .map(|id| format!("https://news.ycombinator.com/item?id={id}"))
        .unwrap_or_else(|| url.to_string());
    if let Some(i) = links.iter().position(|(_, v)| v == &target) {
        return Some(i);
    } else {
        if links.len() >= 100 {
            return None;
        }
        let name = if label.is_empty() || label == raw {
            host.to_owned()
        } else {
            label.to_owned()
        };
        links.push((name, target))
    }
    Some(links.len() - 1)
}

// Use the href, since HN often shortens the visible URL. Only scan bare
// addresses outside anchors, so a truncated label never becomes a second link.
pub(crate) fn comment_text(html: &str) -> (String, crate::news::CommentLinks) {
    use crate::news::CommentLinks;
    fn append(body: &mut String, text: &str) -> usize {
        if !body.is_empty() && !text.is_empty() {
            body.push(' ')
        }
        let start = body.len();
        body.push_str(text);
        start
    }
    fn visit(n: NodeRef<'_>, depth: usize, body: &mut String, links: &mut CommentLinks) {
        if depth > 80 {
            append(body, &clean(&n.text()));
            return;
        }
        if n.is_text() {
            for word in n.text().split_whitespace() {
                let start = append(body, word);
                let mut raw = word
                    .trim_start_matches(['(', '[', '<', '"', '\''])
                    .trim_end_matches(['.', ',', ';', ':', '!', '>', ']', '"', '\'']);
                if !raw.split_once("://").is_some_and(|(scheme, _)| {
                    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
                }) {
                    continue;
                }
                let extra = raw
                    .matches(')')
                    .count()
                    .saturating_sub(raw.matches('(').count());
                let trailing = raw.len() - raw.trim_end_matches(')').len();
                raw = &raw[..raw.len() - extra.min(trailing)];
                if let Some(i) = add_link(&mut links.targets, raw, raw).filter(|i| *i < 100) {
                    links.indices.push(i);
                    let offset = start + word.find(raw).unwrap();
                    links.spans.push(offset..offset + raw.len());
                }
            }
            return;
        }
        let tag = n.node_name().unwrap_or_default();
        match tag.as_ref() {
            "script" | "style" => return,
            "a" => {
                if let Some(href) = n.attr("href") {
                    let label = clean(&n.text());
                    let start = append(body, &label);
                    let href = href.trim();
                    if !href.is_empty() && !href.starts_with('#') {
                        if let Ok(url) = Url::parse("https://news.ycombinator.com/")
                            .unwrap()
                            .join(href)
                        {
                            if let Some(i) = add_link(&mut links.targets, &label, url.as_str())
                                .filter(|i| *i < 100 && !label.is_empty())
                            {
                                links.indices.push(i);
                                links.spans.push(start..body.len());
                            }
                        }
                    }
                    return;
                }
            }
            _ => (),
        }
        for child in n.children_it(false) {
            visit(child, depth + 1, body, links)
        }
    }
    let mut links = CommentLinks::default();
    let mut body = String::new();
    if html.contains("://") || html.contains("<a") || html.contains("<A") {
        visit(Document::from(html).root(), 0, &mut body, &mut links);
    } else {
        body = crate::news::plain(html)
    }
    (body, links)
}

fn comment_links(html: &str) -> Vec<(String, String)> {
    comment_text(html).1.targets
}

fn hn_page(id: u64) -> Result<Article> {
    use crate::news;
    let client = news::client();
    let s = news::batch(&client, &[id])?.remove(0);
    let mut links = vec![];
    let mut parts = vec![];
    let title = if s.title.is_empty() {
        format!("Comment by {}", s.by)
    } else {
        parts.push((Kind::Heading, format!("Posted by {}", s.by)));
        if !s.url.is_empty() {
            add_link(&mut links, "Submitted article", &s.url);
            if !links.is_empty() {
                parts.push((
                    Kind::Body,
                    format!("← Links to open the article on {}", s.domain()),
                ))
            }
        }
        s.title.clone()
    };
    if !s.text.is_empty() {
        parts.push((Kind::Body, news::plain(&s.text)));
        for (name, url) in comment_links(&s.text) {
            add_link(&mut links, &name, &url);
        }
    }
    if !s.kids.is_empty() {
        match news::discussion(&client, &s) {
            Ok(replies) => {
                for news::Comment(depth, name, body, urls) in replies.into_iter().take(1998) {
                    parts.push((
                        Kind::Heading,
                        if depth == 0 {
                            name.clone()
                        } else {
                            format!("↳ {name}")
                        },
                    ));
                    parts.push((Kind::Body, body));
                    for (label, url) in urls.targets {
                        if links.len() >= 100 {
                            break;
                        }
                        add_link(&mut links, &format!("{name} · {label}"), &url);
                    }
                }
            }
            Err(_) => parts.push((Kind::Body, "Replies unavailable".into())),
        }
    }
    let minutes = parts
        .iter()
        .map(|(_, text)| text.split_whitespace().count())
        .sum::<usize>()
        .div_ceil(220)
        .max(1);
    Ok(Article {
        title,
        url: format!("https://news.ycombinator.com/item?id={id}"),
        parts,
        links,
        minutes,
    })
}

pub fn load(url: &str, title: &str, post: Option<&str>) -> Result<Article> {
    if let Some(html) = post {
        return parse(html, url, title, true);
    }
    if let Some(id) = hn_id(&checked(url)?) {
        return hn_page(id);
    }
    let mut target = checked(url)?;
    if target.host_str() == Some("arxiv.org") && target.path().starts_with("/pdf/") {
        let path = target.path().replace("/pdf/", "/abs/");
        target.set_path(path.trim_end_matches(".pdf"))
    }
    let (url, html) = fetch(target.as_str())?;
    parse(&html, &url, title, false)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comment_targets() {
        let links = comment_links(
            r#"<a href="https://example.org/a?x=1&amp;y=2">https://example.org/a...</a>
        <a href="item?id=8863">post</a> <a href="/item?id=8863#9224">reply</a>
        https://news.ycombinator.com/item?id=9224 (https://example.org/Foo_(bar))."#,
        );
        assert_eq!(links.len(), 4);
        assert_eq!(links[0].1, "https://example.org/a?x=1&y=2");
        assert!(links[1].1.ends_with("id=8863"));
        assert!(links[2].1.ends_with("id=9224"));
        assert_eq!(links[3].1, "https://example.org/Foo_(bar)");
    }
    #[test]
    fn highlight_only_followable_occurrences() {
        let (text,links)=comment_text("same <a href='/item?id=123'>same</a> <a href='javascript:x'>ignore</a> <a href='/item?id=123'>rép&amp;ly</a> (https://example.org/).");
        assert_eq!(links.targets.len(), 2);
        assert_eq!(links.spans[0].start, 5);
        assert_eq!(
            links
                .spans
                .iter()
                .map(|r| &text[r.clone()])
                .collect::<Vec<_>>(),
            ["same", "rép&ly", "https://example.org/"]
        );
    }
    #[test]
    fn ignore_unreadable_links() {
        assert!(comment_links("<a href='javascript:x'>click</a> http://localhost/ http://127.0.0.1 https://site.org/file.PDF <a href='mailto:a@b'>hi</a>").is_empty());
    }
    #[test]
    fn extraction_keeps_code_and_only_https_photos_in_reading_order() {
        let a=parse("<p>opening</p><pre>let n = 2;</pre><img src='/sample.jpg'><img src='http://example.org/a.png'><p>end</p>","https://example.org/story","sample",true).unwrap();
        assert_eq!(a.parts[1].0, Kind::Code);
        assert_eq!(
            a.parts[2],
            (Kind::Image, "https://example.org/sample.jpg".into())
        );
        assert_eq!(a.parts[3].1, "end");
    }
    #[test]
    fn technical_blog_uses_the_article_body() {
        let html=format!("<html><title>A guide</title><body>Unrelated promotion<article><div class='post-content'><p>{}</p></div></article></body></html>","main text ".repeat(24));
        let a = parse(&html, "https://example.org/guide", "", false).unwrap();
        assert_eq!(a.title, "A guide");
        assert!(!a.parts.iter().any(|(_, s)| s.contains("promotion")));
    }
    #[test]
    fn extract() {
        let html = r#"<html><body><header>Brand</header><nav>Menu</nav><main><article><h1>A story</h1><p>This is the first paragraph, and it has a link to <a href="/more">further reading</a>. It contains useful information for anyone interested in the subject.</p><aside>Promotion</aside><h2>Second part</h2><p>Here is the second paragraph, with more detail and another sentence to keep.</p><pre>let n = 2;</pre></article></main><footer>Footer</footer></body></html>"#;
        let a = parse(html, "https://example.org/test", "A story", false).unwrap();
        let s = format!("{:?}", a.parts);
        for bad in ["Brand", "Menu", "Promotion", "Footer"] {
            assert!(!s.contains(bad))
        }
        assert!(
            s.contains("first paragraph") && s.contains("Second part") && s.contains("let n = 2;")
        );
        assert_eq!(a.links[0].1, "https://example.org/more")
    }
    #[test]
    fn blocked() {
        assert!(!public(std::net::Ipv4Addr::LOCALHOST.into()));
        assert!(!public(std::net::Ipv6Addr::LOCALHOST.into()));
        assert!(checked("file:///etc/hosts").is_err());
        assert!(parse("<nav>Menu</nav>", "https://example.org", "test", false).is_err())
    }
    #[test]
    #[ignore]
    fn live_article() {
        let a = load(
            "https://www.paulgraham.com/avg.html",
            "Beating the Averages",
            None,
        )
        .unwrap();
        assert!(a.minutes > 4 && a.parts.len() > 10);
        println!("{} blocks, {} links", a.parts.len(), a.links.len())
    }
}
