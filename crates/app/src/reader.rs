use crate::news::{self, Comment, Story, FEEDS};
use plx_gfx::{gfx, text};
use plx_machine::machine::{Edge, InputKind, Key};
use qrcode::{Color, QrCode};
use std::{
    ffi::CString,
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
    time::{SystemTime, UNIX_EPOCH},
};
type Ink = [f32; 4];
const WHITE: Ink = [0.97, 0.97, 0.96, 1.];
const DIM: Ink = [0.66, 0.71, 0.78, 1.];
const ORANGE: Ink = [1., 0.49, 0.19, 1.];
const PANEL: Ink = [0.092, 0.111, 0.146, 1.];
const DARK: Ink = [0.05, 0.06, 0.08, 1.];
fn rect(x: f32, y: f32, w: f32, h: f32, r: f32, c: Ink) {
    gfx::draw_rrect(x, y, w, h, r, r, c.as_ptr())
}
fn label(x: f32, y: f32, size: i32, c: Ink, b: bool, s: &str) {
    let t = CString::new(s.replace('\0', "")).unwrap();
    text::draw_text(
        t.as_ptr(),
        x,
        y,
        size,
        c.as_ptr(),
        0,
        b as i32,
        gfx::Zoom::NONE,
    );
}
fn width(s: &str, size: i32, b: bool) -> f32 {
    let t = CString::new(s.replace('\0', "")).unwrap();
    text::text_width(t.as_ptr(), size, b as i32)
}
fn wrap(s: &str, w: f32, size: i32, b: bool) -> Vec<String> {
    let mut lines = vec![];
    let mut line = String::new();
    for word in s.split_whitespace() {
        if !line.is_empty() && width(&format!("{line} {word}"), size, b) > w {
            lines.push(std::mem::take(&mut line))
        }
        if !line.is_empty() {
            line.push(' ')
        }
        if word.len() > 30 && width(word, size, b) > w {
            for c in word.chars() {
                if width(&format!("{line}{c}"), size, b) > w {
                    lines.push(std::mem::take(&mut line))
                }
                line.push(c)
            }
        } else {
            line.push_str(word)
        }
    }
    if !line.is_empty() {
        lines.push(line)
    }
    lines
}
fn short(s: &str, w: f32, size: i32, b: bool) -> String {
    if width(s, size, b) <= w {
        return s.to_owned();
    }
    let mut t = String::new();
    for c in s.chars() {
        if width(&format!("{t}{c}…"), size, b) > w {
            break;
        }
        t.push(c)
    }
    t.push('…');
    t
}
fn age(t: u64) -> String {
    let m = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .saturating_sub(t)
        / 60;
    if m < 60 {
        format!("{m}m")
    } else if m < 1440 {
        format!("{}h", m / 60)
    } else {
        format!("{}d", m / 1440)
    }
}
enum Response {
    Page(Vec<u64>, Vec<Story>, usize),
    Thread(Vec<Comment>),
}
type Reply = anyhow::Result<Response>;
struct Line(usize, bool, String);
pub struct Reader {
    client: reqwest::blocking::Client,
    file: PathBuf,
    saved: Vec<Story>,
    tab: usize,
    ids: Vec<u64>,
    next: usize,
    list: Vec<Story>,
    row: usize,
    top: usize,
    thread: bool,
    lines: Vec<Line>,
    scroll: usize,
    pending: Option<Receiver<Reply>>,
    status: String,
    qr: Option<(u64, QrCode)>,
}
impl Reader {
    pub fn new(dir: PathBuf) -> Self {
        let file = dir.join("saved.json");
        let saved = std::fs::read(&file)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        let mut r = Self {
            client: news::client(),
            file,
            saved,
            tab: 0,
            ids: vec![],
            next: 0,
            list: vec![],
            row: 0,
            top: 0,
            thread: false,
            lines: vec![],
            scroll: 0,
            pending: None,
            status: String::new(),
            qr: None,
        };
        r.select(0);
        r
    }
    fn request(&mut self, job: impl FnOnce(&reqwest::blocking::Client) -> Reply + Send + 'static) {
        let (tx, rx) = channel();
        self.pending = Some(rx);
        self.status = "Loading…".into();
        let c = self.client.clone();
        std::thread::spawn(move || {
            let _ = tx.send(job(&c));
        });
    }
    fn select(&mut self, tab: usize) {
        self.tab = tab;
        self.row = 0;
        self.top = 0;
        self.thread = false;
        self.list.clear();
        self.ids.clear();
        self.next = 0;
        self.pending = None;
        self.status.clear();
        if tab == 6 {
            self.list = self.saved.clone();
            if self.list.is_empty() {
                self.status = "Save a story with the green button.".into()
            }
        } else {
            self.more()
        }
    }
    fn more(&mut self) {
        let (tab, start, ids) = (self.tab, self.next, self.ids.clone());
        self.request(move |c| {
            let ids = if ids.is_empty() {
                news::feed(c, tab)?
            } else {
                ids
            };
            let end = (start + 8).min(ids.len());
            let rows = news::batch(c, &ids[start..end])?;
            Ok(Response::Page(ids, rows, end))
        })
    }
    fn add(&mut self, Comment(d, name, body): Comment) {
        let depth = d.min(6);
        self.lines.push(Line(depth, true, name));
        for line in wrap(&body, 1020. - depth as f32 * 26., 29, false) {
            self.lines.push(Line(depth, false, line))
        }
        self.lines.push(Line(depth, false, String::new()))
    }
    fn open(&mut self) {
        let Some(s) = self.list.get(self.row).cloned() else {
            if self.pending.is_none() {
                self.select(self.tab)
            }
            return;
        };
        self.thread = true;
        self.lines.clear();
        self.scroll = 0;
        if !s.text.is_empty() {
            self.add(Comment(
                0,
                format!("{}   •   Original post", s.by),
                news::plain(&s.text),
            ))
        }
        self.request(move |c| news::discussion(c, &s).map(Response::Thread))
    }
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.pending else {
            return false;
        };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(anyhow::anyhow!("worker stopped")),
        };
        self.pending = None;
        self.status.clear();
        match result {
            Ok(Response::Page(ids, rows, end)) => {
                self.ids = ids;
                self.next = end;
                self.list.extend(rows)
            }
            Ok(Response::Thread(v)) => {
                if v.is_empty() {
                    self.status = "No comments yet".into()
                }
                for c in v {
                    self.add(c)
                }
            }
            Err(e) => {
                crate::log(&e.to_string());
                self.status = "Could not load. Press red to retry.".into()
            }
        }
        true
    }
    fn save(&mut self) {
        let Some(s) = self.list.get(self.row).cloned() else {
            return;
        };
        let mut saved = self.saved.clone();
        if let Some(i) = saved.iter().position(|v| v.id == s.id) {
            saved.remove(i);
        } else {
            saved.insert(0, s)
        }
        let tmp = self.file.with_extension("tmp");
        if std::fs::write(&tmp, serde_json::to_vec(&saved).unwrap())
            .and_then(|_| std::fs::rename(tmp, &self.file))
            .is_err()
        {
            self.status = "Could not save on this device".into();
            return;
        }
        self.saved = saved;
        if self.tab == 6 {
            self.select(6)
        }
    }
    fn step(&mut self, dir: isize) {
        if self.thread {
            self.scroll = self
                .scroll
                .saturating_add_signed(dir * 3)
                .min(self.lines.len().saturating_sub(18));
            return;
        }
        self.row = self
            .row
            .saturating_add_signed(dir)
            .min(self.list.len().saturating_sub(1));
        self.top = self.top.min(self.row).max(self.row.saturating_sub(5));
        if self.row + 4 >= self.list.len() && self.next < self.ids.len() && self.pending.is_none() {
            self.more()
        }
    }
    fn back(&mut self) -> bool {
        if !self.thread {
            return false;
        }
        self.thread = false;
        self.pending = None;
        self.status.clear();
        self.step(0);
        true
    }
    pub fn input(&mut self, k: InputKind<u32>) -> bool {
        match k {
            InputKind::Key {
                edge: Edge::Repeat,
                key: Key::Ok | Key::Other | Key::Back | Key::Right | Key::Left,
                ..
            } => (),
            InputKind::Key {
                key,
                edge: Edge::Down | Edge::Repeat,
                wcode,
                sym,
                ..
            } => match key {
                Key::Up => self.step(-1),
                Key::Down => self.step(1),
                Key::Left if self.thread => return self.back(),
                Key::Left => self.select((self.tab + 6) % 7),
                Key::Right if !self.thread => self.select((self.tab + 1) % 7),
                Key::Back => return self.back(),
                Key::Ok if !self.thread => self.open(),
                Key::Ok => self.step(5),
                _ if matches!(wcode, 404 | 487) || matches!(sym, 115 | 0x4000003b) => self.save(),
                _ if matches!(wcode, 403 | 486) || matches!(sym, 114 | 0x4000003a) => {
                    if self.thread {
                        self.open()
                    } else {
                        self.select(self.tab)
                    }
                }
                _ => (),
            },
            InputKind::Wheel { dy } => self.step(if dy > 0. { -1 } else { 1 }),
            InputKind::Click { x, y, .. } => {
                if y > 955. {
                    if x < 430. {
                        if self.thread {
                            self.open()
                        } else {
                            self.select(self.tab)
                        }
                    } else if x < 780. {
                        self.save()
                    } else if self.thread {
                        return self.back();
                    } else {
                        self.open()
                    }
                } else if y < 145. && x >= 490. && x < 1820. {
                    self.select(((x - 490.) / 190.) as usize)
                } else if self.thread {
                    self.step(if y < 530. { -3 } else { 3 })
                } else if x < 1150. && y >= 160. && y < 940. {
                    let i = self.top + ((y - 160.) / 130.) as usize;
                    if i < self.list.len() {
                        self.row = i;
                        self.open()
                    }
                } else if x >= 1150. {
                    self.open()
                }
            }
            InputKind::Pointer { x, y, .. }
                if !self.thread && x < 1150. && (160.0..940.0).contains(&y) =>
            {
                let i = self.top + ((y - 160.) / 130.) as usize;
                if i < self.list.len() {
                    self.row = i
                }
            }
            _ => (),
        }
        true
    }
    pub fn draw(&mut self) {
        rect(98., 57., 62., 62., 14., ORANGE);
        label(113., 61., 42, WHITE, true, "H");
        label(178., 60., 42, WHITE, true, "hnnative");
        for (i, name) in FEEDS.iter().enumerate() {
            let x = 490. + 190. * i as f32;
            let active = self.tab == i;
            if active {
                rect(x + 12., 57., 166., 62., 31., ORANGE)
            }
            label(
                x + 95. - width(name, 29, true) / 2.,
                69.,
                29,
                if active { DARK } else { DIM },
                true,
                name,
            );
        }
        let current = self.list.get(self.row);
        let marked = current.is_some_and(|s| self.saved.iter().any(|v| v.id == s.id));
        let (panel, w) = if self.thread {
            (98., 608.)
        } else {
            (1170., 650.)
        };
        if let Some(s) = current {
            rect(panel, 160., w, 774., 24., PANEL);
            let x = panel + 38.;
            label(
                x,
                194.,
                26,
                ORANGE,
                true,
                &short(&s.domain(), w - 76., 26, true),
            );
            let title = wrap(&s.title, w - 76., 36, true);
            for (i, l) in title.iter().take(5).enumerate() {
                label(x, 247. + 45. * i as f32, 36, WHITE, true, l)
            }
            let y = 253. + 45. * title.len().min(5) as f32;
            label(
                x,
                y,
                25,
                DIM,
                false,
                &format!("{}   •   {} ago", s.by, age(s.time)),
            );
            label(
                x,
                y + 43.,
                26,
                WHITE,
                true,
                &format!("{} points    /    {} comments", s.score, s.descendants),
            );
            if self.qr.as_ref().map(|q| q.0) != Some(s.id) {
                self.qr = QrCode::new(s.link()).ok().map(|q| (s.id, q))
            }
            if let Some((_, q)) = &self.qr {
                let n = q.width();
                let scale = (248. / (n + 8) as f32).floor();
                let size = scale * (n + 8) as f32;
                let left = (panel + (w - size) / 2.).floor();
                rect(left, 598., size, size, 0., [1.; 4]);
                for j in 0..n {
                    let mut i = 0;
                    while i < n {
                        if q[(i, j)] == Color::Light {
                            i += 1;
                            continue;
                        }
                        let start = i;
                        while i < n && q[(i, j)] == Color::Dark {
                            i += 1
                        }
                        rect(
                            left + (start + 4) as f32 * scale,
                            598. + (j + 4) as f32 * scale,
                            (i - start) as f32 * scale,
                            scale,
                            0.,
                            [0., 0., 0., 1.],
                        );
                    }
                }
                let prompt = if s.url.is_empty() {
                    "Scan to open on Hacker News"
                } else {
                    "Scan to read the article"
                };
                label(
                    panel + (w - width(prompt, 24, false)) / 2.,
                    862.,
                    24,
                    DIM,
                    false,
                    prompt,
                );
            }
        }
        if self.thread {
            for (i, Line(d, b, l)) in self.lines.iter().skip(self.scroll).take(18).enumerate() {
                let x = 760. + *d as f32 * 26.;
                let y = 165. + i as f32 * 42.;
                if *d > 0 {
                    rect(x - 16., y, 3., 42., 0., [0.26, 0.31, 0.39, 1.])
                }
                label(
                    x,
                    y,
                    if *b { 26 } else { 29 },
                    if *b { ORANGE } else { WHITE },
                    *b,
                    l,
                )
            }
            if self.lines.len() > 18 {
                let h = 756. * 18. / self.lines.len() as f32;
                rect(1816., 165., 5., 756., 2., PANEL);
                rect(
                    1816.,
                    165. + 756. * self.scroll as f32 / self.lines.len() as f32,
                    5.,
                    h,
                    2.,
                    ORANGE,
                )
            }
            if !self.status.is_empty() && self.lines.len() < 18 {
                label(
                    765.,
                    170. + 42. * self.lines.len().min(17) as f32,
                    28,
                    DIM,
                    false,
                    &self.status,
                )
            }
        } else {
            for (i, s) in self.list.iter().enumerate().skip(self.top).take(6) {
                let y = 160. + (i - self.top) as f32 * 130.;
                let active = i == self.row;
                if active {
                    rect(98., y, 1038., 120., 18., [0.19, 0.15, 0.135, 1.]);
                    rect(98., y + 14., 6., 92., 3., ORANGE)
                } else {
                    rect(110., y + 123., 1010., 1., 0., PANEL)
                }
                label(
                    122.,
                    y + 22.,
                    27,
                    if active { ORANGE } else { DIM },
                    true,
                    &format!("{:02}", i + 1),
                );
                label(
                    192.,
                    y + 17.,
                    32,
                    WHITE,
                    true,
                    &short(&s.title, 915., 32, true),
                );
                let meta = format!(
                    "{} pts    •    {} comments    •    {}    •    {}",
                    s.score,
                    s.descendants,
                    age(s.time),
                    s.domain()
                );
                label(
                    192.,
                    y + 66.,
                    25,
                    if active { ORANGE } else { DIM },
                    false,
                    &short(&meta, 910., 25, false),
                )
            }
            if self.list.is_empty() {
                label(125., 210., 32, DIM, false, &self.status)
            }
        }
        rect(98., 954., 1722., 2., 0., PANEL);
        rect(102., 991., 17., 17., 9., [1., 0.32, 0.32, 1.]);
        label(135., 982., 26, WHITE, false, "Refresh");
        rect(440., 991., 17., 17., 9., [0.25, 0.82, 0.53, 1.]);
        label(
            472.,
            982.,
            26,
            WHITE,
            false,
            if marked { "Unsave" } else { "Save" },
        );
        label(
            795.,
            982.,
            26,
            WHITE,
            true,
            if self.thread {
                "BACK   Stories"
            } else {
                "OK   Discussion"
            },
        );
        let hint = if !self.status.is_empty() && !self.list.is_empty() {
            &self.status
        } else if self.thread {
            "Up / Down   Scroll"
        } else {
            "Left / Right   Change feed"
        };
        label(1820. - width(hint, 25, false), 982., 25, DIM, false, hint)
    }
}
