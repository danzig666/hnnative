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

impl Reader {
    pub(super) fn font_input(&mut self, k: &InputKind<u32>) -> bool {
        let Some(mut choice) = self.picker else {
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
                self.picker = Some(self.face);
                self.font_error = false;
            }
            return open;
        };
        let mut accept = false;
        match *k {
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
                    if (754.0..1074.).contains(&x) {
                        accept = true
                    }
                    if (1100.0..1400.).contains(&x) {
                        self.picker = None;
                        return true;
                    }
                }
            }
            _ => return true,
        }
        self.picker = Some(choice);
        if accept {
            if atomic_write(
                &self.file.with_file_name("font-family"),
                choice.name().as_bytes(),
            )
            .is_err()
            {
                self.font_error = true;
                return true;
            }
            self.picker = None;
            self.apply_face(choice);
        }
        true
    }
    pub(super) fn apply_face(&mut self, face: Face) {
        self.face = face;
        self.titles.clear();
        let size = self.font();
        for thread in
            std::iter::once(&mut self.thread).chain(self.recent.iter_mut().map(|(_, t)| t))
        {
            thread.face = face;
            thread.resize(size)
        }
        self.reading.set_face(face);
    }
    pub(super) fn draw_fonts(&self, choice: Face) {
        label(84., 55., 43, WHITE, true, "Reading font");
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
            if face == self.face {
                label(527., y + 20., 20, DIM, true, "In use")
            }
        }
        rect(700., 60., 1148., 945., 25., PANEL);
        let font = self.font();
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
        rect(754., 884., 320., 76., 16., ORANGE);
        label(795., 902., 28, DARK, true, "OK   Use font");
        label(1110., 904., 26, WHITE, true, "Back   Cancel");
        label(1562., 905., 24, DIM, false, "↑ ↓   Preview");
    }
}
