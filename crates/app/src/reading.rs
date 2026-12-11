use super::*;
use crate::article::{self, Article, Kind};
use std::collections::VecDeque;
use std::time::Instant;

#[path = "photos.rs"]
mod photos;
struct PageView {
    photos: photos::Photos,
    anchor: Option<(usize, usize)>,
    face: Face,
    source: String,
    title: String,
    post: Option<String>,
    article: Option<Article>,
    job: Job<Article>,
    lines: Vec<(usize, Kind, String)>,
    block: usize,
    offset: usize,
    shift: Offset,
    size: i32,
}
fn domain(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|s| s.trim_start_matches("www.").to_owned())
        })
        .unwrap_or_default()
}
impl PageView {
    fn start(face: Face, url: String, title: String, post: Option<String>) -> Self {
        let mut p = Self {
            photos: Default::default(),
            anchor: None,
            face,
            source: url,
            title,
            post,
            article: None,
            job: None,
            lines: vec![],
            block: 0,
            offset: 0,
            shift: Offset::default(),
            size: 0,
        };
        p.reload();
        p
    }
    fn reload(&mut self) {
        let (u, t, post) = (self.source.clone(), self.title.clone(), self.post.clone());
        let (tx, rx) = channel();
        let enabled = self.photos.enabled;
        self.photos = Default::default();
        self.photos.enabled = enabled;
        self.article = None;
        self.lines.clear();
        self.block = 0;
        self.offset = 0;
        self.shift.0 = 0.;
        self.job = Some(rx);
        std::thread::Builder::new()
            .name("reader".into())
            .stack_size(4 * 1024 * 1024)
            .spawn(move || {
                let _ = tx.send(article::load(&u, &t, post.as_deref()));
            })
            .ok();
    }
    fn url(&self) -> &str {
        self.article.as_ref().map_or(&self.source, |a| &a.url)
    }
    fn poll(&mut self) -> bool {
        if let Some(result) = receive(&mut self.job) {
            match result {
                Ok(a) => self.article = Some(a),
                Err(_) => crate::log("reader: no readable article"),
            }
            return true;
        }
        false
    }
    fn fill(&mut self, limit: usize) {
        let Some(a) = self.article.as_ref() else {
            return;
        };
        while self.lines.len() < limit && self.block <= a.parts.len() {
            let (kind, body) = if self.block == 0 {
                (Kind::Heading, &a.title)
            } else {
                let (k, s) = &a.parts[self.block - 1];
                (*k, s)
            };
            let size = type_size(self.size, kind, self.block);
            let w = if matches!(kind, Kind::Quote | Kind::Bullet | Kind::Code) {
                1790.
            } else {
                1840.
            };
            let mut add = |line: String| self.lines.push((self.block, kind, line));
            match kind {
                Kind::Image => {
                    if !self.photos.enabled {
                        self.block += 1;
                        continue;
                    }
                    for _ in 0..6 {
                        add(String::new())
                    }
                }
                Kind::Code => {
                    for raw in body.lines() {
                        let indent = " ".repeat((raw.len() - raw.trim_start().len()).min(18));
                        let mut line = indent;
                        for word in raw.trim_start().split_inclusive(' ') {
                            if self.face.width(&line, size, false)
                                + self.face.width(word, size, false)
                                > w
                                && !line.trim().is_empty()
                            {
                                add(std::mem::take(&mut line))
                            }
                            if self.face.width(word, size, false) > w {
                                for c in word.chars() {
                                    if self.face.width(&line, size, false) > w - 50. {
                                        add(std::mem::take(&mut line))
                                    }
                                    line.push(c)
                                }
                            } else {
                                line.push_str(word)
                            }
                        }
                        add(line)
                    }
                }
                _ => {
                    let text = if kind == Kind::Bullet {
                        format!("•  {body}")
                    } else {
                        body.clone()
                    };
                    for l in self.face.wrap(&text, w, size, kind == Kind::Heading) {
                        add(l)
                    }
                }
            }
            if kind != Kind::Bullet {
                add(String::new())
            }
            self.block += 1
        }
    }
    fn prepare(&mut self, font: i32, rows: usize) {
        if self.size != font {
            let anchor = self.lines.get(self.offset).map_or(0, |l| l.0);
            self.size = font;
            self.lines.clear();
            self.block = 0;
            self.offset = 0;
            self.shift.0 = 0.;
            if self.article.is_some() {
                while self.block < anchor {
                    self.fill(self.lines.len() + 1)
                }
                self.offset = self.lines.len()
            }
        }
        if let Some((b, l)) = self.anchor.take_if(|_| self.article.is_some()) {
            let count = self.article.as_ref().unwrap().parts.len();
            if b <= count {
                while self.block <= b {
                    self.fill(self.lines.len() + 1)
                }
                let start = self.lines.partition_point(|v| v.0 < b);
                let end = self.lines.partition_point(|v| v.0 <= b);
                self.offset = (start + l.min(100000)).min(end.saturating_sub(1))
            }
        }
        self.fill(self.offset + rows + 1);
        self.offset = self.offset.min(self.lines.len().saturating_sub(rows));
    }
    fn scroll(&mut self, font: i32, delta: isize) {
        self.shift.0 = 0.;
        let rows = capacity(font);
        self.prepare(font, rows);
        let target = self.offset.saturating_add_signed(delta);
        self.fill(target + rows + 1);
        self.offset = target.min(self.lines.len().saturating_sub(rows));
    }
    fn draw(&mut self, font: i32, motion: f32) {
        let rows = capacity(font);
        self.prepare(font, rows);
        let Some(a) = &self.article else {
            let wait = self.job.is_some();
            label(34., 342., 27, ORANGE, true, &domain(&self.source));
            label(
                34.,
                402.,
                42,
                TEXT_GREY,
                true,
                if wait {
                    "Finding the story…"
                } else {
                    "No readable article found"
                },
            );
            label(
                34.,
                481.,
                29,
                DIM,
                false,
                if wait {
                    "Back to cancel"
                } else {
                    "OK   Show QR code      Red   Retry      Right   Comments      Back   Return"
                },
            );
            return;
        };
        if self.photos.full.is_some() {
            self.photos.zoomed();
            return;
        }
        self.photos.visible.clear();
        let total = a.parts.len() + 1;
        let end = self.offset + rows >= self.lines.len() && self.block >= total;
        let pct = if end {
            100
        } else {
            let (idx, _, _) = &self.lines[self.offset];
            let first = self.lines.partition_point(|l| l.0 < *idx);
            let last = self.lines.partition_point(|l| l.0 <= *idx);
            (((*idx as f32 + (self.offset - first) as f32 / (last - first) as f32) * 100.
                / total as f32) as usize)
                .min(99)
        };
        label(
            32.,
            9.,
            26,
            ORANGE,
            true,
            &short(&domain(&a.url), 800., 26, true),
        );
        let meta = format!("{} min read    ·    {pct}%", a.minutes);
        label(1888. - width(&meta, 24, false), 11., 24, DIM, false, &meta);
        rect(32., 49., 1856., 4., 2., PANEL);
        if pct > 0 {
            rect(32., 49., 1856. * pct as f32 / 100., 4., 2., ORANGE)
        }
        let lh = line_height(font);
        let top = self.offset as f32 + self.shift.0 + motion;
        let shift = Offset(top.fract()).pixels(lh);
        gfx::clip_set(24., 63., 1872., rows as f32 * lh + 3.);
        for (i, (b, k, s)) in self
            .lines
            .iter()
            .skip(top.floor() as usize)
            .take(rows + usize::from(shift > 0.))
            .enumerate()
        {
            let y = 63. + i as f32 * lh - shift;
            let size = type_size(font, *k, *b);
            if *k == Kind::Image {
                if !self.photos.visible.iter().any(|e| e.0 == *b) {
                    let first = self.lines.partition_point(|l| l.0 < *b);
                    let y = 63. + (first as f32 - top) * lh;
                    self.photos.render(*b, &a.parts[*b - 1].1, y, 6. * lh)
                }
                continue;
            }
            let (x, color) = match k {
                Kind::Quote => {
                    if !s.is_empty() {
                        rect(37., y, 4., lh, 1., ORANGE)
                    }
                    (64., DIM)
                }
                Kind::Code if !s.is_empty() => {
                    rect(32., y, 1856., lh, 0., PANEL);
                    photos::syntax(self.face, 54., y, size, s);
                    continue;
                }
                Kind::Heading if *b != 0 => (34., ORANGE),
                _ => (34., TEXT_GREY),
            };
            self.face.label(x, y, size, color, *k == Kind::Heading, s);
        }
        gfx::clip_clear();
        rect(32., 1016., 1856., 1., 0., PANEL);
        label(
            34.,
            1031.,
            24,
            DIM,
            false,
            &format!(
                "←  Links ({})      →  Comments      CH  Page",
                a.links.len()
            ),
        );
        label(
            884.,
            1031.,
            24,
            ORANGE,
            true,
            &format!("0   Font    {}%", (font * 100 + 14) / 29),
        );
        label(692., 1031., 24, ORANGE, true, "1   Tools");
        label(1190., 1031., 24, TEXT_GREY, true, "OK  QR");
        label(1440., 1031., 24, [1., 0.82, 0.23, 1.], true, "A−");
        label(1540., 1031., 24, [0.31, 0.62, 1., 1.], true, "A+");
        label(1810., 1031., 24, DIM, false, "Back");
    }
}
fn type_size(font: i32, k: Kind, idx: usize) -> i32 {
    match k {
        Kind::Heading if idx == 0 => font + 6,
        Kind::Heading => font + 2,
        Kind::Code => font - 3,
        _ => font,
    }
}
fn line_height(font: i32) -> f32 {
    (font as f32 * 1.48).ceil()
}
fn capacity(font: i32) -> usize {
    (946. / line_height(font)).floor() as usize
}

