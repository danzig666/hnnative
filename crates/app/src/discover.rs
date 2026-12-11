use super::*;
use anyhow::{ensure, Result};
use reqwest::blocking::Client;
use serde_json::Value;
#[derive(Clone, Debug)]
pub(super) enum Query {
    Search(String, bool),
    Time(u64, u64),
    Related(String, u64),
    Profile(String),
    By(String, bool),
    Wiki(String),
}
#[derive(Clone)]
pub(super) struct Hit {
    pub title: String,
    pub desc: String,
    pub url: String,
}
fn string(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or("").to_string()
}
pub(super) fn year_start(year: u64) -> u64 {
    let y = year - 1;
    ((year - 1970) * 365 + (y / 4 - y / 100 + y / 400) - (1969 / 4 - 1969 / 100 + 1969 / 400))
        * 86400
}
pub(super) fn year(now: u64) -> u64 {
    (2006..=2200)
        .rev()
        .find(|&y| year_start(y) <= now)
        .unwrap_or(2006)
}
fn canonical(s: &str) -> String {
    reqwest::Url::parse(s)
        .map(|u| {
            format!(
                "{}{}{}",
                u.host_str().unwrap_or("").trim_start_matches("www."),
                u.path().trim_end_matches('/'),
                u.query().map(|q| format!("?{q}")).unwrap_or_default()
            )
        })
        .unwrap_or_default()
}
pub(super) fn lookup(c: &Client, q: Query) -> Result<Vec<Hit>> {
    if let Query::Profile(name) = &q {
        ensure!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')),
            "bad author"
        );
        let v: Value = c
            .get(format!(
                "https://hacker-news.firebaseio.com/v0/user/{name}.json"
            ))
            .send()?
            .error_for_status()?
            .json()?;
        ensure!(v["karma"].is_number(), "No profile");
        let about = news::plain(&string(&v, "about"));
        let mut rows = vec![
            Hit {
                title: "Submissions".into(),
                desc: format!(
                    "{} karma   ·   Joined {} ago",
                    v["karma"],
                    age(v["created"].as_u64().unwrap_or(0))
                ),
                url: String::new(),
            },
            Hit {
                title: "Comments".into(),
                desc: format!("Recent replies by {name}"),
                url: String::new(),
            },
        ];
        let mut line = String::new();
        for word in about.split_whitespace() {
            if line.chars().count() + word.chars().count() > 68 && !line.is_empty() {
                rows.push(Hit {
                    title: std::mem::take(&mut line),
                    desc: String::new(),
                    url: String::new(),
                })
            }
            if !line.is_empty() {
                line.push(' ')
            }
            line.push_str(word)
        }
        if !line.is_empty() {
            rows.push(Hit {
                title: line,
                desc: String::new(),
                url: String::new(),
            })
        }
        return Ok(rows);
    }
    if let Query::Wiki(term) = &q {
        let v: Value = c
            .get("https://en.wikipedia.org/w/api.php")
            .query(&[
                ("action", "opensearch"),
                ("search", term.as_str()),
                ("limit", "20"),
                ("format", "json"),
            ])
            .send()?
            .error_for_status()?
            .json()?;
        return Ok(v[1]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter_map(|(i, name)| {
                Some(Hit {
                    title: name.as_str()?.into(),
                    url: v[3][i].as_str()?.into(),
                    desc: "Wikipedia   ·   Read article".into(),
                })
            })
            .collect());
    }
    let endpoint = if matches!(q, Query::By(..)) {
        "search_by_date"
    } else {
        "search"
    };
    let mut req = c
        .get(format!("https://hn.algolia.com/api/v1/{endpoint}"))
        .query(&[("hitsPerPage", "100")]);
    let tag = |comments: bool| if comments { "comment" } else { "story" };
    req = match &q {
        Query::Search(text, comments) => {
            req.query(&[("query", text.as_str()), ("tags", tag(*comments))])
        }
        Query::Time(start, end) => req.query(&[
            ("tags", "story"),
            (
                "numericFilters",
                &format!("created_at_i>={start},created_at_i<{end}"),
            ),
        ]),
        Query::Related(url, _) => req.query(&[
            ("query", canonical(url).as_str()),
            ("tags", "story"),
            ("restrictSearchableAttributes", "url"),
        ]),
        Query::By(name, comments) => {
            req.query(&[("tags", format!("{},author_{name}", tag(*comments)))])
        }
        _ => unreachable!(),
    };
    let v: Value = req.send()?.error_for_status()?.json()?;
    let mut rows = vec![];
    for h in v["hits"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("No hits field"))?
    {
        let id = string(h, "objectID");
        if id.parse::<u64>().is_err() {
            continue;
        }
        if let Query::Related(url, skip) = &q {
            if id == skip.to_string() || canonical(&string(h, "url")) != canonical(url) {
                continue;
            }
        }
        let mut title = string(h, "title");
        let comment = title.is_empty();
        if comment {
            title = news::plain(&string(h, "comment_text"))
        }
        if title.is_empty() {
            continue;
        }
        let summary = if comment {
            string(h, "story_title")
        } else {
            format!(
                "{} points    ·    {} replies",
                h["points"], h["num_comments"]
            )
        };
        rows.push(Hit {
            title,
            desc: format!(
                "{}    ·    {} ago    ·    {summary}",
                string(h, "author"),
                age(h["created_at_i"].as_u64().unwrap_or(0))
            ),
            url: format!("https://news.ycombinator.com/item?id={id}"),
        })
    }
    Ok(rows)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        assert_eq!(year_start(2024), 1704067200);
        assert_eq!(year(1704067199), 2023);
    }
    #[test]
    #[ignore]
    fn live_discovery() {
        let c = news::client();
        for q in [
            Query::Profile("pg".into()),
            Query::By("pg".into(), true),
            Query::By("pg".into(), false),
            Query::Wiki("Rust".into()),
            Query::Search("rust".into(), true),
            Query::Search("rust".into(), false),
            Query::Time(year_start(2020), year_start(2021)),
            Query::Related("https://www.paulgraham.com/avg.html".into(), 0),
        ] {
            let r = lookup(&c, q.clone());
            assert!(
                r.as_ref().is_ok_and(|v| !v.is_empty()),
                "{q:?} {:?}",
                r.err()
            )
        }
    }
}
