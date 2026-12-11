use super::*;
use discover::{Hit, Query};

#[derive(Clone, Copy, PartialEq)]
enum Form {
    Stories,
    Comments,
    Wiki,
    Filter,
}
#[derive(Clone)]
enum Action {
    Fold,
    Search(Form),
    Time,
    Profile,
    Related,
    Filters,
    Theme,
    Images,
    Auto,
    Speed,
    Bar,
    Guard,
    Remove(usize),
    Lookup(Query),
    Open(String),
    None,
}
type Row = (String, String, Action);
#[derive(Default)]
struct Panel {
    title: String,
    rows: Vec<Row>,
    index: usize,
    edit: Option<Form>,
    text: String,
    key: usize,
}
#[derive(Default)]
pub(super) struct Tools {
    panels: Vec<Panel>,
    job: Job<Vec<Hit>>,
    query: Option<Query>,
    suspended: Vec<(usize, Vec<Panel>)>,
}
fn row(name: &str, detail: &str, action: Action) -> Row {
    (name.into(), detail.into(), action)
}
fn toggle(b: bool) -> &'static str {
    if b {
        "On"
    } else {
        "Off"
    }
}
const KEYS: [&str; 40] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o", "p", "q", "r", "s",
    "t", "u", "v", "w", "x", "y", "z", "-", ".", "/", "_", "0", "1", "2", "3", "4", "5", "6", "7",
    "8", "9",
];
impl Tools {
    pub(super) fn browsing(&self) -> bool {
        !self.suspended.is_empty()
    }
    pub fn active(&self) -> bool {
        !self.panels.is_empty()
    }
    fn panel(&mut self, title: &str, rows: Vec<Row>) {
        self.panels.push(Panel {
            title: title.into(),
            rows,
            ..Default::default()
        })
    }
    pub fn poll(&mut self) -> bool {
        let Some(result) = receive(&mut self.job) else {
            return false;
        };
        let Some(p) = self.panels.last_mut() else {
            return false;
        };
        p.rows = match result {
            Err(_) => vec![row(
                "Could not load results",
                "Back to try again",
                Action::None,
            )],
            Ok(v) if v.is_empty() => vec![row("No matches", "Back to return", Action::None)],
            Ok(v) => v
                .into_iter()
                .enumerate()
                .map(|(i, h)| {
                    let action = match &self.query {
                        Some(Query::Profile(name)) if i < 2 => {
                            Action::Lookup(Query::By(name.clone(), i == 1))
                        }
                        _ if h.url.is_empty() => Action::None,
                        _ => Action::Open(h.url),
                    };
                    (h.title, h.desc, action)
                })
                .collect(),
        };
        true
    }
    pub fn draw(&self) {
        let Some(p) = self.panels.last() else { return };
        label(
            124.,
            66.,
            44,
            ORANGE,
            true,
            &short(&p.title, 1450., 44, true),
        );
        label(1610., 80., 25, DIM, false, "Back   Return");
        if p.edit.is_some() {
            rect(124., 175., 1672., 92., 16., PANEL);
            let tail = p
                .text
                .chars()
                .rev()
                .take(62)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>();
            label(150., 197., 35, TEXT_GREY, true, &format!("{tail}▏"));
            for (i, key) in KEYS
                .iter()
                .chain(["Space", "Delete", "Go"].iter())
                .enumerate()
            {
                let (x, y, w) = key_box(i);
                let active = p.key == i;
                rect(x, y, w, 86., 14., if active { ORANGE } else { PANEL });
                label(
                    x + (w - width(key, 32, true)) / 2.,
                    y + 21.,
                    32,
                    if active { DARK } else { TEXT_GREY },
                    true,
                    key,
                )
            }
            label(124.,939.,26,DIM,false,"Arrows   Move      OK   Type      Green   Go      Red   Delete      USB keyboard supported");
            return;
        }
        let first = p.index.saturating_sub(7);
        for (i, (name, desc, _)) in p.rows.iter().enumerate().skip(first).take(8) {
            let y = 160. + (i - first) as f32 * 102.;
            let active = i == p.index;
            if active {
                rect(104., y, 1712., 96., 14., PANEL);
                rect(104., y + 13., 5., 70., 2., ORANGE)
            }
            label(
                135.,
                y + 10.,
                32,
                if active { ORANGE } else { TEXT_GREY },
                true,
                &short(name, 1640., 32, true),
            );
            label(
                136.,
                y + 54.,
                24,
                DIM,
                false,
                &short(desc, 1640., 24, false),
            );
        }
        label(
            124.,
            1004.,
            25,
            DIM,
            false,
            &format!(
                "{} / {}      ↑ ↓   Browse      OK   Select      ←   Back",
                p.index + 1,
                p.rows.len()
            ),
        )
    }
}
fn key_box(i: usize) -> (f32, f32, f32) {
    if i < 40 {
        (
            124. + (i % 10) as f32 * 168.,
            326. + (i / 10) as f32 * 104.,
            156.,
        )
    } else {
        (124. + (i - 40) as f32 * 560., 742., 548.)
    }
}
impl Reader {
    fn author(&self) -> String {
        if self.focus == Focus::Comments {
            if let Some(b) = self
                .thread
                .blocks
                .get(self.thread.selected)
                .filter(|b| b.comment.3.id > 0)
            {
                return b.comment.1.clone();
            }
        }
        self.list
            .get(self.row)
            .map(|s| s.by.clone())
            .unwrap_or_default()
    }
    fn menu(&mut self, index: usize) {
        let l = &self.library;
        let mut rows = vec![];
        if self.focus == Focus::Comments && !self.reading.active() {
            let i = self.thread.selected;
            if let Some(b) = self.thread.blocks.get(i) {
                if !b.hidden.is_empty() {
                    rows.push(row(
                        &format!("Expand {} replies", b.hidden_count()),
                        "2   Toggle this branch",
                        Action::Fold,
                    ))
                } else if self
                    .thread
                    .blocks
                    .get(i + 1)
                    .is_some_and(|n| n.comment.0 > b.comment.0)
                {
                    rows.push(row(
                        "Collapse replies",
                        "2   Toggle this branch",
                        Action::Fold,
                    ))
                }
            }
        }
        if self.reading.active() {
            rows.push(row(
                "Look up on Wikipedia",
                "Search without losing your place",
                Action::Search(Form::Wiki),
            ))
        }
        rows.extend([
            row(
                "Search stories",
                "Find submissions across Hacker News",
                Action::Search(Form::Stories),
            ),
            row(
                "Search comments",
                "Find replies by their text",
                Action::Search(Form::Comments),
            ),
            row(
                "Time machine",
                "Top stories by day, week, month or year",
                Action::Time,
            ),
        ]);
        let name = self.author();
        if !self.tools.browsing() && !name.is_empty() && name != "[deleted]" {
            rows.push(row(
                &format!("Profile   ·   {name}"),
                "Biography, karma, submissions and replies",
                Action::Profile,
            ))
        }
        if !self.tools.browsing() && self.list.get(self.row).is_some_and(|s| !s.url.is_empty()) {
            rows.push(row(
                "Related discussions",
                "Other submissions of this story URL",
                Action::Related,
            ))
        }
        if !self.reading.active() {
            rows.push(row(
                "Look up on Wikipedia",
                "Search the English encyclopedia",
                Action::Search(Form::Wiki),
            ))
        }
        rows.push(row(
            "Keyword filters",
            &format!(
                "{} hidden terms   ·   Match titles and domains",
                l.filters.len()
            ),
            Action::Filters,
        ));
        rows.push(row(
            "Reading theme",
            library::THEMES[l.theme],
            Action::Theme,
        ));
        rows.push(row(
            "Inline images",
            &format!(
                "{}   ·   Downloads visible images from article sites. Press 4 to enlarge.",
                toggle(l.images)
            ),
            Action::Images,
        ));
        rows.push(row(
            "Auto-scroll",
            "3   Start or pause in a discussion or article",
            Action::Auto,
        ));
        rows.push(row(
            "Scroll speed",
            &format!("{} / 5   ·   Press OK to cycle", l.speed + 1),
            Action::Speed,
        ));
        rows.push(row(
            "Hide toolbar",
            &format!(
                "{}   ·   After six seconds of inactivity",
                toggle(!l.keep_bar)
            ),
            Action::Bar,
        ));
        rows.push(row(
            "OLED protection",
            &format!(
                "{}   ·   Shift every minute and dim after three minutes idle",
                toggle(!l.disable_guard)
            ),
            Action::Guard,
        ));
        self.tools.panel("Tools", rows);
        let p = self.tools.panels.last_mut().unwrap();
        p.index = index.min(p.rows.len() - 1);
    }
    fn filters(&mut self) {
        let mut rows = vec![row(
            "Add a filter",
            "Hide matching stories in the six live feeds",
            Action::Search(Form::Filter),
        )];
        for (i, f) in self.library.filters.iter().enumerate() {
            rows.push(row(f, "OK   Remove filter", Action::Remove(i)))
        }
        self.tools.panel("Keyword filters", rows)
    }
    fn time_machine(&mut self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let day = 86400;
        let today = now / day * day;
        let mut rows = vec![];
        for (title, start, end) in [
            ("Yesterday", today - day, today),
            ("Past week", now - 7 * day, now),
            ("Past month", now - 30 * day, now),
        ] {
            rows.push(row(
                title,
                "Top stories",
                Action::Lookup(Query::Time(start, end)),
            ))
        }
        for year in (2006..=discover::year(now)).rev() {
            rows.push(row(
                &year.to_string(),
                "Top stories",
                Action::Lookup(Query::Time(
                    discover::year_start(year),
                    discover::year_start(year + 1),
                )),
            ))
        }
        self.tools.panel("Time machine", rows)
    }
    fn lookup(&mut self, q: Query) {
        let title = match &q {
            Query::Profile(n) => format!("Profile   ·   {n}"),
            Query::By(n, c) => format!("{} by {n}", if *c { "Comments" } else { "Stories" }),
            Query::Time(..) => "Top stories".into(),
            Query::Related(..) => "Related discussions".into(),
            Query::Wiki(t) => format!("Wikipedia   ·   {t}"),
            Query::Search(t, c) => format!("{}   ·   {t}", if *c { "Comments" } else { "Stories" }),
        };
        self.tools
            .panel(&title, vec![row("Searching…", "", Action::None)]);
        self.tools.query = Some(q.clone());
        self.tools.job = request(&self.client, move |c| discover::lookup(c, q))
    }
    fn act(&mut self, a: Action) {
        let index = self.tools.panels.last().map_or(0, |p| p.index);
        match a {
            Action::None => return,
            Action::Fold => {
                self.thread.fold();
                self.tools.panels.clear();
                return;
            }
            Action::Auto => {
                self.tools.panels.clear();
                if !self.reading.active() {
                    self.focus = Focus::Comments
                }
                self.clock.auto = true;
                return;
            }
            Action::Search(form) => {
                self.tools.panel(
                    match form {
                        Form::Wiki => "Wikipedia",
                        Form::Filter => "New keyword or domain",
                        Form::Stories => "Search stories",
                        Form::Comments => "Search comments",
                    },
                    vec![],
                );
                self.tools.panels.last_mut().unwrap().edit = Some(form);
                return;
            }
            Action::Time => return self.time_machine(),
            Action::Profile => return self.lookup(Query::Profile(self.author())),
            Action::Related => {
                if let Some(s) = self.list.get(self.row) {
                    return self.lookup(Query::Related(s.url.clone(), s.id));
                }
            }
            Action::Filters => return self.filters(),
            Action::Remove(i) => {
                self.library.filters.remove(i);
                self.filters_changed();
                return;
            }
            Action::Lookup(q) => return self.lookup(q),
            Action::Open(url) => {
                if let Some(
                    Query::Search(_, false)
                    | Query::By(_, false)
                    | Query::Time(..)
                    | Query::Related(..),
                ) = &self.tools.query
                {
                    if let Some(id) = url.split_once("?id=").and_then(|(_, v)| v.parse().ok()) {
                        self.record_story(id);
                    }
                }
                let depth = self.reading.depth();
                if depth >= 5 {
                    self.tools.suspended.pop();
                }
                self.tools
                    .suspended
                    .push((depth.min(4), std::mem::take(&mut self.tools.panels)));
                self.reading.push(url, String::new(), None);
                return;
            }
            Action::Theme => self.library.theme = (self.library.theme + 1) % 4,
            Action::Images => {
                self.library.images ^= true;
                self.reading.images(self.library.images)
            }
            Action::Speed => self.library.speed = (self.library.speed + 1) % 5,
            Action::Bar => self.library.keep_bar ^= true,
            Action::Guard => self.library.disable_guard ^= true,
        }
        self.dirty();
        self.tools.panels.pop();
        self.menu(index)
    }
    fn filters_changed(&mut self) {
        self.dirty();
        self.tools.panels.pop();
        if let Some(p) = self.tools.panels.last_mut() {
            if let Some(row) = p.rows.iter_mut().find(|r| matches!(r.2, Action::Filters)) {
                row.1 = format!(
                    "{} hidden terms   ·   Match titles and domains",
                    self.library.filters.len()
                );
            }
        }
        self.filters();
        if self.tab < 6 {
            self.filters_pending = true
        }
    }
    fn submit(&mut self) {
        let p = self.tools.panels.last().unwrap();
        let term = p.text.trim().to_owned();
        if term.is_empty() {
            return;
        }
        match p.edit.unwrap() {
            Form::Filter => {
                let term = term.to_lowercase();
                if !self.library.filters.contains(&term) {
                    self.library.filters.push(term)
                }
                self.tools.panels.pop();
                self.filters_changed()
            }
            Form::Wiki => self.lookup(Query::Wiki(term)),
            f => self.lookup(Query::Search(term, f == Form::Comments)),
        }
    }
    pub(super) fn tools_input(&mut self, k: &InputKind<u32>) -> bool {
        if self.picker.is_some() || self.qr.is_some() {
            return false;
        }
        if !self.tools.active() {
            if self.reading.zoom_input(k) {
                return true;
            }
            let code = match *k {
                InputKind::Key {
                    edge: Edge::Down,
                    sym,
                    wcode,
                    ..
                } => {
                    if (49..=52).contains(&wcode) {
                        wcode
                    } else {
                        sym
                    }
                }
                InputKind::Click { x, y, .. }
                    if (!self.reading.active() && y < 70. && x < 437.)
                        || (self.reading.active() && y > 1016. && (680.0..845.).contains(&x)) =>
                {
                    49
                }
                _ => return false,
            };
            match code {
                49 => {
                    self.reading.press = None;
                    self.menu(0)
                }
                50 if self.focus == Focus::Comments && !self.reading.active() => self.thread.fold(),
                51 => {
                    if !self.reading.active() {
                        self.focus = Focus::Comments
                    }
                    self.clock.auto ^= true
                }
                52 if self.reading.active() => self.reading.zoom(),
                _ => return false,
            }
            return true;
        }
        if matches!(
            k,
            InputKind::Key {
                edge: Edge::Repeat,
                key: Key::Ok | Key::Back,
                ..
            }
        ) {
            return true;
        }
        let (key, sym, wcode, click) = match *k {
            InputKind::Key {
                key,
                edge: Edge::Down | Edge::Repeat,
                sym,
                wcode,
                ..
            } => (key, sym, wcode, None),
            InputKind::Click { x, y, .. } => (Key::Ok, 0, 0, Some((x, y))),
            InputKind::Wheel { dy } => (if dy > 0. { Key::Up } else { Key::Down }, 0, 0, None),
            _ => return true,
        };
        let p = self.tools.panels.last_mut().unwrap();
        if (key == Key::Back && sym != 113)
            || (key == Key::Left && p.edit.is_none())
            || click.is_some_and(|(x, y)| x > 1570. && y < 140.)
        {
            self.tools.job = None;
            self.tools.panels.pop();
            if self.tools.panels.is_empty() && self.filters_pending && !self.reading.active() {
                self.filters_pending = false;
                self.select(self.tab)
            }
            return true;
        }
        if p.edit.is_some() {
            if sym == 113 {
                if p.text.len() < 96 {
                    p.text.push('q')
                }
                return true;
            }
            if let Some((x, y)) = click {
                let Some(i) = (0..43).find(|&i| {
                    let (a, b, w) = key_box(i);
                    x >= a && x < a + w && y >= b && y < b + 86.
                }) else {
                    return true;
                };
                p.key = i
            }
            if matches!(wcode, 404 | 487) {
                self.submit();
                return true;
            }
            if sym == 8 || matches!(wcode, 403 | 486) {
                p.text.pop();
                return true;
            }
            let i = p.key;
            match key {
                Key::Left => p.key = i.saturating_sub(1),
                Key::Right => p.key = (i + 1).min(42),
                Key::Up => {
                    p.key = if i >= 40 {
                        [31, 35, 38][i - 40]
                    } else {
                        i.saturating_sub(10)
                    }
                }
                Key::Down => {
                    p.key = if i >= 40 {
                        i
                    } else if i >= 30 {
                        40 + (i - 30) * 3 / 10
                    } else {
                        i + 10
                    }
                }
                Key::Ok => match i {
                    42 => self.submit(),
                    41 => {
                        p.text.pop();
                    }
                    _ if p.text.len() < 96 => p.text.push_str(if i == 40 { " " } else { KEYS[i] }),
                    _ => (),
                },
                _ if (32..127).contains(&sym) && p.text.len() < 96 => {
                    p.text.push(sym as u8 as char)
                }
                _ => (),
            }
        } else {
            if let Some((x, y)) = click {
                if !(104.0..1816.).contains(&x) || !(160.0..976.).contains(&y) {
                    return true;
                }
                let i = p.index.saturating_sub(7) + ((y - 160.) / 102.) as usize;
                if i >= p.rows.len() {
                    return true;
                }
                p.index = i
            }
            match key {
                Key::Up => p.index = p.index.saturating_sub(1),
                Key::Down => p.index = (p.index + 1).min(p.rows.len() - 1),
                Key::Ok | Key::Right => {
                    let action = p.rows[p.index].2.clone();
                    self.act(action)
                }
                _ => {}
            }
        }
        true
    }
    pub(super) fn after_input(&mut self) {
        while self
            .tools
            .suspended
            .last()
            .is_some_and(|(n, _)| self.reading.depth() <= *n)
        {
            self.tools.panels = self.tools.suspended.pop().unwrap().1;
        }
        if self.filters_pending && !self.tools.active() && !self.reading.active() {
            self.filters_pending = false;
            self.select(self.tab)
        }
    }
}
