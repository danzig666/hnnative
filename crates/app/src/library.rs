use super::*;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Visit {
    pub id: u64,
    pub selected: u64,
    pub first: u64,
    pub offset: usize,
    pub newest: u64,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Library {
    pub visits: VecDeque<Visit>,
    pub pages: VecDeque<(String, usize, usize)>,
    pub filters: Vec<String>,
    pub theme: usize,
    pub images: bool,
    pub keep_bar: bool,
    pub disable_guard: bool,
    pub speed: usize,
}
impl Library {
    pub fn load(dir: &std::path::Path) -> Self {
        let mut v: Self = std::fs::read(dir.join("library.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        v.theme %= 4;
        v.speed %= 5;
        v
    }
    pub fn hidden(&self, s: &Story) -> bool {
        if self.filters.is_empty() {
            return false;
        }
        let text = format!("{} {}", s.title, s.domain()).to_lowercase();
        self.filters.iter().any(|f| text.contains(f))
    }
    pub fn visit(&self, id: u64) -> Option<&Visit> {
        self.visits.iter().find(|x| x.id == id)
    }
}
pub(super) struct Clock {
    pub last: Instant,
    pub tick: Instant,
    pub start: Instant,
    pub save: Option<Instant>,
    pub auto: bool,
    pub dim: bool,
    pub hidden: bool,
    pub phase: usize,
}
impl Default for Clock {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            last: now,
            tick: now,
            start: now,
            save: None,
            auto: false,
            dim: false,
            hidden: false,
            phase: 0,
        }
    }
}
thread_local! {pub static THEME:std::cell::Cell<usize>=const{std::cell::Cell::new(0)};}
pub const THEMES: [&str; 4] = ["Charcoal", "AMOLED black", "Warm sepia", "Low-light amber"];
pub fn background() -> Ink {
    THEME.with(|t| {
        [
            [0.055, 0.065, 0.085, 1.],
            [0., 0., 0., 1.],
            [0.116, 0.089, 0.066, 1.],
            [0.036, 0.020, 0.008, 1.],
        ][t.get()]
    })
}
pub fn tint(c: Ink) -> Ink {
    THEME.with(|t| match t.get() {
        1 if c == PANEL => [0.065, 0.067, 0.075, 1.],
        2 if c == TEXT_GREY => [0.82, 0.73, 0.59, 1.],
        2 if c == PANEL => [0.19, 0.148, 0.113, 1.],
        2 if c == DIM => [0.68, 0.57, 0.46, 1.],
        3 if c == TEXT_GREY => [0.73, 0.48, 0.22, 1.],
        3 if c == DIM => [0.59, 0.40, 0.22, 1.],
        3 if c == PANEL => [0.13, 0.075, 0.033, 1.],
        3 => [c[0] * 0.79, c[1] * 0.78, c[2] * 0.69, c[3]],
        _ => c,
    })
}
impl Thread {
    pub fn fold(&mut self) {
        let i = self.selected;
        let Some(block) = self.blocks.get(i) else {
            return;
        };
        if !block.hidden.is_empty() {
            let kids = std::mem::take(&mut self.blocks[i].hidden);
            self.blocks.splice(i + 1..i + 1, kids);
        } else {
            let depth = block.comment.0;
            let n = self.blocks[i + 1..]
                .iter()
                .take_while(|b| b.comment.0 > depth)
                .count();
            if n > 0 {
                let kids = self.blocks.drain(i + 1..i + 1 + n).collect();
                self.blocks[i].hidden = kids
            }
        }
        self.shift.0 = 0.;
    }
    fn restore(&mut self, v: &Visit) {
        let locate = |id| self.blocks.iter().position(|b| b.comment.3.id == id);
        if let Some(selected) = locate(v.selected) {
            self.selected = selected;
            self.first = locate(v.first)
                .filter(|i| *i <= selected)
                .unwrap_or(selected);
            self.offset = v.offset;
        }
    }
}
impl Block {
    pub fn hidden_count(&self) -> usize {
        self.hidden.iter().map(|b| 1 + b.hidden_count()).sum()
    }
    pub fn clear_layout(&mut self) {
        self.lines.clear();
        self.highlights.clear();
        for child in &mut self.hidden {
            child.clear_layout()
        }
    }
}
impl Reader {
    pub fn screen(&self) -> (i32, i32, Ink) {
        THEME.with(|t| t.set(self.library.theme));
        let (x, y) =
            [(0, 0), (2, 1), (0, 2), (-2, 1), (-2, -1), (0, -2), (2, -1)][self.clock.phase];
        (x, y, background())
    }
    pub fn suspend(&mut self) {
        self.clock.auto = false;
        self.flush_library()
    }
    pub(super) fn dirty(&mut self) {
        self.clock.save.get_or_insert_with(Instant::now);
    }
    pub(super) fn flush_library(&mut self) {
        if self.clock.save.take().is_none() {
            return;
        }
        if atomic_write(
            &self.file.with_file_name("library.json"),
            &serde_json::to_vec(&self.library).unwrap(),
        )
        .is_err()
        {
            self.warning = "Could not save reading settings".into()
        }
    }
    pub(super) fn record_story(&mut self, id: u64) {
        if self.library.visits.front().is_some_and(|v| v.id == id) {
            return;
        }
        let mut v = self
            .library
            .visits
            .iter()
            .position(|v| v.id == id)
            .and_then(|i| self.library.visits.remove(i))
            .unwrap_or_default();
        v.id = id;
        self.library.visits.push_front(v);
        self.library.visits.truncate(200);
        self.dirty()
    }
    pub(super) fn remember(&mut self) {
        if let Some((url, b, l)) = self.reading.position() {
            if !self
                .library
                .pages
                .front()
                .is_some_and(|p| p.0 == url && p.1 == b && p.2 == l)
            {
                self.library.pages.retain(|p| p.0 != url);
                self.library.pages.push_front((url.to_owned(), b, l));
                self.library.pages.truncate(200);
                let m = self.library.pages.front().unwrap();
                self.reading.marks.retain(|p| p.0 != m.0);
                self.reading.marks.push_front(m.clone());
                self.reading.marks.truncate(200);
                self.dirty()
            }
        }
        if self.tools.browsing() || (self.focus != Focus::Comments && !self.reading.active()) {
            return;
        }
        let Some(story) = self.list.get(self.row) else {
            return;
        };
        let id = story.id;
        let t = &self.thread;
        let key = |i: usize| t.blocks.get(i).map_or(0, |b| b.comment.3.id);
        let discussion = self.focus == Focus::Comments
            && !t.message.starts_with("Comments unavailable")
            && t.job.is_none()
            && t.due.is_none()
            && (!t.blocks.is_empty() || t.message == "No comments yet");
        if self.library.visits.front().is_some_and(|v| {
            v.id == id
                && (!discussion
                    || (v.selected == key(t.selected)
                        && v.first == key(t.first)
                        && v.offset == t.offset
                        && v.newest >= t.newest))
        }) {
            return;
        }
        let (selected, first, offset, newest) = (key(t.selected), key(t.first), t.offset, t.newest);
        self.record_story(id);
        if discussion {
            let v = self.library.visits.front_mut().unwrap();
            v.selected = selected;
            v.first = first;
            v.offset = offset;
            v.newest = v.newest.max(newest).max(id);
            self.dirty()
        }
    }
    pub(super) fn restore_thread(&mut self) {
        let Some(s) = self.list.get(self.row) else {
            return;
        };
        let t = &mut self.thread;
        t.newest = t.blocks.iter().map(|b| b.comment.3.id).max().unwrap_or(0);
        if let Some(v) = self.library.visit(s.id).filter(|v| v.newest > 0) {
            for b in &mut t.blocks {
                b.fresh = b.comment.3.id > v.newest
            }
            t.restore(v);
            let font = self.styles[Pane::Comments as usize].px();
            if let Some(b) = t.blocks.get_mut(t.first) {
                b.layout(font, t.face);
                t.offset = t.offset.min(b.lines.len().saturating_sub(1));
                let rows = (COMMENTS_H / (font as f32 * 1.24).ceil()).floor() as usize;
                if t.block_at(rows - 1, font)
                    .is_some_and(|last| last < t.selected)
                {
                    t.first = t.selected;
                    t.offset = 0
                }
            }
        }
    }
    pub(super) fn tick_tools(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.clock.tick).as_secs_f32().min(0.08);
        self.clock.tick = now;
        let mut changed = self.tools.poll();
        if self.clock.auto {
            let target = if self.reading.can_glide() {
                Pane::Article
            } else if self.focus == Focus::Comments && !self.reading.active() {
                Pane::Comments
            } else {
                self.clock.auto = false;
                return true;
            };
            let speed = [0.35, 0.6, 0.9, 1.3, 1.9][self.library.speed];
            if !self.glide(target, elapsed * speed / TEXT_RATE) {
                self.clock.auto = false;
                self.clock.last = now
            }
            changed = true
        }
        let idle = self.clock.last.elapsed().as_secs();
        let phase = if self.library.disable_guard {
            0
        } else {
            (self.clock.start.elapsed().as_secs() / 60 % 7) as usize
        };
        let dim = !self.library.disable_guard && !self.clock.auto && idle >= 180;
        let hidden = !self.library.keep_bar && idle >= 6;
        changed |= (phase, dim, hidden) != (self.clock.phase, self.clock.dim, self.clock.hidden);
        self.clock.phase = phase;
        self.clock.dim = dim;
        self.clock.hidden = hidden;
        if self
            .clock
            .save
            .is_some_and(|d| d.elapsed() >= Duration::from_secs(2))
        {
            self.flush_library()
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reply(id: u64, depth: usize) -> Block {
        let mut c = Comment::from_html(depth, "name".into(), "reply");
        c.3.id = id;
        let mut b = Block::new(c);
        b.lines = vec![String::new(); 3];
        b
    }
    #[test]
    fn nested_branches_restore_in_order() {
        let mut t = Thread {
            blocks: vec![reply(1, 0), reply(2, 1), reply(3, 2), reply(4, 0)],
            ..Default::default()
        };
        t.selected = 1;
        t.fold();
        t.selected = 0;
        t.fold();
        assert_eq!(t.blocks.len(), 2);
        assert_eq!(t.blocks[0].hidden_count(), 2);
        t.fold();
        t.selected = 1;
        t.fold();
        assert_eq!(
            t.blocks.iter().map(|b| b.comment.3.id).collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
    }
    #[test]
    fn filters_match_title_and_host() {
        let l = Library {
            filters: vec!["example.org".into(), "bikes".into()],
            ..Default::default()
        };
        let mut story = Story::default();
        story.url = "https://example.org/a".into();
        assert!(l.hidden(&story));
        story.url = "https://other.net/bikes".into();
        assert!(!l.hidden(&story));
        story.title = "Electric Bikes".into();
        assert!(l.hidden(&story));
    }
    #[test]
    fn restore_by_id_after_reordering_and_flag_new_replies() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-library-fixture"));
        r.library = Default::default();
        r.list = vec![Story::default()];
        r.list[0].id = 10;
        r.focus = Focus::Comments;
        r.thread.blocks = vec![reply(30, 0), reply(20, 0)];
        r.thread.newest = 30;
        r.thread.selected = 1;
        r.thread.offset = 1;
        r.remember();
        r.library = serde_json::from_slice(&serde_json::to_vec(&r.library).unwrap()).unwrap();
        r.thread = Thread {
            blocks: vec![reply(45, 0), reply(30, 0), reply(20, 0)],
            ..Default::default()
        };
        r.restore_thread();
        assert_eq!(
            (r.thread.selected, r.thread.first, r.thread.offset),
            (2, 1, 1)
        );
        assert!(r.thread.blocks[0].fresh);
        assert!(!r.thread.blocks[1].fresh);
        r.remember();
        r.restore_thread();
        assert!(!r.thread.blocks[0].fresh);
    }
    #[test]
    fn oled_idle_and_wake() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-library-fixture"));
        r.library = Default::default();
        r.clock.last = Instant::now() - Duration::from_secs(181);
        r.clock.start = Instant::now() - Duration::from_secs(65);
        r.tick_tools();
        assert!(r.clock.dim && r.clock.hidden);
        assert_ne!(r.clock.phase, 0);
        r.clock.last = Instant::now();
        r.tick_tools();
        assert!(!r.clock.dim && !r.clock.hidden);
        r.library.disable_guard = true;
        r.tick_tools();
        assert_eq!(r.clock.phase, 0);
    }
    #[test]
    fn history_is_bounded_and_unique() {
        let mut r = Reader::empty(std::env::temp_dir().join("hnnative-library-fixture"));
        for id in 1..=230 {
            r.record_story(id)
        }
        r.record_story(45);
        assert_eq!(r.library.visits.len(), 200);
        assert_eq!(r.library.visits.front().unwrap().id, 45);
        assert!(r.library.visit(1).is_none());
    }
}