#[derive(Default)]
pub(super) struct Reading {
    face: Face,
    pub(super) press: Option<Instant>,
    stack: Vec<PageView>,
    pub(super) marks: VecDeque<(String, usize, usize)>,
    images: bool,
    links: Option<usize>,
    comment_links: Vec<(String, String)>,
}
impl Reading {
    pub(super) fn restore(&mut self, l: &library::Library) {
        self.marks = l.pages.clone();
        self.images = l.images
    }
    pub(super) fn depth(&self) -> usize {
        self.stack.len()
    }
    pub(super) fn images(&mut self, on: bool) {
        self.images = on;
        for p in &mut self.stack {
            p.photos = Default::default();
            p.photos.enabled = on;
            p.size = 0
        }
    }
    pub(super) fn zoom_input(&mut self, k: &InputKind<u32>) -> bool {
        if self.links.is_some() {
            return false;
        }
        let Some(p) = self.stack.last_mut() else {
            return false;
        };
        if p.photos.full.is_some() {
            if matches!(
                k,
                InputKind::Click { .. }
                    | InputKind::Key {
                        edge: Edge::Down,
                        ..
                    }
            ) {
                p.photos.full = None
            }
            return true;
        }
        if let InputKind::Click { y, .. } = *k {
            if (63.0..1016.).contains(&y) {
                return p.photos.enlarge(Some(y));
            }
        }
        false
    }
    pub(super) fn zoom(&mut self) {
        if let Some(p) = self.stack.last_mut() {
            p.photos.enlarge(None);
        }
    }
    pub(super) fn position(&self) -> Option<(&str, usize, usize)> {
        let p = self.stack.last()?;
        let b = p.lines.get(p.offset)?.0;
        Some((
            &p.source,
            b,
            p.offset - p.lines.partition_point(|v| v.0 < b),
        ))
    }
    pub(super) fn set_face(&mut self, face: Face) {
        self.face = face;
        for p in self.stack.iter_mut() {
            p.face = face;
            p.size = 0;
        }
    }
    pub(super) fn can_glide(&self) -> bool {
        self.links.is_none()
            && self
                .stack
                .last()
                .is_some_and(|p| p.article.is_some() && p.photos.full.is_none())
    }
    pub(super) fn glide(&mut self, delta: f32, font: i32) -> bool {
        let Some(p) = self.stack.last_mut() else {
            return false;
        };
        let rows = capacity(font);
        p.prepare(font, rows);
        p.fill(p.offset + rows + 3);
        let below = p.lines.len().saturating_sub(p.offset + rows);
        let before = p.shift.0;
        let n = p.shift.advance(delta, p.offset, below);
        p.offset = p.offset.saturating_add_signed(n);
        n != 0 || p.shift.0 != before
    }

