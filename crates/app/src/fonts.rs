use super::*;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Face(pub usize);

impl Face {
    fn name(self) -> &'static str {
        text::FAMILIES[self.0].0
    }
    pub(super) fn load(file: &std::path::Path) -> Self {
        let saved = std::fs::read_to_string(file).unwrap_or_default();
        Face(
            text::FAMILIES
                .iter()
                .position(|f| f.0 == saved.trim())
                .unwrap_or(0),
        )
    }
    fn next(self, step: isize) -> Face {
        Face((self.0 as isize + step).rem_euclid(text::FAMILIES.len() as isize) as usize)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Style {
    pub face: Face,
    pub size: usize,
}

impl Pane {
    const ALL: [Pane; 3] = [Pane::Stories, Pane::Comments, Pane::Article];
    fn key(self) -> &'static str {
        match self {
            Pane::Stories => "stories",
            Pane::Comments => "comments",
            Pane::Article => "reader",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Pane::Stories => "Story list",
            Pane::Comments => "Comments",
            Pane::Article => "Reader Mode",
        }
    }
}
impl Style {
    pub(super) fn load(dir: &std::path::Path) -> [Self; 3] {
        // Pre-0.9 shared settings remain the fallback until each pane is customized.
        let legacy = Style {
            face: Face::load(&dir.join("font-family")),
            size: read_size(&dir.join("font-size")),
        };
        let read = |path| {
            std::fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        };
        let saved = read(dir.join("reading-styles.json"));
        Pane::ALL.map(|pane| {
            let Some(v) = saved
                .as_ref()
                .and_then(|v| v.get(pane.key()))
                .cloned()
                .or_else(|| read(dir.join(format!("font-{}.json", pane.key()))))
            else {
                return legacy;
            };
            let face = text::FAMILIES
                .iter()
                .position(|f| Some(f.0) == v["family"].as_str())
                .map(Face)
                .unwrap_or(legacy.face);
            let size = v["size"]
                .as_u64()
                .filter(|n| *n < SIZES.len() as u64)
                .map(|n| n as usize)
                .unwrap_or(legacy.size);
            Style { face, size }
        })
    }
    pub(super) fn resized(mut self, delta: isize) -> Self {
        self.size = self.size.saturating_add_signed(delta).min(SIZES.len() - 1);
        self
    }
    pub(super) fn px(self) -> i32 {
        SIZES[self.size]
    }
    pub(super) fn percent(self) -> i32 {
        (self.px() * 100 + 14) / 29
    }
}

