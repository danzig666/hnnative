use crate::edge::{Offset, Pane, STORY_RATE, TEXT_RATE};
const STORIES_Y: f32 = 112.;
const STORIES_H: f32 = 900.;
const DIVIDE: f32 = 836.;
const COMMENTS_Y: f32 = 126.;
const COMMENTS_H: f32 = 876.;
const TITLE_W: f32 = 768.;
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
#[path = "discover.rs"]
mod discover;
#[path = "library.rs"]
mod library;
#[path = "tools.rs"]
mod tools;
type Ink = [f32; 4];
const TEXT_GREY: Ink = [0.71, 0.71, 0.70, 1.];
const DIM: Ink = [0.54, 0.58, 0.63, 1.];
const ORANGE: Ink = [1., 0.49, 0.19, 1.];
const PANEL: Ink = [0.092, 0.111, 0.146, 1.];
const DARK: Ink = [0.05, 0.06, 0.08, 1.];
fn rect(x: f32, y: f32, w: f32, h: f32, r: f32, c: Ink) {
    gfx::draw_rrect(x, y, w, h, r, r, library::tint(c).as_ptr())
}
#[path = "fonts.rs"]
mod fonts;
use fonts::{Face, Style};
fn label(x: f32, y: f32, size: i32, c: Ink, b: bool, s: &str) {
    Face(0).label(x, y, size, c, b, s)
}
fn width(s: &str, size: i32, b: bool) -> f32 {
    Face(0).width(s, size, b)
}
fn short(s: &str, w: f32, size: i32, b: bool) -> String {
    Face(0).short(s, w, size, b)
}
impl Face {
    fn label(self, x: f32, y: f32, size: i32, c: Ink, b: bool, s: &str) {
        let t = CString::new(s.replace('\0', "")).unwrap();
        text::draw_text(
            t.as_ptr(),
            x,
            y,
            size,
            library::tint(c).as_ptr(),
            0,
            text::family_style(self.0, b, s),
            gfx::Zoom::NONE,
        );
    }
    fn width(self, s: &str, size: i32, b: bool) -> f32 {
        let t = CString::new(s.replace('\0', "")).unwrap();
        text::text_width(t.as_ptr(), size, text::family_style(self.0, b, s))
    }
    fn wrap(self, s: &str, w: f32, size: i32, b: bool) -> Vec<String> {
        let mut lines = vec![];
        let mut line = String::new();
        for word in s.split_whitespace() {
            if !line.is_empty() && self.width(&format!("{line} {word}"), size, b) > w {
                lines.push(std::mem::take(&mut line))
            }
            if !line.is_empty() {
                line.push(' ')
            }
            if self.width(word, size, b) > w {
                for c in word.chars() {
                    if self.width(&format!("{line}{c}"), size, b) > w {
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
    fn short(self, s: &str, w: f32, size: i32, b: bool) -> String {
        if self.width(s, size, b) <= w {
            return s.to_owned();
        }
        let mut t = String::new();
        for c in s.chars() {
            if self.width(&format!("{t}{c}…"), size, b) > w {
                break;
            }
            t.push(c)
        }
        t.push('…');
        t
    }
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
    } else if m >= 525600 {
        format!("{}y", m / 525600)
    } else {
        format!("{}d", m / 1440)
    }
}
const SIZES: [i32; 7] = [22, 25, 29, 33, 37, 42, 48];
const DEFAULT: usize = 2;
fn read_size(file: &std::path::Path) -> usize {
    std::fs::read_to_string(file)
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|&v| v < SIZES.len())
        .unwrap_or(DEFAULT)
}
fn atomic_write(file: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, file)
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus {
    Tabs(usize),
    Stories,
    Comments,
}
type Page = (Vec<u64>, Vec<Story>, usize);
type Job<T> = Option<Receiver<anyhow::Result<T>>>;
fn request<T: Send + 'static>(
    c: &reqwest::blocking::Client,
    job: impl FnOnce(&reqwest::blocking::Client) -> anyhow::Result<T> + Send + 'static,
) -> Job<T> {
    let (tx, rx) = channel();
    let client = c.clone();
    std::thread::spawn(move || {
        let _ = tx.send(job(&client));
    });
    Some(rx)
}
fn receive<T>(job: &mut Job<T>) -> Option<anyhow::Result<T>> {
    let r = match job.as_ref()?.try_recv() {
        Ok(r) => r,
        Err(std::sync::mpsc::TryRecvError::Empty) => return None,
        Err(_) => Err(anyhow::anyhow!("worker stopped")),
    };
    *job = None;
    Some(r)
}
// Keep the original text so changing size never requires another download.
// Wrap only the visible portion of large threads as the reader moves.
struct Block {
    hidden: Vec<Block>,
    fresh: bool,
    comment: Comment,
    highlights: Vec<(usize, std::ops::Range<usize>, usize)>,
    lines: Vec<String>,
}
// Wrap preserves bytes within each line, dropping spaces only at word breaks.
fn line_links(
    lines: &[String],
    body: &str,
    spans: &[std::ops::Range<usize>],
) -> Vec<(usize, std::ops::Range<usize>, usize)> {
    let mut result = vec![];
    let mut start = 0;
    for (row, line) in lines.iter().enumerate() {
        if body.as_bytes().get(start) == Some(&b' ') {
            start += 1
        }
        let end = start + line.len();
        for (i, r) in spans.iter().take_while(|r| r.start < end).enumerate() {
            if r.end > start {
                result.push((
                    row + 1,
                    r.start.saturating_sub(start)..r.end.min(end) - start,
                    i,
                ))
            }
        }
        start = end;
    }
    result
}
impl Block {
    fn new(comment: Comment) -> Self {
        Self {
            comment,
            highlights: vec![],
            hidden: vec![],
            fresh: false,
            lines: vec![],
        }
    }
    fn layout(&mut self, font: i32, face: Face) {
        if !self.lines.is_empty() {
            return;
        }
        let Comment(depth, name, body, _) = &self.comment;
        let w = 990. - (*depth).min(6) as f32 * 23.;
        self.lines.push(short(name, w, font - 2, true));
        self.lines.extend(face.wrap(body, w, font, false));
        if !self.comment.3.spans.is_empty() {
            self.highlights = line_links(&self.lines[1..], body, &self.comment.3.spans);
        }
    }

    fn draw_line(&self, face: Face, row: usize, x: f32, y: f32, font: i32) {
        const LINK: Ink = [0.42, 0.74, 0.91, 1.];
        let line = &self.lines[row];
        let mut pos = 0;
        for (_, span, _) in self.highlights.iter().filter(|(i, _, _)| *i == row) {
            if pos < span.start {
                face.label(
                    x + face.width(&line[..pos], font, false),
                    y,
                    font,
                    TEXT_GREY,
                    false,
                    &line[pos..span.start],
                );
            }
            face.label(
                x + face.width(&line[..span.start], font, false),
                y,
                font,
                LINK,
                false,
                &line[span.clone()],
            );
            pos = span.end;
        }
        if pos < line.len() {
            let dx = if pos == 0 {
                0.
            } else {
                face.width(&line[..pos], font, false)
            };
            face.label(x + dx, y, font, TEXT_GREY, false, &line[pos..]);
        }
    }
}
#[derive(Default)]
struct Thread {
    newest: u64,
    face: Face,
    shift: Offset,
    has_title: bool,
    blocks: Vec<Block>,
    // The cursor can move through several replies without moving the viewport.
    selected: usize,
    first: usize,
    offset: usize,
    message: String,
    due: Option<std::time::Instant>,
    job: Job<Vec<Comment>>,
}
impl Thread {
    // Move by conversation, skipping replies nested under the current root.
    fn jump(&mut self, forward: bool) {
        self.shift.0 = 0.;
        let next = if forward {
            (self.selected + 1..self.blocks.len()).find(|&i| self.blocks[i].comment.0 == 0)
        } else {
            (0..self.selected)
                .rev()
                .find(|&i| self.blocks[i].comment.0 == 0)
                .or(Some(0))
        };
        if let Some(i) = next {
            self.selected = i;
            self.first = i;
            self.offset = 0
        }
    }

    // Row coordinates are relative to the viewport. Only wrap blocks we visit.
    fn block_at(&mut self, row: usize, font: i32) -> Option<usize> {
        let mut line = self.offset + row;
        for (i, b) in self.blocks.iter_mut().enumerate().skip(self.first) {
            b.layout(font, self.face);
            if line < b.lines.len() {
                return Some(i);
            }
            line -= b.lines.len();
        }
        None
    }
    fn keep_visible(&mut self, font: i32, rows: usize) {
        if self.blocks.is_empty() {
            return;
        }
        let last = self
            .block_at(rows - 1, font)
            .unwrap_or(self.blocks.len() - 1);
        self.selected = self.selected.clamp(self.first, last);
    }
    fn navigate(&mut self, dir: isize, font: i32, rows: usize) -> isize {
        if self.blocks.is_empty() {
            return 0;
        }
        self.keep_visible(font, rows);
        let i = self.selected;
        let top = self.blocks[self.first..i]
            .iter()
            .map(|b| b.lines.len())
            .sum::<usize>() as isize
            - self.offset as isize;
        let height = self.blocks[i].lines.len() as isize;
        let bottom = top + height;
        let view = rows as isize;
        let page = (view * 7 / 10).max(1);
        // Keep the same comment selected until its remaining text can be read.
        let delta = if dir > 0 && bottom > view {
            (bottom - view).min(page)
        } else if dir < 0 && top < 0 {
            top.max(-page)
        } else {
            let next = i.saturating_add_signed(dir).min(self.blocks.len() - 1);
            if next == i {
                return 0;
            }
            self.selected = next;
            let block = &mut self.blocks[next];
            block.layout(font, self.face);
            let visible = (block.lines.len() as isize).min(view);
            if dir > 0 {
                (bottom + visible - view).max(0)
            } else {
                (top - visible).min(0)
            }
        };
        self.lines_by(delta, font, rows)
    }

    fn prepare(&mut self, font: i32, rows: usize) -> usize {
        let mut available = 0;
        for b in self.blocks.iter_mut().skip(self.first) {
            b.layout(font, self.face);
            available += b.lines.len();
            if available >= rows + self.offset {
                break;
            }
        }
        available.saturating_sub(self.offset)
    }
    fn lines_by(&mut self, dir: isize, font: i32, rows: usize) -> isize {
        let mut moved = 0;
        if dir == 0 {
            return 0;
        }
        if self.blocks.is_empty() {
            return 0;
        }
        if dir > 0 {
            let available = self.prepare(font, rows + dir as usize);
            for _ in 0..available.saturating_sub(rows).min(dir as usize) {
                moved += 1;
                self.offset += 1;
                if self.offset == self.blocks[self.first].lines.len() {
                    self.first += 1;
                    self.offset = 0
                }
            }
        } else {
            for _ in 0..dir.unsigned_abs() {
                if self.offset > 0 {
                    moved -= 1;
                    self.offset -= 1
                } else if self.first > 0 {
                    moved -= 1;
                    self.first -= 1;
                    let b = &mut self.blocks[self.first];
                    b.layout(font, self.face);
                    self.offset = b.lines.len() - 1
                }
            }
        }
        moved
    }
    fn resize(&mut self, font: i32) {
        self.shift.0 = 0.;
        let prev = self.blocks.get(self.first).map_or(0, |b| b.lines.len());
        for b in &mut self.blocks {
            b.clear_layout()
        }
        if prev > 0 {
            let b = &mut self.blocks[self.first];
            b.layout(font, self.face);
            self.offset = self.offset * b.lines.len() / prev;
        }
    }
}
#[path = "reading.rs"]
mod reading;
// Keep navigation synchronous. Only the displayed position trails the target,
// so a repeat or reversal can start from the last frame without queuing steps.
#[derive(Default)]
struct KeyMotion {
    start: Option<std::time::Instant>,
    from: f32,
    offset: f32,
}
impl KeyMotion {
    fn retarget(&mut self, distance: f32) {
        if distance == 0. {
            return;
        }
        self.offset -= distance;
        self.from = self.offset;
        self.start = Some(std::time::Instant::now());
    }
    fn tick(&mut self, now: std::time::Instant) -> bool {
        let Some(start) = self.start else {
            return false;
        };
        let t = (now.duration_since(start).as_secs_f32() / 0.120).min(1.);
        self.offset = self.from * (1. - t) * (1. - t);
        if t >= 1. {
            self.start = None;
        }
        true
    }
}

pub struct Reader {
    library: library::Library,
    clock: library::Clock,
    tools: tools::Tools,
    filters_pending: bool,
    hits: Vec<(f32, f32, f32, usize, usize)>,
    styles: [Style; 3],
    picker: Option<Style>,
    font_error: bool,
    scroll_motion: KeyMotion,
    focus_motion: KeyMotion,
    reading: reading::Reading,
    client: reqwest::blocking::Client,
    file: PathBuf,
    saved: Vec<Story>,
    tab: usize,
    ids: Vec<u64>,
    next: usize,
    list: Vec<Story>,
    row: usize,
    top: usize,
    story_shift: Offset,
    // Cache line breaks across frames, invalidated on a feed or size change.
    titles: std::collections::HashMap<u64, Vec<String>>,
    focus: Focus,
    recent: std::collections::VecDeque<(usize, Thread)>,
    thread: Thread,
    page: Job<Page>,
    status: String,
    qr: Option<QrCode>,
    warning: String,
}
impl Reader {
    pub fn new(dir: PathBuf) -> Self {
        let mut r = Self::empty(dir);
        r.select(0);
        r
    }
    fn empty(dir: PathBuf) -> Self {
        let file = dir.join("saved.json");
        let saved = std::fs::read(&file)
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        let styles = Style::load(&dir);
        let mut reading = reading::Reading::default();
        reading.set_face(styles[Pane::Article as usize].face);
        let library = library::Library::load(&dir);
        reading.restore(&library);
        Self {
            library,
            clock: Default::default(),
            tools: Default::default(),
            filters_pending: false,
            hits: vec![],
            styles,
            picker: None,
            font_error: false,
            reading,
            scroll_motion: Default::default(),
            focus_motion: Default::default(),
            client: news::client(),
            file,
            saved,
            tab: 0,
            ids: vec![],
            next: 0,
            list: vec![],
            row: 0,
            top: 0,
            story_shift: Offset::default(),
            titles: Default::default(),
            focus: Focus::Stories,
            recent: Default::default(),
            thread: Thread {
                face: styles[Pane::Comments as usize].face,
                ..Thread::default()
            },
            page: None,
            status: String::new(),
            qr: None,

            warning: String::new(),
        }
    }
    fn style(&self, pane: Pane) -> Style {
        self.styles[pane as usize]
    }
    fn active_pane(&self) -> Pane {
        if self.reading.active() {
            Pane::Article
        } else if self.focus == Focus::Comments {
            Pane::Comments
        } else {
            Pane::Stories
        }
    }
    fn row_count(&self) -> usize {
        [10, 9, 8, 7, 6, 5, 5][self.style(Pane::Stories).size]
    }
    fn line_height(&self) -> f32 {
        (self.style(Pane::Comments).px() as f32 * 1.24).ceil()
    }
    fn visible(&self) -> usize {
        (COMMENTS_H / self.line_height()).floor() as usize
    }
    fn align(&mut self) {
        self.top = self
            .top
            .min(self.row)
            .max((self.row + 1).saturating_sub(self.row_count()))
            .min(self.list.len().saturating_sub(self.row_count()));
    }
    fn resize(&mut self, delta: isize) {
        let style = self.style(self.active_pane()).resized(delta);
        self.save_style(style);
    }
    fn select(&mut self, tab: usize) {
        self.tab = tab;
        self.row = 0;
        self.top = 0;
        self.story_shift.0 = 0.;
        self.focus = Focus::Stories;
        self.qr = None;
        self.recent.clear();
        self.titles.clear();
        self.list.clear();
        self.ids.clear();
        self.next = 0;
        self.page = None;
        self.thread = Thread {
            face: self.style(Pane::Comments).face,
            ..Thread::default()
        };
        self.status.clear();
        if tab == 7 {
            self.ids = self.library.visits.iter().map(|v| v.id).collect();
            if self.ids.is_empty() {
                self.status = "Open a story to start your history.".into()
            } else {
                self.more()
            }
        } else if tab == 6 {
            self.list = self.saved.clone();
            if self.list.is_empty() {
                self.status = "Press green to save a story.".into()
            } else {
                self.preview()
            }
        } else {
            self.more()
        }
    }
    fn more(&mut self) {
        let (tab, start, ids) = (self.tab, self.next, self.ids.clone());
        self.status = "Loading stories…".into();
        self.page = request(&self.client, move |c| {
            let ids = if ids.is_empty() {
                news::feed(c, tab)?
            } else {
                ids
            };
            let end = (start + 8).min(ids.len());
            let rows = news::batch(c, &ids[start..end])?;
            Ok((ids, rows, end))
        })
    }
    fn preview(&mut self) {
        self.thread = Thread {
            face: self.style(Pane::Comments).face,
            ..Thread::default()
        };
        let Some(s) = self.list.get(self.row) else {
            return;
        };
        if !s.text.is_empty() {
            self.thread.blocks.push(Block::new(Comment::from_html(
                0,
                format!("{}   •   Original post", s.by),
                &s.text,
            )))
        }
        self.thread.message = "Loading comments…".into();
        self.thread.due = Some(std::time::Instant::now() + std::time::Duration::from_millis(280));
    }
    pub fn poll(&mut self) -> bool {
        let now = std::time::Instant::now();
        let mut changed =
            self.reading.poll() | self.scroll_motion.tick(now) | self.focus_motion.tick(now);
        if self
            .reading
            .press
            .is_some_and(|p| p.elapsed().as_millis() >= 650)
        {
            self.reading.press = None;
            self.show_qr();
            changed = true
        }
        if let Some(result) = receive(&mut self.page) {
            changed = true;
            match result {
                Ok((ids, rows, end)) => {
                    let first = self.list.is_empty();
                    self.ids = ids;
                    self.next = end;
                    if self.tab < 6 {
                        self.list
                            .extend(rows.into_iter().filter(|s| !self.library.hidden(s)))
                    } else {
                        self.list.extend(rows)
                    }
                    self.status.clear();
                    // Prime a second batch so a full-speed glide can start immediately.
                    if (self.list.len() <= self.row_count() + 2 || self.row + 4 >= self.list.len())
                        && self.next < self.ids.len()
                    {
                        self.more()
                    }
                    if self.list.is_empty() && self.next >= self.ids.len() {
                        self.status = "No stories match your filters".into()
                    }
                    if first {
                        self.preview()
                    }
                }
                Err(e) => {
                    crate::log(&e.to_string());
                    self.status = "Stories unavailable. Red retries.".into()
                }
            }
        }
        if self
            .thread
            .due
            .is_some_and(|t| t <= std::time::Instant::now())
        {
            self.thread.due = None;
            if let Some(s) = self.list.get(self.row).cloned() {
                self.thread.job = request(&self.client, move |c| news::discussion(c, &s))
            }
        }
        if let Some(result) = receive(&mut self.thread.job) {
            changed = true;
            match result {
                Ok(v) => {
                    self.thread.message = if v.is_empty() {
                        "No comments yet".into()
                    } else {
                        String::new()
                    };
                    let start = self.thread.blocks.len();
                    self.thread.blocks.extend(v.into_iter().map(Block::new));
                    // Start on a complete reply when the introduction fits above it.
                    if !self.reading.active()
                        && start > 0
                        && self.thread.first == 0
                        && self.thread.offset == 0
                        && start < self.thread.blocks.len()
                    {
                        let rows = self.visible();
                        let font = self.style(Pane::Comments).px();
                        self.thread.prepare(font, rows);
                        let intro = self.thread.blocks[..start]
                            .iter()
                            .map(|b| b.lines.len())
                            .sum::<usize>();
                        if intro < rows && intro + self.thread.blocks[start].lines.len() <= rows {
                            self.thread.selected = start;
                        }
                    }
                    self.restore_thread();
                }
                Err(e) => {
                    crate::log(&e.to_string());
                    self.thread.message = "Comments unavailable. Red retries.".into()
                }
            }
        }
        changed |= self.tick_tools();
        if changed {
            self.remember()
        }
        changed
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
        if atomic_write(&self.file, &serde_json::to_vec(&saved).unwrap()).is_err() {
            self.warning = "Could not save bookmark".into();
            return;
        }
        self.saved = saved;
        if self.tab == 6 {
            self.select(6)
        }
    }
    fn choose(&mut self, i: usize) {
        self.story_shift.0 = 0.;
        self.focus_story(i);
        self.align()
    }
    fn hover(&mut self, y: f32) {
        let count = self.row_count();
        let i = self.top
            + (((y - STORIES_Y) * count as f32 / STORIES_H) + self.story_shift.0).floor() as usize;
        self.focus_story(i)
    }
    fn focus_story(&mut self, i: usize) {
        if i >= self.list.len() {
            return;
        }
        if i != self.row {
            // Only retain completed threads. Dropping a pending receiver discards stale results.
            let old = std::mem::take(&mut self.thread);
            let cached = self
                .recent
                .iter()
                .position(|(row, _)| *row == i)
                .and_then(|pos| self.recent.remove(pos));
            if old.job.is_none()
                && old.due.is_none()
                && old.message.is_empty()
                && !old.blocks.is_empty()
            {
                self.recent.push_front((self.row, old));
                self.recent.truncate(4);
            }
            self.row = i;
            if let Some((_, thread)) = cached {
                self.thread = thread
            } else {
                self.preview()
            }
        }
        if self.row + 4 >= self.list.len() && self.next < self.ids.len() && self.page.is_none() {
            self.more()
        }
    }
    pub fn edge_target(&self, x: f32) -> Option<Pane> {
        if self.tools.active()
            || self.clock.auto
            || self.picker.is_some()
            || self.qr.is_some()
            || self.reading.press.is_some()
        {
            return None;
        }
        if self.reading.active() {
            return self.reading.can_glide().then_some(Pane::Article);
        }
        if matches!(self.focus, Focus::Tabs(_)) {
            return None;
        }
        Some(if x < DIVIDE {
            Pane::Stories
        } else {
            Pane::Comments
        })
    }
    pub fn glide(&mut self, pane: Pane, seconds: f32) -> bool {
        if seconds == 0. {
            return false;
        }
        let font = self.style(pane).px();
        match pane {
            Pane::Article => self.reading.glide(seconds * TEXT_RATE, font),
            Pane::Comments => {
                let rows = self.visible();
                let t = &mut self.thread;
                let below = t.prepare(font, rows + 3).saturating_sub(rows);
                let above = if t.first > 0 { 3 } else { t.offset };
                let before = t.shift.0;
                let n = t.shift.advance(seconds * TEXT_RATE, above, below);
                t.lines_by(n, font, rows);
                t.keep_visible(font, rows);
                let moved = n != 0 || t.shift.0 != before;
                if moved {
                    self.focus = Focus::Comments
                }
                moved
            }
            Pane::Stories => {
                let count = self.row_count();
                let end = self.list.len().saturating_sub(count);
                if seconds > 0.
                    && self.top + 7 >= end
                    && self.next < self.ids.len()
                    && self.page.is_none()
                    && self.status.is_empty()
                {
                    self.more()
                }
                let before = self.story_shift.0;
                let n = self.story_shift.advance(
                    seconds * STORY_RATE,
                    self.top,
                    end.saturating_sub(self.top),
                );
                if n == 0 && before == self.story_shift.0 {
                    return false;
                }
                self.top = self.top.saturating_add_signed(n);
                self.focus = Focus::Stories;
                // Keep the selection visible without snapping the viewport to the row.
                let first = self.top + usize::from(self.story_shift.0 > 0.08);
                let last = self.top + count - 1 + usize::from(self.story_shift.0 > 0.92);
                let index = self.row.clamp(first, last);
                if index != self.row {
                    self.focus_story(index)
                }
                // Do not download a new discussion for every row passing under the pointer.
                if let Some(due) = self.thread.due.as_mut() {
                    *due = (*due)
                        .max(std::time::Instant::now() + std::time::Duration::from_millis(120))
                }
                true
            }
        }
    }
    fn step(&mut self, dir: isize, animate: bool) {
        match self.focus {
            Focus::Tabs(i) => {
                if dir > 0 {
                    if i == self.tab {
                        self.focus = Focus::Stories
                    } else {
                        self.select(i)
                    }
                }
            }
            Focus::Stories if dir < 0 && self.row == 0 => self.focus = Focus::Tabs(self.tab),
            Focus::Stories => {
                let old = self.row;
                let top = self.top as f32 + self.story_shift.0;
                self.choose(
                    self.row
                        .saturating_add_signed(dir)
                        .min(self.list.len().saturating_sub(1)),
                );
                if animate {
                    self.focus_motion.retarget(self.row as f32 - old as f32);
                    self.scroll_motion.retarget(self.top as f32 - top);
                }
            }
            Focus::Comments => {
                let before = std::mem::take(&mut self.thread.shift).0;
                let font = self.style(Pane::Comments).px();
                let rows = self.visible();
                let moved = self.thread.navigate(dir, font, rows);
                if animate {
                    self.scroll_motion.retarget(moved as f32 - before);
                }
            }
        }
    }
    fn page_by(&mut self, dir: isize) {
        match self.focus {
            Focus::Stories => self.choose(
                self.row
                    .saturating_add_signed(dir * self.row_count() as isize)
                    .min(self.list.len().saturating_sub(1)),
            ),
            Focus::Comments => self.thread.jump(dir > 0),
            Focus::Tabs(_) => (),
        }
    }
    fn show_qr(&mut self) {
        if let Some(s) = self.list.get(self.row) {
            let link = s.link();
            self.qr = QrCode::new(self.reading.url().unwrap_or(&link)).ok();
            if self.qr.is_none() {
                self.warning = "Link too long for QR".into()
            }
        }
    }
    fn refresh(&mut self) {
        if self.focus == Focus::Comments || self.thread.message.starts_with("Comments unavailable")
        {
            self.preview()
        } else {
            self.select(self.tab)
        }
    }
    fn point_comment(&mut self, y: f32) {
        let line = (y - COMMENTS_Y) / self.line_height();
        if line >= 0. && line < self.visible() as f32 {
            let row = (line + self.thread.shift.0).floor() as usize;
            if let Some(i) = self.thread.block_at(row, self.style(Pane::Comments).px()) {
                self.thread.selected = i;
            }
        }
    }
    pub fn input(&mut self, k: InputKind<u32>) -> bool {
        if !matches!(
            k,
            InputKind::PointerHidden | InputKind::Key { edge: Edge::Up, .. }
        ) {
            self.clock.last = std::time::Instant::now();
            if self.clock.auto
                && !matches!(
                    k,
                    InputKind::Pointer { .. }
                        | InputKind::Key { sym: 51, .. }
                        | InputKind::Key { wcode: 51, .. }
                )
            {
                self.clock.auto = false
            }
        }
        if let InputKind::Key {
            edge: Edge::Down,
            sym: 50,
            ..
        }
        | InputKind::Key {
            edge: Edge::Down,
            wcode: 50,
            ..
        } = k
        {
            self.scroll_motion = Default::default()
        }
        self.remember();
        let keep = self.tools_input(&k) || self.core_input(k);
        self.after_input();
        self.remember();
        keep
    }
    fn core_input(&mut self, k: InputKind<u32>) -> bool {
        match k {
            InputKind::Key {
                key: Key::Up | Key::Down,
                ..
            }
            | InputKind::Key { edge: Edge::Up, .. }
            | InputKind::PointerHidden => (),
            _ => {
                self.scroll_motion = KeyMotion::default();
                self.focus_motion = KeyMotion::default();
            }
        }
        if self.qr.is_some() {
            if matches!(
                k,
                InputKind::Click { .. }
                    | InputKind::Key {
                        edge: Edge::Down,
                        key: Key::Ok | Key::Back | Key::Left | Key::Right,
                        ..
                    }
            ) {
                self.qr = None
            }
            return true;
        }
        if self.font_input(&k) {
            return true;
        }
        if self.reading.active() {
            if !matches!(
                k,
                InputKind::Key {
                    edge: Edge::Repeat,
                    key: Key::Ok | Key::Other | Key::Left | Key::Right | Key::Back,
                    ..
                }
            ) {
                self.read_input(k)
            }
            return true;
        }
        if matches!(
            k,
            InputKind::Key {
                key: Key::Ok,
                edge: Edge::Up,
                ..
            }
        ) {
            if let Some(t) = self.reading.press.take() {
                if t.elapsed().as_millis() >= 650 {
                    self.show_qr()
                } else {
                    self.open_article()
                }
            }
            return true;
        }
        if matches!(
            k,
            InputKind::Key {
                edge: Edge::Down,
                ..
            }
        ) {
            self.reading.press = None
        }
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
                _ if plx_ui::consts::page_dir(sym, wcode).is_some() => {
                    self.page_by(plx_ui::consts::page_dir(sym, wcode).unwrap() as isize)
                }
                Key::Up => self.step(-1, true),
                Key::Down => self.step(1, true),
                Key::Left | Key::Right => match self.focus {
                    Focus::Tabs(i) => {
                        self.focus = Focus::Tabs((i + if key == Key::Left { 7 } else { 1 }) % 8)
                    }
                    Focus::Stories if key == Key::Left => self.focus = Focus::Tabs(self.tab),
                    Focus::Comments if key == Key::Right => self.thread.jump(true),
                    _ if key == Key::Left => self.focus = Focus::Stories,
                    _ if !self.list.is_empty() => self.focus = Focus::Comments,
                    _ => (),
                },
                Key::Back if self.focus == Focus::Stories => return false,
                Key::Back => self.focus = Focus::Stories,
                Key::Ok => {
                    if let Focus::Tabs(i) = self.focus {
                        if i == self.tab {
                            self.focus = Focus::Stories
                        } else {
                            self.select(i)
                        }
                    } else {
                        self.reading.press = Some(std::time::Instant::now())
                    }
                }
                _ if matches!(wcode, 404 | 487) || matches!(sym, 115 | 0x4000003b) => self.save(),
                _ if matches!(wcode, 403 | 486) || matches!(sym, 114 | 0x4000003a) => {
                    self.refresh()
                }
                _ if matches!(wcode, 405 | 488) || matches!(sym, 45 | 0x4000003c) => {
                    self.resize(-1)
                }
                _ if matches!(wcode, 406 | 489) || matches!(sym, 43 | 61 | 0x4000003d) => {
                    self.resize(1)
                }
                _ => (),
            },
            InputKind::Wheel { dy } => self.step(if dy > 0. { -1 } else { 1 }, false),
            InputKind::Click { x, y, .. } => {
                if y > 1016. {
                    match x as i32 {
                        12..=259 => self.refresh(),
                        260..=495 => self.save(),
                        496..=675 => self.resize(-1),
                        676..=874 => self.resize(1),
                        875..=1050 => self.open_article(),
                        1051..=1260 => self.show_qr(),
                        _ => (),
                    }
                } else if y < 70. && (437.0..1901.0).contains(&x) {
                    self.select(((x - 437.) / 183.) as usize)
                } else if x < DIVIDE && y < STORIES_Y {
                    self.focus = Focus::Tabs(self.tab)
                } else if x < DIVIDE && (STORIES_Y..STORIES_Y + STORIES_H).contains(&y) {
                    self.focus = Focus::Stories;
                    self.hover(y)
                } else if x >= DIVIDE && !self.list.is_empty() {
                    self.focus = Focus::Comments;
                    self.point_comment(y);
                    if let Some(&(_, _, _, block, index)) =
                        self.hits.iter().find(|&&(left, right, top, _, _)| {
                            x >= left && x <= right && y >= top && y < top + self.line_height()
                        })
                    {
                        if let Some((_, url)) = self
                            .thread
                            .blocks
                            .get(block)
                            .and_then(|b| b.comment.3.targets.get(index))
                        {
                            self.thread.selected = block;
                            self.reading.push(url.clone(), String::new(), None)
                        }
                    }
                }
            }
            InputKind::Pointer { x, y, .. } if self.focus == Focus::Comments && x >= DIVIDE => {
                self.point_comment(y)
            }
            InputKind::Pointer { x, y, .. }
                if self.focus == Focus::Stories
                    && (16.0..828.0).contains(&x)
                    && (STORIES_Y..STORIES_Y + STORIES_H).contains(&y) =>
            {
                self.hover(y)
            }
            _ => (),
        }
        true
    }
    pub fn draw(&mut self) {
        self.hits.clear();
        if self.tools.active() {
            self.tools.draw()
        } else {
            self.draw_content();
            if self.clock.hidden
                && self.picker.is_none()
                && self.qr.is_none()
                && (!self.reading.active() || self.reading.can_glide())
            {
                rect(0., 1016., 1920., 64., 0., library::background());
            }
            if self.clock.auto && !self.clock.hidden {
                rect(1410., 1016., 510., 64., 0., library::background());
                label(1640., 1032., 23, DIM, false, "3   Pause scrolling")
            }
        }
        if self.clock.dim {
            rect(0., 0., 1920., 1080., 0., [0., 0., 0., 0.67])
        }
    }
    fn draw_content(&mut self) {
        if let Some(face) = self.picker {
            self.draw_fonts(face);
            return;
        }
        if self.reading.active() {
            self.reading
                .draw(self.style(Pane::Article).px(), self.scroll_motion.offset);
            self.overlay();
            return;
        }
        rect(16., 10., 54., 54., 12., ORANGE);
        label(29., 13., 37, DARK, true, "H");
        label(84., 12., 38, TEXT_GREY, true, "hnnative");
        label(295., 22., 26, ORANGE, true, "1   Tools");
        for (i, name) in FEEDS.iter().enumerate() {
            let x = 437. + 183. * i as f32;
            let active = self.tab == i;
            let focus = self.focus == Focus::Tabs(i);
            if focus || active {
                rect(
                    x + 8.5,
                    10.,
                    166.,
                    54.,
                    27.,
                    if focus { TEXT_GREY } else { ORANGE },
                )
            }
            label(
                x + 91.5 - width(name, 29, true) / 2.,
                19.,
                29,
                if active || focus { DARK } else { DIM },
                true,
                name,
            );
        }
        let stories = self.style(Pane::Stories);
        let font = stories.px();
        let meta = (font - 7).clamp(19, 28);
        let left = self.focus == Focus::Stories;
        let right = self.focus == Focus::Comments;
        let count = self.row_count();
        let h = STORIES_H / count as f32;
        let rows = self.visible();
        let lh = self.line_height();
        let current = self.list.get(self.row);
        let marked = current.is_some_and(|s| self.saved.iter().any(|v| v.id == s.id));
        let active = if left { ORANGE } else { DIM };
        label(23., 76., 23, active, true, "STORIES");
        let pos = if self.status.is_empty() || (self.page.is_some() && !self.list.is_empty()) {
            format!(
                "{}  /  {}",
                self.row + 1,
                if self.tab == 6 {
                    self.list.len()
                } else {
                    self.ids.len()
                }
            )
        } else {
            self.status.clone()
        };
        label(818. - width(&pos, 23, false), 76., 23, DIM, false, &pos);
        gfx::clip_set(12., STORIES_Y, 820., STORIES_H);
        let top = self.top as f32
            + self.story_shift.0
            + if left { self.scroll_motion.offset } else { 0. };
        let first = top.floor() as usize;
        let dy_story = Offset(top.fract()).pixels(h);
        if self.row < self.list.len() {
            let y = STORIES_Y + ((self.row as f32 + self.focus_motion.offset - top) * h).round();
            rect(
                16.,
                y,
                812.,
                h - 6.,
                15.,
                if left { [0.19, 0.15, 0.135, 1.] } else { PANEL },
            );
            rect(16., y + 12., 5., h - 30., 2., active)
        }
        for (i, s) in self
            .list
            .iter()
            .enumerate()
            .skip(first)
            .take(count + usize::from(dy_story > 0.))
        {
            let y = STORIES_Y + (i - first) as f32 * h - dy_story;
            let selected = self.row == i;
            if !selected {
                rect(29., y + h - 4., 785., 1., 0., PANEL)
            }
            let title = self.titles.entry(s.id).or_insert_with(|| {
                let mut title = stories.face.wrap(&s.title, TITLE_W, font, true);
                if title.len() > 2 {
                    title[1] = stories
                        .face
                        .short(&title[1..].join(" "), TITLE_W, font, true)
                }
                title
            });
            let dy = (font as f32 * 1.16).ceil();
            let start = y + (h - dy * title.len().min(2) as f32 - meta as f32 - 10.) / 2.;
            for (j, line) in title.iter().take(2).enumerate() {
                let l = line;
                stories.face.label(
                    37.,
                    start + j as f32 * dy,
                    font,
                    if !selected && self.library.visit(s.id).is_some() {
                        DIM
                    } else {
                        TEXT_GREY
                    },
                    true,
                    &l,
                )
            }
            let saved = self.saved.iter().any(|v| v.id == s.id);
            let info = format!(
                "{}{} pts  ·  {} replies  ·  {}  ·  {}",
                if saved { "★  " } else { "" },
                s.score,
                s.descendants,
                age(s.time),
                s.domain()
            );
            label(
                37.,
                start + dy * title.len().min(2) as f32 + 1.,
                meta,
                if selected { ORANGE } else { DIM },
                false,
                &short(&info, TITLE_W, meta, false),
            )
        }
        gfx::clip_clear();
        rect(844., 73., 1060., 935., 16., PANEL);
        if right {
            rect(844., 90., 5., 900., 2., ORANGE)
        }
        label(
            865.,
            81.,
            23,
            if right { ORANGE } else { DIM },
            true,
            "DISCUSSION",
        );
        if let Some(s) = current {
            let by = format!("{}   •   {} ago", s.by, age(s.time));
            label(1881. - width(&by, 24, false), 81., 24, DIM, false, &by);
        }
        rect(865., 117., 1016., 1., 0., [0.2, 0.23, 0.28, 1.]);
        let font = self.style(Pane::Comments).px();
        let thread = &mut self.thread;
        if let Some(s) = current {
            let needs_title = self.titles.get(&s.id).is_some_and(|t| t.len() > 2);
            if needs_title != thread.has_title {
                if needs_title {
                    thread.blocks.insert(
                        0,
                        Block::new(Comment(0, s.domain(), s.title.clone(), Default::default())),
                    );
                    if thread.blocks.len() > 1 {
                        thread.selected += 1;
                    }
                    if thread.first > 0 || thread.offset > 0 {
                        thread.first += 1
                    }
                } else {
                    thread.blocks.remove(0);
                    thread.selected = thread.selected.saturating_sub(1);
                    if thread.first == 0 {
                        thread.offset = 0
                    } else {
                        thread.first -= 1
                    }
                }
                thread.has_title = needs_title;
            }
        }
        if right {
            thread.keep_visible(font, rows);
        }
        // Look back across already laid-out comments when the animation
        // starts above the new logical anchor.
        let mut first = thread.first;
        let mut line = thread.offset as f32
            + thread.shift.0
            + if right { self.scroll_motion.offset } else { 0. };
        while line < 0. && first > 0 {
            first -= 1;
            line += thread.blocks[first].lines.len() as f32;
        }
        thread.prepare(
            font,
            rows + 1 + (line as usize).saturating_sub(thread.offset),
        );
        while first < thread.blocks.len() && line >= thread.blocks[first].lines.len() as f32 {
            line -= thread.blocks[first].lines.len() as f32;
            first += 1;
        }
        let skip = line.floor() as usize;
        let shift = Offset(line.fract()).pixels(lh);
        gfx::clip_set(850., COMMENTS_Y, 1031., rows as f32 * lh);
        let rows = rows + usize::from(shift > 0.);

        let mut n = 0;
        'blocks: for (i, b) in thread.blocks.iter().enumerate().skip(first) {
            let d = b.comment.0.min(6) as f32;
            let x = 870. + d * 23.;
            let focused = right && i == thread.selected;
            if focused {
                let hidden = if i == first { skip } else { 0 };
                let y = COMMENTS_Y + n as f32 * lh - shift;
                let h = ((b.lines.len() - hidden).min(rows - n) as f32 * lh)
                    .min(COMMENTS_Y + rows as f32 * lh - y);
                // Keep the ring visible even when the comment spans multiple screens.
                let left = x - 18.;
                let w = 1878. - left;
                if h > 8. {
                    rect(left, y, w, h, 13., ORANGE);
                    rect(
                        left + 3.,
                        y + 3.,
                        w - 6.,
                        h - 6.,
                        10.,
                        [0.19, 0.15, 0.135, 1.],
                    );
                }
            }
            for (j, l) in b
                .lines
                .iter()
                .enumerate()
                .skip(if i == first { skip } else { 0 })
            {
                if n >= rows {
                    break 'blocks;
                }
                let y = COMMENTS_Y + n as f32 * lh - shift;
                if d > 0. && !focused {
                    rect(x - 13., y, 3., lh, 0., [0.26, 0.31, 0.39, 1.])
                }
                if j == 0 {
                    let size = (font - 5).max(19);
                    let author = current.is_some_and(|s| !s.by.is_empty() && s.by == b.comment.1);
                    let mut caption = if author {
                        format!("{l}  ·  OP")
                    } else {
                        l.to_owned()
                    };
                    match b.comment.3.targets.len() {
                        0 => (),
                        1 => caption.push_str("  ·  1 link"),
                        count => caption.push_str(&format!("  ·  {count} links")),
                    }
                    if b.fresh {
                        caption.push_str("  ·  NEW")
                    }
                    if !b.hidden.is_empty() {
                        caption.push_str(&format!("  ·  {} hidden", b.hidden_count()))
                    }
                    if n > 0 && !focused {
                        rect(x, y + 1., 1860. - x, 1., 0., [0.17, 0.2, 0.25, 1.])
                    }
                    label(
                        x,
                        y + 5.,
                        size,
                        if author {
                            [0.43, 0.86, 0.78, 1.]
                        } else {
                            ORANGE
                        },
                        true,
                        &short(&caption, 1860. - x, size, true),
                    );
                } else {
                    for &(row, ref span, k) in &b.highlights {
                        if row == j {
                            self.hits.push((
                                x + thread.face.width(&l[..span.start], font, false),
                                x + thread.face.width(&l[..span.end], font, false),
                                y,
                                i,
                                b.comment.3.indices[k],
                            ));
                        }
                    }
                    b.draw_line(thread.face, j, x, y, font)
                }
                n += 1;
            }
        }
        if n < rows && !thread.message.is_empty() {
            label(
                870.,
                COMMENTS_Y + n as f32 * lh - shift,
                26,
                DIM,
                false,
                &thread.message,
            )
        }
        gfx::clip_clear();
        if thread.blocks.len() > 1 {
            let f = thread.first as f32 / (thread.blocks.len() - 1) as f32;
            rect(
                1891.,
                COMMENTS_Y + f * (COMMENTS_H - 46.),
                4.,
                46.,
                2.,
                if right { ORANGE } else { DIM },
            )
        }
        rect(16., 1016., 1888., 2., 0., PANEL);
        for (x, c, s) in [
            (24., [1., 0.32, 0.32, 1.], "Refresh"),
            (
                268.,
                [0.25, 0.82, 0.53, 1.],
                if marked { "Unsave" } else { "Save" },
            ),
            (506., [1., 0.82, 0.23, 1.], "A−"),
            (711., [0.31, 0.62, 1., 1.], "A+"),
        ] {
            rect(x, 1039., 17., 17., 9., c);
            label(x + 32., 1030., 26, TEXT_GREY, true, s)
        }
        let pct = format!("{}%", self.style(self.active_pane()).percent());
        label(606., 1033., 23, DIM, false, &pct);
        label(
            863.,
            1030.,
            26,
            TEXT_GREY,
            true,
            if matches!(self.focus, Focus::Tabs(_)) {
                "OK   Select"
            } else {
                match self.selected_links().len() {
                    0 if self.focus == Focus::Comments => "Hold OK   QR",
                    0 => "OK  Read    Hold  QR",
                    1 => "OK  Link    Hold  QR",
                    _ => "OK  Links    Hold  QR",
                }
            },
        );
        label(1230., 1030., 26, ORANGE, true, "0   Font");
        let hint = if !self.warning.is_empty() {
            &self.warning
        } else {
            match self.focus {
                Focus::Tabs(_) => "Left / Right   Choose feed",
                Focus::Stories => "←  Feeds     CH  Page     →  Comments",
                Focus::Comments => "←  Stories    2  Fold    CH  Threads",
            }
        };
        label(1898. - width(hint, 25, false), 1030., 25, DIM, false, hint);
        self.overlay()
    }
    fn overlay(&self) {
        let current = self.list.get(self.row);
        if let Some(q) = &self.qr {
            rect(0., 0., 1920., 1080., 0., [0., 0., 0., 0.82]);
            rect(625., 205., 670., 670., 28., PANEL);
            let domain = self
                .reading
                .url()
                .and_then(|u| reqwest::Url::parse(u).ok())
                .and_then(|u| u.host_str().map(str::to_owned))
                .or_else(|| current.map(Story::domain))
                .unwrap_or_default();
            let domain = short(&domain, 590., 31, true);
            label(
                960. - width(&domain, 31, true) / 2.,
                249.,
                31,
                TEXT_GREY,
                true,
                &domain,
            );
            let n = q.width();
            let scale = (430. / (n + 8) as f32).floor();
            let size = scale * (n + 8) as f32;
            let x = (960. - size / 2.).floor();
            let y = (535. - size / 2.).floor();
            rect(x, y, size, size, 0., TEXT_GREY);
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
                        x + (start + 4) as f32 * scale,
                        y + (j + 4) as f32 * scale,
                        (i - start) as f32 * scale,
                        scale,
                        0.,
                        [0., 0., 0., 1.],
                    )
                }
            }
            let hint = "Scan to open   •   OK or Back to close";
            label(
                960. - width(hint, 26, false) / 2.,
                789.,
                26,
                DIM,
                false,
                hint,
            );
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn key(r: &mut Reader, k: Key, code: u32) -> bool {
        r.input(InputKind::Key {
            key: k,
            sym: 0,
            wcode: code,
            edge: Edge::Down,
            at_edge: false,
        })
    }
    #[test]
    fn link_highlights_survive_wrap_and_reflow() {
        let body = "a café linklong z";
        let spans = vec![2..16];
        let lines = ["a café", "link", "long z"].map(String::from);
        assert_eq!(
            line_links(&lines, body, &spans),
            vec![(1, 2..7, 0), (2, 0..4, 0), (3, 0..4, 0)]
        );
        assert_eq!(
            line_links(&[body.to_owned()], body, &spans),
            vec![(1, 2..16, 0)]
        );
    }
    #[test]
    fn links_follow_the_highlight_and_back_keeps_position() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-test-empty"));
        r.list.push(Story::default());
        r.thread.blocks.push(Block::new(Comment::from_html(
            0,
            "first".into(),
            "No links",
        )));
        r.thread.blocks.push(Block::new(Comment::from_html(
            1,
            "reply".into(),
            "https://example.org/1 https://example.org/2",
        )));
        r.thread.selected = 1;
        assert!(r.selected_links().is_empty());
        r.focus = Focus::Comments;
        assert_eq!(r.selected_links().len(), 2);
        r.open_article();
        assert!(r.reading.active());
        assert!(r.reading.url().is_none());
        key(&mut r, Key::Down, 0);
        key(&mut r, Key::Back, 0);
        assert!(!r.reading.active());
        assert_eq!(r.thread.selected, 1);
        assert_eq!(r.focus, Focus::Comments);
        r.thread.selected = 0;
        assert!(r.selected_links().is_empty());
    }
    #[test]
    fn ok_on_plain_comment_keeps_discussion_open() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-test-empty"));
        r.list.push(Story::default());
        r.list[0].text = "Original post".into();
        r.thread.blocks.push(Block::new(Comment::from_html(
            0,
            "user".into(),
            "Plain text",
        )));
        r.focus = Focus::Comments;
        let tap = |r: &mut Reader| {
            key(r, Key::Ok, 0);
            r.input(InputKind::Key {
                key: Key::Ok,
                edge: Edge::Up,
                wcode: 0,
                sym: 0,
                at_edge: false,
            });
        };
        tap(&mut r);
        assert!(!r.reading.active());
        assert!(r.qr.is_none());
        assert_eq!(r.focus, Focus::Comments);
        assert_eq!(r.thread.selected, 0);
        key(&mut r, Key::Left, 0);
        tap(&mut r);
        assert!(r.reading.active());
    }
    #[test]
    fn panes_and_qr() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-test-empty"));
        r.list.push(Story::default());
        assert!(r.qr.is_none());
        key(&mut r, Key::Right, 0);
        assert_eq!(r.focus, Focus::Comments);
        key(&mut r, Key::Ok, 0);
        r.reading.press = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
        r.poll();
        assert!(r.qr.is_some());
        key(&mut r, Key::Back, 0);
        assert!(r.qr.is_none());
        assert_eq!(r.focus, Focus::Comments);
        key(&mut r, Key::Left, 0);
        assert_eq!(r.focus, Focus::Stories);
        key(&mut r, Key::Up, 0);
        assert_eq!(r.focus, Focus::Tabs(0));
        key(&mut r, Key::Left, 0);
        assert_eq!(r.focus, Focus::Tabs(7));
        key(&mut r, Key::Back, 0);
        assert_eq!(r.focus, Focus::Stories)
    }
    #[test]
    fn glide_stays_in_the_target_pane() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-test-empty"));
        r.list = vec![Story::default(); 14];
        assert!(matches!(r.edge_target(500.), Some(Pane::Stories)));
        assert!(matches!(r.edge_target(1500.), Some(Pane::Comments)));
        assert!(!r.glide(Pane::Stories, -0.05));
        assert!(r.glide(Pane::Stories, 0.07));
        assert!(r.story_shift.0 > 0. && r.story_shift.0 < 1.);
        let before = r.story_shift.0;
        r.thread.blocks.push(Block {
            comment: Comment(0, "user".into(), "body".into(), Default::default()),
            highlights: vec![],
            hidden: vec![],
            fresh: false,
            lines: vec![String::new(); 50],
        });
        assert!(r.glide(Pane::Comments, 0.02));
        assert_eq!(r.story_shift.0, before);
        assert!(r.thread.shift.0 > 0.);
        r.glide(Pane::Comments, -0.1);
        assert_eq!(r.thread.shift.0, 0.);
        r.show_qr();
        assert!(r.edge_target(500.).is_none());
    }
    #[test]
    fn fast_keys_retarget_and_settle() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-test-empty"));
        r.list = vec![Story::default(); 16];
        r.row = 7;
        key(&mut r, Key::Down, 0);
        assert_eq!((r.row, r.top), (8, 1));
        assert_eq!(r.scroll_motion.offset, -1.);
        let start = r.scroll_motion.start.unwrap();
        r.scroll_motion
            .tick(start + std::time::Duration::from_millis(60));
        assert!((r.scroll_motion.offset + 0.25).abs() < 0.001);
        key(&mut r, Key::Down, 0);
        assert!((r.scroll_motion.offset + 1.25).abs() < 0.001);
        key(&mut r, Key::Up, 0);
        assert_eq!(r.row, 8);
        key(&mut r, Key::Right, 0);
        assert_eq!(r.scroll_motion.offset, 0.);
        r.thread.blocks = (0..15)
            .map(|_| Block {
                comment: Comment(0, "user".into(), "body".into(), Default::default()),
                highlights: vec![],
                hidden: vec![],
                fresh: false,
                lines: vec![String::new(); 2],
            })
            .collect();
        key(&mut r, Key::Down, 0);
        assert_eq!(r.thread.selected, 1);
        assert_eq!((r.thread.first, r.thread.offset), (0, 0));
        for _ in 0..11 {
            key(&mut r, Key::Down, 0);
        }
        assert_eq!(r.thread.selected, 12);
        assert_eq!((r.thread.first, r.thread.offset), (1, 0));
        assert_eq!(r.scroll_motion.offset, -2.);
        let end = r.scroll_motion.start.unwrap() + std::time::Duration::from_millis(121);
        assert!(r.scroll_motion.tick(end));
        assert_eq!(r.scroll_motion.offset, 0.);
        assert!(!r.scroll_motion.tick(end));
        key(&mut r, Key::Up, 0);
        assert_eq!(r.thread.selected, 11);
        assert_eq!(r.scroll_motion.offset, 0.);
        for _ in 0..11 {
            key(&mut r, Key::Up, 0);
        }
        assert_eq!((r.thread.first, r.thread.offset), (0, 0));
        assert_eq!(r.scroll_motion.offset, 2.);
    }
    #[test]
    fn comment_cursor_handles_replies_boundaries_and_long_comments() {
        let mut t = Thread::default();
        for (depth, len) in [(0, 2), (1, 3), (2, 25), (0, 2)] {
            t.blocks.push(Block {
                comment: Comment(depth, "user".into(), "body".into(), Default::default()),
                highlights: vec![],
                hidden: vec![],
                fresh: false,
                lines: vec![String::new(); len],
            });
        }
        assert_eq!(t.navigate(-1, 29, 10), 0);
        assert_eq!(t.navigate(1, 29, 10), 0);
        assert_eq!(t.selected, 1);
        assert_eq!(t.navigate(1, 29, 10), 5);
        assert_eq!((t.first, t.selected), (2, 2));
        for delta in [7, 7, 1] {
            assert_eq!(t.navigate(1, 29, 10), delta);
            assert_eq!(t.selected, 2);
        }
        assert_eq!(t.navigate(1, 29, 10), 2);
        assert_eq!(t.selected, 3);
        assert_eq!(t.navigate(1, 29, 10), 0);
        assert_eq!(t.navigate(-1, 29, 10), -2);
        assert_eq!(t.selected, 2);
        for delta in [-7, -7, -1] {
            assert_eq!(t.navigate(-1, 29, 10), delta);
        }
        assert_eq!(t.navigate(-1, 29, 10), -3);
        assert_eq!(t.selected, 1);
        t.jump(true);
        assert_eq!((t.first, t.selected), (3, 3));
    }
    #[test]
    fn density_and_navigation() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-test-empty"));
        assert_eq!(r.row_count(), 8);
        assert_eq!(r.visible(), 24);
        r.list = vec![Story::default(); 16];
        for depth in [0, 1, 2, 0, 1, 0] {
            r.thread.blocks.push(Block::new(Comment(
                depth,
                "user".into(),
                "reply".into(),
                Default::default(),
            )))
        }
        key(&mut r, Key::Right, 0);
        key(&mut r, Key::Right, 0);
        assert_eq!(r.thread.first, 3);
        key(&mut r, Key::Other, 301);
        assert_eq!(r.thread.first, 5);
        key(&mut r, Key::Other, 300);
        assert_eq!(r.thread.first, 3);
        key(&mut r, Key::Left, 0);
        key(&mut r, Key::Other, 301);
        assert_eq!(r.row, 8);
        key(&mut r, Key::Other, 300);
        assert_eq!(r.row, 0);
        assert_eq!(r.thread.first, 3);
        key(&mut r, Key::Left, 0);
        assert_eq!(r.focus, Focus::Tabs(0));
    }
    #[test]
    fn font_preview_cancel_save_and_recover() {
        let dir = std::env::temp_dir().join(format!("hn-font-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("reading-styles.json");
        let mut r = Reader::empty(dir.clone());
        assert!(text::FAMILIES.len() >= 11);
        key(&mut r, Key::Other, 48);
        key(&mut r, Key::Up, 0);
        assert_eq!(
            r.picker.map(|s| s.face),
            Some(Face(text::FAMILIES.len() - 1))
        );
        assert!(r.edge_target(200.).is_none());
        key(&mut r, Key::Back, 0);
        assert!(!file.exists());
        key(&mut r, Key::Other, 48);
        key(&mut r, Key::Down, 0);
        key(&mut r, Key::Ok, 0);
        assert_eq!(
            Reader::empty(dir.clone()).style(Pane::Stories).face,
            Face(1)
        );
        assert_eq!(r.thread.face, Face(1));
        assert_eq!(r.style(Pane::Stories).size, DEFAULT);
        std::fs::write(&file, "missing").unwrap();
        assert_eq!(
            Reader::empty(dir.clone()).style(Pane::Stories).face,
            Face(0)
        );
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap()
    }
    #[test]
    fn shared_font_with_independent_sizes() {
        let dir = std::env::temp_dir().join(format!("hn-styles-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("font-family"), "Lato").unwrap();
        std::fs::write(dir.join("font-size"), "3").unwrap();
        let mut r = Reader::empty(dir.clone());
        assert_eq!(
            r.styles,
            [Style {
                face: Face(2),
                size: 3
            }; 3]
        );
        key(&mut r, Key::Other, 488);
        r.focus = Focus::Comments;
        key(&mut r, Key::Other, 48);
        key(&mut r, Key::Down, 0);
        key(&mut r, Key::Other, 489);
        key(&mut r, Key::Ok, 0);
        assert_eq!(r.thread.face, Face(3));
        assert_eq!(r.row_count(), 8);
        let mut post = Story::default();
        post.text = "hello".into();
        r.list.push(post);
        r.focus = Focus::Stories;
        r.open_article();
        key(&mut r, Key::Other, 48);
        key(&mut r, Key::Up, 0);
        key(&mut r, Key::Other, 489);
        key(&mut r, Key::Back, 0);
        assert_eq!(r.style(Pane::Article).size, 3);
        key(&mut r, Key::Other, 48);
        key(&mut r, Key::Up, 0);
        key(&mut r, Key::Ok, 0);
        key(&mut r, Key::Other, 489);
        key(&mut r, Key::Other, 489);
        let restored = Reader::empty(dir.clone());
        assert_eq!(restored.styles.map(|s| s.face), [Face(2); 3]);
        assert_eq!(restored.styles.map(|s| s.size), [2, 4, 5]);
        for name in ["font-family", "font-size", "reading-styles.json"] {
            std::fs::remove_file(dir.join(name)).unwrap();
        }
        std::fs::remove_dir(dir).unwrap()
    }
    #[test]
    fn migrate_mixed_fonts_and_change_every_view_from_comments() {
        let dir = std::env::temp_dir().join(format!("hn-all-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for (name, size) in [("stories", 1), ("comments", 3), ("reader", 4)] {
            std::fs::write(
                dir.join(format!("font-{name}.json")),
                serde_json::json!({"family":"Lato","size":size}).to_string(),
            )
            .unwrap();
        }
        let file = dir.join("reading-styles.json");
        assert_eq!(Reader::empty(dir.clone()).styles.map(|s| s.size), [1, 3, 4]);
        std::fs::write(&file, r#"{"stories":{"family":"Lato","size":1},"comments":{"family":"PT Serif","size":3},"reader":{"family":"Space Mono","size":4}}"#).unwrap();
        let mut r = Reader::empty(dir.clone());
        assert_eq!(r.styles.map(|s| s.face), [Face(2); 3]);
        r.focus = Focus::Comments;
        key(&mut r, Key::Other, 48);
        key(&mut r, Key::Down, 0);
        key(&mut r, Key::Ok, 0);
        assert!(r.picker.is_none());
        assert_eq!(r.thread.face, Face(3));
        let restored = Reader::empty(dir.clone());
        assert_eq!(restored.styles.map(|s| s.face), [Face(3); 3]);
        assert_eq!(restored.styles.map(|s| s.size), [1, 3, 4]);
        for file in [
            "font-stories.json",
            "font-comments.json",
            "font-reader.json",
            "reading-styles.json",
        ] {
            std::fs::remove_file(dir.join(file)).unwrap();
        }
        std::fs::remove_dir(dir).unwrap()
    }
    #[test]
    fn persisted_size_and_limits() {
        let dir = std::env::temp_dir().join(format!("hnnative-size-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut r = Reader::empty(dir.clone());
        key(&mut r, Key::Other, 489);
        assert_eq!(
            Reader::empty(dir.clone()).style(Pane::Stories).size,
            DEFAULT + 1
        );
        key(&mut r, Key::Other, 488);
        assert_eq!(r.style(Pane::Stories).size, DEFAULT);
        for _ in 0..10 {
            key(&mut r, Key::Other, 406);
        }
        assert_eq!(r.style(Pane::Stories).size, SIZES.len() - 1);
        for _ in 0..10 {
            key(&mut r, Key::Other, 405);
        }
        assert_eq!(r.style(Pane::Stories).size, 0);
        std::fs::write(dir.join("font-size"), "999").unwrap();
        assert_eq!(read_size(&dir.join("font-size")), DEFAULT);
        std::fs::remove_file(dir.join("font-size")).unwrap();
        std::fs::remove_file(dir.join("reading-styles.json")).unwrap();
        std::fs::remove_dir(dir).unwrap()
    }
}
