use super::*;
#[derive(Default)]
pub(super) struct Photos {
    pub enabled: bool,
    pub full: Option<usize>,
    pub visible: Vec<(usize, f32, f32)>,
    pictures: VecDeque<(usize, u32, f32, f32)>,
    loading: Option<(usize, Receiver<anyhow::Result<image::RgbaImage>>)>,
}
impl Drop for Photos {
    fn drop(&mut self) {
        for (_, tex, _, _) in self.pictures.drain(..) {
            if tex != 0 {
                gfx::delete_tex(tex)
            }
        }
    }
}
impl Photos {
    pub fn poll(&mut self) -> bool {
        let Some((id, rx)) = &self.loading else {
            return false;
        };
        let entry = match rx.try_recv() {
            Ok(Ok(pic)) => {
                let (w, h) = pic.dimensions();
                let tex = gfx::upload_rgba(0, w as i32, h as i32, pic.as_ptr());
                (*id, tex, w as f32, h as f32)
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return false,
            _ => (*id, 0, 1., 1.),
        };
        self.pictures.push_front(entry);
        if self.pictures.len() > 4 {
            if let Some((_, tex, _, _)) = self.pictures.pop_back() {
                if tex != 0 {
                    gfx::delete_tex(tex)
                }
            }
        }
        self.loading = None;
        true
    }
    pub fn render(&mut self, id: usize, url: &str, y: f32, h: f32) {
        self.visible.push((id, y, h));
        if let Some(&(_, tex, w, height)) = self.pictures.iter().find(|p| p.0 == id) {
            if tex == 0 {
                label(50., y + 10., 23, DIM, false, "Image unavailable");
                return;
            }
            let scale = (1800. / w).min(h / height);
            gfx::draw_tex(
                tex,
                960. - w * scale / 2.,
                y,
                w * scale,
                height * scale,
                5.,
                [1f32; 4].as_ptr(),
            );
            label(38., y, 22, DIM, false, "4   Enlarge")
        } else {
            label(50., y + 10., 23, DIM, false, "Loading image…");
            if self.loading.is_none() {
                let url = url.to_owned();
                let (tx, rx) = channel();
                self.loading = Some((id, rx));
                std::thread::spawn(move || {
                    let _ = tx.send(article::photo(&url));
                });
            }
        }
    }
    pub fn enlarge(&mut self, y: Option<f32>) -> bool {
        for &(id, top, h) in &self.visible {
            if y.is_none_or(|v| v >= top && v < top + h)
                && self.pictures.iter().any(|e| e.0 == id && e.1 != 0)
            {
                self.full = Some(id);
                return true;
            }
        }
        false
    }
    pub fn zoomed(&self) {
        if let Some(&(_, tex, w, h)) = self.pictures.iter().find(|p| Some(p.0) == self.full) {
            let scale = (1920. / w).min(1080. / h);
            rect(0., 0., 1920., 1080., 0., [0., 0., 0., 1.]);
            gfx::draw_tex(
                tex,
                (1920. - w * scale) / 2.,
                (1080. - h * scale) / 2.,
                w * scale,
                h * scale,
                0.,
                [1f32; 4].as_ptr(),
            );
        }
    }
}
pub(super) fn syntax(face: Face, mut x: f32, y: f32, size: i32, line: &str) {
    let mut text = line;
    while !text.is_empty() {
        let c = text.chars().next().unwrap();
        let (len, ink) =
            if text.starts_with("//") || text.starts_with('#') || text.starts_with("-- ") {
                (text.len(), [0.47, 0.61, 0.5, 1.])
            } else if c == '"' || c == '\'' || c == '`' {
                (
                    text[1..].find(c).map_or(text.len(), |i| i + 2),
                    [0.78, 0.68, 0.44, 1.],
                )
            } else if c.is_alphanumeric() || c == '_' {
                let len = text
                    .find(|ch: char| !ch.is_alphanumeric() && ch != '_')
                    .unwrap_or(text.len());
                let ink = match &text[..len] {
                    "def" | "let" | "return" | "fn" | "async" | "await" | "import" | "use"
                    | "type" | "var" | "const" | "if" | "else" | "for" | "while" | "in"
                    | "match" | "class" | "struct" | "function" | "pub" | "mut" | "from"
                    | "true" | "false" | "null" | "int" | "void" => [0.71, 0.56, 0.85, 1.],
                    _ if c.is_ascii_digit() => [0.40, 0.75, 0.80, 1.],
                    _ => TEXT_GREY,
                };
                (len, ink)
            } else {
                (c.len_utf8(), DIM)
            };
        let part = &text[..len];
        if !part.trim().is_empty() {
            face.label(x, y, size, ink, false, part)
        }
        x += face.width(part, size, false);
        text = &text[len..]
    }
}
