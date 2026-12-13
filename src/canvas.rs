//! Affichage d'une scène dans egui (zoom, déplacement) et export SVG.

use crate::scene::{Prim, Scene, TEXT_H};
use crate::theme::Theme;
use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Shape, Stroke, Ui, Vec2};

#[derive(Clone, Copy)]
pub struct View {
    pub pan: Vec2,
    pub zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        View { pan: vec2(150.0, 120.0), zoom: 1.0 }
    }
}

impl View {
    pub fn to_screen(&self, origin: Pos2, p: Pos2) -> Pos2 {
        origin + self.pan + p.to_vec2() * self.zoom
    }
    pub fn to_world(&self, origin: Pos2, s: Pos2) -> Pos2 {
        ((s - origin - self.pan) / self.zoom).to_pos2()
    }
    /// Cadre `bounds` (monde) dans `rect` (écran).
    pub fn fit(&mut self, rect: Rect, bounds: Rect) {
        if !bounds.is_positive() {
            *self = View::default();
            return;
        }
        self.zoom = ((rect.width() - 60.0) / bounds.width()).min((rect.height() - 60.0) / bounds.height()).clamp(0.2, 1.5);
        self.pan = rect.size() / 2.0 - bounds.center().to_vec2() * self.zoom;
    }
    /// Molette = défilement, Ctrl+molette = zoom, glisser clic milieu/droit = déplacement.
    pub fn navigate(&mut self, ui: &Ui, resp: &Response) {
        let origin = resp.rect.min;
        if resp.hovered() {
            let (zd, sd, hp) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos()));
            if zd != 1.0 {
                if let Some(hp) = hp {
                    let before = self.to_world(origin, hp);
                    self.zoom = (self.zoom * zd).clamp(0.2, 4.0);
                    self.pan += hp - self.to_screen(origin, before);
                }
            } else if sd != Vec2::ZERO {
                self.pan += sd;
            }
        }
        if resp.dragged_by(eframe::egui::PointerButton::Middle) || resp.dragged_by(eframe::egui::PointerButton::Secondary) {
            self.pan += resp.drag_delta();
        }
    }
}

pub fn paint(painter: &Painter, rect: Rect, view: &View, scene: &Scene, th: &Theme, skin: &crate::skin::Loaded) {
    painter.rect_filled(rect, 0.0, th.c().fond.0);
    if let Some(t) = &skin.fond {
        crate::skin::draw_image(painter, rect, t, &th.skin.fond_ajustement, th.skin.fond_opacite);
    }
    let z = view.zoom;
    if th.formes.afficher_grille {
        let step = th.formes.pas_grille * z;
        if step > 6.0 {
            let o = rect.min + view.pan;
            let stroke = Stroke::new(1.0_f32, th.c().grille.0);
            let mut x = rect.min.x + (o.x - rect.min.x).rem_euclid(step);
            while x < rect.max.x {
                painter.line_segment([pos2(x, rect.min.y), pos2(x, rect.max.y)], stroke);
                x += step;
            }
            let mut y = rect.min.y + (o.y - rect.min.y).rem_euclid(step);
            while y < rect.max.y {
                painter.line_segment([pos2(rect.min.x, y), pos2(rect.max.x, y)], stroke);
                y += step;
            }
        }
    }
    // Sticker derrière le schéma mais devant la grille.
    if !th.skin.sticker_devant {
        crate::skin::draw_sticker(painter, rect, &th.skin, skin);
    }
    let tr = |p: Pos2| view.to_screen(rect.min, p);
    for p in &scene.prims {
        match p {
            Prim::Rect { rect: r, radius, fill, stroke, width } => {
                let sr = Rect::from_min_max(tr(r.min), tr(r.max));
                painter.rect(sr, radius * z, *fill, Stroke::new(width * z, *stroke));
            }
            Prim::Line { a, b, color, width, dashed } => {
                let s = Stroke::new(width * z, *color);
                if *dashed {
                    painter.extend(Shape::dashed_line(&[tr(*a), tr(*b)], s, 6.0 * z, 4.0 * z));
                } else {
                    painter.line_segment([tr(*a), tr(*b)], s);
                }
            }
            Prim::Poly { pts, fill, stroke, width } => {
                painter.add(Shape::convex_polygon(pts.iter().map(|q| tr(*q)).collect(), *fill, Stroke::new(width * z, *stroke)));
            }
            Prim::Circle { c, r, fill, stroke, width } => {
                painter.circle(tr(*c), r * z, *fill, Stroke::new(width * z, *stroke));
            }
            Prim::Text { pos, text, size, color, underline, .. } => {
                let fs = ((size * z) * 2.0).round() / 2.0;
                if fs < 3.0 {
                    continue;
                }
                let r = painter.text(tr(*pos), Align2::LEFT_TOP, text, FontId::proportional(fs), *color);
                if *underline {
                    let y = tr(pos2(pos.x, pos.y + size * (TEXT_H - 0.05))).y;
                    painter.line_segment([pos2(r.min.x, y), pos2(r.max.x, y)], Stroke::new(z.max(0.6), *color));
                }
            }
        }
    }
    if th.skin.sticker_devant {
        crate::skin::draw_sticker(painter, rect, &th.skin, skin);
    }
}

