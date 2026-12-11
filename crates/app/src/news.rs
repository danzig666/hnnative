use anyhow::{ensure, Result};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
const API: &str = "https://hacker-news.firebaseio.com/v0";
pub const FEEDS: [&str; 8] = [
    "Top", "New", "Best", "Ask", "Show", "Jobs", "Saved", "History",
];
#[derive(Clone, Debug, Deserialize, Serialize, Default)]
#[serde(default)]
pub struct Story {
    pub id: u64,
    pub title: String,
    pub by: String,
    pub time: u64,
    pub url: String,
    pub score: u64,
    pub descendants: u64,
    pub text: String,
    pub kids: Vec<u64>,
    dead: bool,
    deleted: bool,
}
impl Story {
    pub fn link(&self) -> String {
        if self.url.starts_with("https://") || self.url.starts_with("http://") {
            self.url.clone()
        } else {
            format!("https://news.ycombinator.com/item?id={}", self.id)
        }
    }
    pub fn domain(&self) -> String {
        reqwest::Url::parse(&self.link())
            .ok()
            .and_then(|u| {
                u.host_str()
                    .map(|s| s.trim_start_matches("www.").to_owned())
            })
            .unwrap_or_default()
    }
}
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in s.chars() {
        match c {
            '<' => {
                tag = true;
                out.push(' ')
            }
            '>' => tag = false,
            _ if !tag && c != '\0' => out.push(c),
            _ => (),
        }
    }
    html_escape::decode_html_entities(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Node {
    id: u64,
    author: Option<String>,
    text: Option<String>,
    children: Vec<Node>,
}
#[derive(Default)]
pub struct CommentLinks {
    pub id: u64,
    pub indices: Vec<usize>,
    pub targets: Vec<(String, String)>,
    pub spans: Vec<std::ops::Range<usize>>,
}
pub struct Comment(pub usize, pub String, pub String, pub CommentLinks);
impl Comment {
    pub fn from_html(depth: usize, name: String, html: &str) -> Self {
        let (body, links) = crate::article::comment_text(html);
        Self(depth, name, body, links)
    }
}
fn flatten(node: Node, depth: usize, out: &mut Vec<Comment>) {
    if let Some(body) = node.text.filter(|t| !t.is_empty()) {
        out.push(Comment::from_html(
            depth,
            node.author.unwrap_or_else(|| "[deleted]".into()),
            &body,
        ));
        out.last_mut().unwrap().3.id = node.id;
    }
    for child in node.children {
        flatten(child, depth + 1, out)
    }
}
pub fn client() -> Client {
    Client::builder()
        .user_agent("hnnative/0.14 (webOS)")
        .timeout(Duration::from_secs(12))
        .build()
        .unwrap()
}
fn item(c: &Client, id: u64) -> Result<Story> {
    Ok(c.get(format!("{API}/item/{id}.json"))
        .send()?
        .error_for_status()?
        .json()?)
}
pub fn feed(c: &Client, index: usize) -> Result<Vec<u64>> {
    let name = ["top", "new", "best", "ask", "show", "job"][index];
    let ids: Vec<u64> = c
        .get(format!("{API}/{name}stories.json"))
        .send()?
        .error_for_status()?
        .json()?;
    ensure!(!ids.is_empty(), "No stories returned");
    Ok(ids)
}
pub fn batch(c: &Client, ids: &[u64]) -> Result<Vec<Story>> {
    let rows = std::thread::scope(|scope| {
        let handles: Vec<_> = ids
            .iter()
            .map(|&id| scope.spawn(move || item(c, id)))
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok()?.ok())
            .filter(|s| !s.dead && !s.deleted)
            .collect::<Vec<_>>()
    });
    ensure!(!rows.is_empty(), "Could not load items");
    Ok(rows)
}
pub fn discussion(c: &Client, s: &Story) -> Result<Vec<Comment>> {
    let mut out = vec![];
    if let Ok(root) = c
        .get(format!("https://hn.algolia.com/api/v1/items/{}", s.id))
        .send()
        .and_then(|r| r.error_for_status()?.json::<Node>())
    {
        if root.id == s.id {
            for child in root.children {
                flatten(child, 0, &mut out)
            }
            if !out.is_empty() {
                return Ok(out);
            }
        }
    }
    let fresh = item(c, s.id)?;
    for group in fresh.kids.chunks(6).take(4) {
        for r in batch(c, group)? {
            out.push(Comment::from_html(0, r.by, &r.text));
            out.last_mut().unwrap().3.id = r.id;
        }
    }
    if !out.is_empty() {
        out.insert(0,Comment(0,"Live preview".into(),"Showing up to 24 top-level replies from Hacker News. Refresh later for the full thread.".into(), Default::default()))
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn html() {
        assert_eq!(
            plain("<p>A &amp; B</p><a href='test'>link</a>"),
            "A & B link"
        )
    }
    #[test]
    fn nested() {
        let n: Node =
            serde_json::from_str(r#"{"author":null,"children":[{"author":"ab","text":"hello"}]}"#)
                .unwrap();
        let mut v = vec![];
        flatten(n, 0, &mut v);
        assert_eq!(v[0].0, 1)
    }
    #[test]
    fn safe_link() {
        assert!(Story {
            id: 123,
            url: "javascript:test".into(),
            ..Default::default()
        }
        .link()
        .ends_with("id=123"))
    }
    #[test]
    #[ignore]
    fn live() {
        let c = client();
        for i in 0..6 {
            let ids = feed(&c, i).unwrap();
            let items = batch(&c, &ids[..6]).unwrap();
            assert!(!items[0].title.is_empty());
            if i == 0 {
                let s = items.iter().find(|x| x.descendants > 0).unwrap();
                assert!(!discussion(&c, s).unwrap().is_empty())
            }
        }
    }
}