impl Reader {
    pub(super) fn font_input(&mut self, k: &InputKind<u32>) -> bool {
        let Some(mut style) = self.picker else {
            let open = match *k {
                InputKind::Key {
                    edge: Edge::Down,
                    sym,
                    wcode,
                    ..
                } => matches!(sym, 48 | 102) || wcode == 48,
                InputKind::Click { x, y, .. } if y > 1016. => {
                    if self.reading.active() {
                        self.reading.can_glide() && (850.0..1110.).contains(&x)
                    } else {
                        (1210.0..1400.).contains(&x)
                    }
                }
                _ => false,
            };
            if open {
                self.reading.press = None;
                self.picker = Some(self.style(self.active_pane()));
                self.font_error = false;
            }
            return open;
        };
        let mut choice = style.face;
        let mut accept = false;
        let mut all = false;
        match *k {
            InputKind::Key {
                edge: Edge::Down,
                sym,
                wcode,
                ..
            } if matches!(wcode, 404 | 487) || matches!(sym, 115 | 0x4000003b) => {
                all = true;
                accept = true;
            }
            InputKind::Key {
                edge: Edge::Down,
                sym,
                wcode,
                ..
            } if matches!(wcode, 405 | 488) || matches!(sym, 45 | 0x4000003c) => {
                style = style.resized(-1)
            }
            InputKind::Key {
                edge: Edge::Down,
                sym,
                wcode,
                ..
            } if matches!(wcode, 406 | 489) || matches!(sym, 43 | 61 | 0x4000003d) => {
                style = style.resized(1)
            }
            InputKind::Key {
                key: Key::Up | Key::Left,
                edge: Edge::Down | Edge::Repeat,
                ..
            } => choice = choice.next(-1),
            InputKind::Key {
                key: Key::Down | Key::Right,
                edge: Edge::Down | Edge::Repeat,
                ..
            } => choice = choice.next(1),
            InputKind::Key {
                key: Key::Back,
                edge: Edge::Down,
                ..
            } => {
                self.picker = None;
                return true;
            }
            InputKind::Key {
                key: Key::Ok,
                edge: Edge::Down,
                ..
            } => accept = true,
            InputKind::Wheel { dy } => choice = choice.next(if dy > 0. { -1 } else { 1 }),
            InputKind::Pointer { x, y, .. } | InputKind::Click { x, y, .. } => {
                let click = matches!(k, InputKind::Click { .. });
                if (72.0..650.).contains(&x) && (146.0..971.).contains(&y) {
                    choice = Face(((y - 146.) / 75.) as usize);
                    accept = click;
                } else if click && (875.0..975.).contains(&y) {
                    if (1400.0..1530.).contains(&x) {
                        style = style.resized(-1);
                    }
                    if (1530.0..1660.).contains(&x) {
                        style = style.resized(1);
                    }
                    if (754.0..1000.).contains(&x) {
                        accept = true
                    }
                    if (1000.0..1400.).contains(&x) {
                        all = true;
                        accept = true;
                    }
                    if (1660.0..1848.).contains(&x) {
                        self.picker = None;
                        return true;
                    }
                }
            }
            _ => return true,
        }
        style.face = choice;
        self.picker = Some(style);
        if accept && self.save_style(style, all) {
            self.picker = None;
        }
        true
    }
    pub(super) fn save_style(&mut self, style: Style, all: bool) -> bool {
        let active = self.active_pane();
        let mut next = self.styles;
        if all {
            let resized = style.size != self.style(active).size;
            for entry in &mut next {
                entry.face = style.face;
                if resized {
                    entry.size = style.size;
                }
            }
        } else {
            next[active as usize] = style;
        }
        // One atomic replacement prevents a failed write from changing only some views.
        let mut data = serde_json::json!({});
        for pane in Pane::ALL {
            let entry = next[pane as usize];
            data[pane.key()] = serde_json::json!({"family":entry.face.name(),"size":entry.size});
        }
        if atomic_write(
            &self.file.with_file_name("reading-styles.json"),
            data.to_string().as_bytes(),
        )
        .is_err()
        {
            self.warning = "Could not save reading settings".into();
            self.font_error = true;
            return false;
        }
        self.warning.clear();
        if crate::DATA_TEMPORARY.load(std::sync::atomic::Ordering::Relaxed) {
            self.warning = "Temporary storage only".into()
        }
        for pane in Pane::ALL {
            let style = next[pane as usize];
            if self.style(pane) == style {
                continue;
            }
            self.styles[pane as usize] = style;
            match pane {
                Pane::Stories => {
                    self.titles.clear();
                    self.story_shift.0 = 0.;
                    self.align();
                }
                Pane::Comments => {
                    for thread in std::iter::once(&mut self.thread)
                        .chain(self.recent.iter_mut().map(|(_, t)| t))
                    {
                        thread.face = style.face;
                        thread.resize(style.px());
                    }
                }
                Pane::Article => self.reading.set_face(style.face),
            }
        }
        true
    }
    pub(super) fn draw_fonts(&self, style: Style) {
        let choice = style.face;
        let pane = self.active_pane();
        label(84., 55., 43, WHITE, true, pane.title());
        label(
            555.,
            73.,
            22,
            DIM,
            false,
            &format!("{:02} / {}", choice.0 + 1, text::FAMILIES.len()),
        );
        for (i, (name, _, _)) in text::FAMILIES.iter().enumerate() {
            let face = Face(i);
            let y = 146. + 75. * i as f32;
            if face == choice {
                rect(72., y, 578., 69., 13., [0.24, 0.155, 0.105, 1.]);
                rect(72., y + 10., 5., 49., 2., ORANGE);
            }
            face.label(
                103.,
                y + 13.,
                32,
                if choice == face { ORANGE } else { WHITE },
                false,
                name,
            );
            if face == self.style(pane).face {
                label(527., y + 20., 20, DIM, true, "In use")
            }
        }
        rect(700., 60., 1148., 945., 25., PANEL);
        let font = style.px();
        let pct = (font * 100 + 14) / 29;
        label(
            758.,
            116.,
            24,
            ORANGE,
            true,
            &format!("PREVIEW     /     {}%", pct),
        );
        choice.label(758., 158., 46, WHITE, true, choice.name());
        choice.label(1650., 106., 78, ORANGE, false, "Aa");
        rect(758., 248., 1032., 2., 1., [0.22, 0.24, 0.28, 1.]);
        let title = self
            .list
            .get(self.row)
            .map(|s| s.title.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("The small details that make a great display");
        let lh = (font as f32 * 1.35).ceil();
        let mut y = 292.;
        let lines = choice.wrap(title, 1026., font, true);
        for (i, line) in lines.iter().take(2).enumerate() {
            let line = if i == 1 && lines.len() > 2 {
                choice.short(&lines[1..].join(" "), 1026., font, true)
            } else {
                line.clone()
            };
            choice.label(758., y, font, WHITE, true, &line);
            y += lh;
        }
        y += 30.;
        let sample = "A quiet evening, a good story and a few minutes to read. Which letters are easiest to tell apart from the couch?";
        for line in choice.wrap(sample, 1026., font, false).iter().take(4) {
            choice.label(758., y, font, WHITE, false, line);
            y += lh;
        }
        choice.label(
            758.,
            y + 34.,
            font,
            DIM,
            false,
            "Aa  Il1  O0  0123456789  Éőű",
        );
        if self.font_error {
            label(
                758.,
                831.,
                25,
                ORANGE,
                true,
                "Could not save this font. Try again or press Back.",
            )
        }
        rect(754., 884., 232., 76., 16., ORANGE);
        label(780., 902., 28, DARK, true, "OK   Apply");
        rect(1006., 884., 380., 76., 16., [0.09, 0.22, 0.17, 1.]);
        rect(1026., 913., 18., 18., 9., [0.25, 0.82, 0.53, 1.]);
        let action = if style.size == self.style(pane).size {
            "Font for all views"
        } else {
            "Font + size for all"
        };
        label(1060., 903., 26, WHITE, true, action);
        rect(1420., 913., 18., 18., 9., [1., 0.82, 0.23, 1.]);
        label(1450., 902., 28, WHITE, true, "A−");
        rect(1540., 913., 18., 18., 9., [0.31, 0.62, 1., 1.]);
        label(1570., 902., 28, WHITE, true, "A+");
        label(1700., 904., 26, DIM, true, "Back");
    }
}