    pub(super) fn active(&self) -> bool {
        !self.stack.is_empty() || self.links.is_some()
    }
    fn link_list(&self) -> &[(String, String)] {
        self.stack
            .last()
            .and_then(|p| p.article.as_ref())
            .map_or(&self.comment_links, |a| &a.links)
    }
    fn dismiss_links(&mut self) {
        self.links = None;
        self.comment_links.clear();
    }
    pub(super) fn url(&self) -> Option<&str> {
        self.stack.last().map(PageView::url)
    }
    pub(super) fn poll(&mut self) -> bool {
        self.stack
            .last_mut()
            .is_some_and(|p| p.poll() | p.photos.poll())
    }
    pub(super) fn push(&mut self, url: String, title: String, post: Option<String>) {
        let anchor = self.marks.iter().find(|m| m.0 == url).map(|m| (m.1, m.2));
        let mut p = PageView::start(self.face, url, title, post);
        p.anchor = anchor;
        p.photos.enabled = self.images;
        // Keep only the foreground page's textures on the TV.
        if let Some(prev) = self.stack.last_mut() {
            prev.photos = Default::default();
            prev.photos.enabled = self.images;
        }
        if self.stack.len() >= 5 {
            self.stack.remove(1);
        }
        self.stack.push(p);
        self.dismiss_links();
    }
    fn pop(&mut self) {
        self.dismiss_links();
        self.stack.pop();
    }
    fn close(&mut self) {
        while self.active() {
            self.pop()
        }
    }
    pub(super) fn draw(&mut self, font: i32, motion: f32) {
        if let Some(i) = self.links {
            let links = self.link_list();
            label(
                34.,
                17.,
                36,
                TEXT_GREY,
                true,
                if self.stack.is_empty() {
                    "Links in this comment"
                } else {
                    "Links in this story"
                },
            );
            let top = i.saturating_sub(8);
            for (j, (title, url)) in links.iter().enumerate().skip(top).take(9) {
                let y = 82. + (j - top) as f32 * 102.;
                if i == j {
                    rect(16., y, 1888., 96., 15., PANEL)
                }
                label(
                    34.,
                    y + 10.,
                    31,
                    if i == j { ORANGE } else { TEXT_GREY },
                    true,
                    &short(title, 1840., 31, true),
                );
                label(34., y + 55., 24, DIM, false, &short(url, 1840., 24, false))
            }
            label(
                34.,
                1031.,
                24,
                DIM,
                false,
                if links.is_empty() {
                    "No links in this story. Back to return."
                } else {
                    "OK  Read link       Back  Return"
                },
            );
        } else if let Some(p) = self.stack.last_mut() {
            p.draw(font, motion)
        }
    }
}
impl Reader {
    pub(super) fn selected_links(&self) -> &[(String, String)] {
        if self.focus == Focus::Comments {
            if let Some(block) = self.thread.blocks.get(self.thread.selected) {
                return &block.comment.3.targets;
            }
        }
        &[]
    }
    pub(super) fn open_article(&mut self) {
        match self.selected_links() {
            [] if self.focus != Focus::Stories => return,
            [] => (),
            [(_, url)] => return self.reading.push(url.clone(), String::new(), None),
            links => {
                self.reading.comment_links = links.to_vec();
                self.reading.links = Some(0);
                return;
            }
        }
        if let Some(s) = self.list.get(self.row) {
            self.reading.push(
                s.link(),
                s.title.clone(),
                s.url.is_empty().then(|| s.text.clone()),
            )
        }
    }
    pub(super) fn read_input(&mut self, k: InputKind<u32>) {
        let font = self.style(Pane::Article).px();
        let mut key = Key::Other;
        let mut code = 0;
        let mut sym = 0;
        match k {
            InputKind::Key {
                key: k,
                edge: Edge::Down | Edge::Repeat,
                wcode,
                sym: s,
                ..
            } => {
                if matches!(s, 0) && wcode == 0 && k == Key::Other {
                    return;
                }
                key = k;
                code = wcode;
                sym = s;
            }
            InputKind::Wheel { dy } => key = if dy > 0. { Key::Up } else { Key::Down },
            InputKind::Click { x, y, .. } => {
                if let Some(idx) = self.reading.links {
                    if (82.0..1000.).contains(&y) {
                        self.reading.links =
                            Some(idx.saturating_sub(8) + ((y - 82.) / 102.) as usize);
                        key = Key::Ok
                    } else {
                        key = Key::Back
                    }
                } else if y > 1016. {
                    match x as i32 {
                        0..=191 => key = Key::Left,
                        192..=505 => key = Key::Right,
                        506..=1385 => key = Key::Ok,
                        1386..=1510 => code = 488,
                        1511..=1650 => code = 489,
                        _ => key = Key::Back,
                    }
                } else {
                    key = if y < 530. { Key::Up } else { Key::Down }
                }
            }
            _ => return,
        }
        if let Some(i) = self.reading.links {
            let links = self.reading.link_list();
            match key {
                Key::Back | Key::Right => self.reading.dismiss_links(),
                Key::Up => self.reading.links = Some(i.saturating_sub(1)),
                Key::Down => self.reading.links = Some((i + 1).min(links.len().saturating_sub(1))),
                Key::Ok => {
                    if let Some((_, url)) = links.get(i) {
                        let url = url.clone();
                        self.reading.push(url, String::new(), None)
                    } else {
                        self.reading.dismiss_links()
                    }
                }
                _ => (),
            }
            return;
        }
        let Some(p) = self.reading.stack.last_mut() else {
            return;
        };
        match key {
            Key::Back => self.reading.pop(),
            Key::Right => {
                self.reading.close();
                self.focus = Focus::Comments
            }
            Key::Left if p.article.is_some() => self.reading.links = Some(0),
            Key::Up | Key::Down => {
                let old = p.offset as f32 + p.shift.0;
                p.scroll(font, if key == Key::Up { -3 } else { 3 });
                if matches!(k, InputKind::Key { .. }) {
                    self.scroll_motion.retarget(p.offset as f32 - old);
                }
            }
            Key::Ok => self.show_qr(),
            _ if matches!(code, 405 | 488) || matches!(sym, 45 | 0x4000003c) => self.resize(-1),
            _ if matches!(code, 406 | 489) || matches!(sym, 43 | 61 | 0x4000003d) => self.resize(1),
            _ if matches!(code, 403 | 486) || sym == 114 => p.reload(),
            _ => {
                if let Some(dir) = plx_ui::consts::page_dir(sym, code) {
                    p.scroll(font, dir as isize * (capacity(font) - 1) as isize)
                }
            }
        }
    }
}