/// Rasterise le SVG (polices système) à l'échelle `scale` et l'enregistre en PNG.
pub fn svg_to_png(svg: &str, scale: f32, path: &std::path::Path) -> Result<(), String> {
    use resvg::{tiny_skia, usvg};
    let mut opt = usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    let size = tree.size().to_int_size().scale_by(scale).ok_or("image trop grande")?;
    let mut pix = tiny_skia::Pixmap::new(size.width(), size.height()).ok_or("image trop grande")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    pix.save_png(path).map_err(|e| e.to_string())
}

fn hex(c: Color32) -> String {
    if c.a() == 0 {
        return "none".into();
    }
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn opacity(c: Color32) -> String {
    if c.a() == 255 || c.a() == 0 {
        String::new()
    } else {
        format!(" opacity=\"{:.3}\"", c.a() as f32 / 255.0)
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn to_svg(scene: &Scene, bg: Color32) -> String {
    let b = scene.bounds().expand(24.0);
    let (x, y, w, h) = (b.min.x, b.min.y, b.width(), b.height());
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"{x:.1} {y:.1} {w:.1} {h:.1}\" font-family=\"Segoe UI, Helvetica, Arial, sans-serif\">\n<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{w:.1}\" height=\"{h:.1}\" fill=\"{}\"/>\n",
        hex(bg)
    );
    for p in &scene.prims {
        s += &match p {
            Prim::Rect { rect: r, radius, fill, stroke, width } => format!(
                "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{radius:.1}\" fill=\"{}\"{} stroke=\"{}\" stroke-width=\"{width:.2}\"/>\n",
                r.min.x, r.min.y, r.width(), r.height(), hex(*fill), opacity(*fill), hex(*stroke)
            ),
            Prim::Line { a, b, color, width, dashed } => format!(
                "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{}\" stroke-width=\"{width:.2}\"{}/>\n",
                a.x, a.y, b.x, b.y, hex(*color), if *dashed { " stroke-dasharray=\"6 4\"" } else { "" }
            ),
            Prim::Poly { pts, fill, stroke, width } => format!(
                "<polygon points=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{width:.2}\"/>\n",
                pts.iter().map(|q| format!("{:.1},{:.1}", q.x, q.y)).collect::<Vec<_>>().join(" "),
                hex(*fill),
                hex(*stroke)
            ),
            Prim::Circle { c, r, fill, stroke, width } => format!(
                "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r:.1}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{width:.2}\"/>\n",
                c.x, c.y, hex(*fill), hex(*stroke)
            ),
            Prim::Text { pos, text, size, color, underline, width } => format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" font-size=\"{size:.1}\" fill=\"{}\" textLength=\"{width:.1}\" lengthAdjust=\"spacingAndGlyphs\"{}>{}</text>\n",
                pos.x,
                pos.y + size * 0.95,
                hex(*color),
                if *underline { " text-decoration=\"underline\"" } else { "" },
                esc(text)
            ),
        };
    }
    s += "</svg>\n";
    s
}
