//! Construction des schémas (MCD et MLD) en primitives géométriques, en coordonnées « monde ».
//! Les mêmes primitives servent à l'affichage écran et à l'export SVG.

use crate::mld::Mld;
use crate::model::*;
use crate::theme::Theme;
use eframe::egui::{pos2, vec2, Color32, Pos2, Rect, Vec2};
use std::collections::HashMap;

/// Mesure la largeur d'un texte pour une taille de police donnée.
pub type Measure<'a> = &'a dyn Fn(&str, f32) -> f32;

pub enum Prim {
    Rect { rect: Rect, radius: f32, fill: Color32, stroke: Color32, width: f32 },
    Line { a: Pos2, b: Pos2, color: Color32, width: f32, dashed: bool },
    Poly { pts: Vec<Pos2>, fill: Color32, stroke: Color32, width: f32 },
    Circle { c: Pos2, r: f32, fill: Color32, stroke: Color32, width: f32 },
    /// `pos` = coin haut-gauche du texte.
    Text { pos: Pos2, text: String, size: f32, color: Color32, underline: bool, width: f32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sel {
    Entity(u32),
    Assoc(u32),
    Link(u32, usize),
    /// Point de cassure : association, n° de lien, n° de point.
    Bend(u32, usize, usize),
    Inh(u32),
    Constraint(u32),
    Table(usize),
}

impl Sel {
    pub fn movable(self) -> bool {
        !matches!(self, Sel::Link(..))
    }
}

#[derive(Default)]
pub struct Scene {
    pub prims: Vec<Prim>,
    pub boxes: Vec<(Sel, Rect)>,
    /// Segments cliquables (objet, extrémités, n° de segment).
    pub segs: Vec<(Sel, Pos2, Pos2, usize)>,
}

/// Rapport hauteur de ligne / taille de police (approximation commune écran et SVG).
pub const TEXT_H: f32 = 1.2;

fn dist_seg(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() < 1e-6 { 0.0 } else { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) };
    (a + ab * t).distance(p)
}

/// Point où le segment p→q (p dans `r`) sort du rectangle.
fn clip(r: Rect, p: Pos2, q: Pos2) -> Pos2 {
    let d = q - p;
    let mut t = 1.0f32;
    if d.x > 0.0 {
        t = t.min((r.max.x - p.x) / d.x);
    } else if d.x < 0.0 {
        t = t.min((r.min.x - p.x) / d.x);
    }
    if d.y > 0.0 {
        t = t.min((r.max.y - p.y) / d.y);
    } else if d.y < 0.0 {
        t = t.min((r.min.y - p.y) / d.y);
    }
    p + d * t.max(0.0)
}

fn arrow(sc: &mut Scene, tip: Pos2, dir: Vec2, color: Color32) {
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    sc.prims.push(Prim::Poly {
        pts: vec![tip, tip - d * 10.0 + n * 4.5, tip - d * 10.0 - n * 4.5],
        fill: color,
        stroke: color,
        width: 1.0,
    });
}

impl Scene {
    pub fn hit(&self, p: Pos2, tol: f32) -> Option<Sel> {
        if let Some((s, _)) = self.boxes.iter().rev().find(|(_, r)| r.expand(2.0).contains(p)) {
            return Some(*s);
        }
        self.seg_at(p, tol).map(|(s, _)| s)
    }

    /// Segment le plus proche : objet et n° de segment.
    pub fn seg_at(&self, p: Pos2, tol: f32) -> Option<(Sel, usize)> {
        self.segs
            .iter()
            .map(|(s, a, b, k)| ((*s, *k), dist_seg(p, *a, *b)))
            .filter(|(_, d)| *d < tol)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(s, _)| s)
    }

    /// Objets dont la boîte touche le rectangle (sélection au lasso).
    pub fn select_in(&self, r: Rect) -> Vec<Sel> {
        self.boxes
            .iter()
            .filter(|(s, b)| !matches!(s, Sel::Bend(..)) && r.intersects(*b))
            .map(|(s, _)| *s)
            .collect()
    }

    pub fn rect_of(&self, s: Sel) -> Option<Rect> {
        self.boxes.iter().find(|(x, _)| *x == s).map(|(_, r)| *r)
    }

    pub fn bounds(&self) -> Rect {
        let mut b = Rect::NOTHING;
        for p in &self.prims {
            match p {
                Prim::Rect { rect, .. } => b = b.union(*rect),
                Prim::Line { a, b: e, .. } => b = b.union(Rect::from_two_pos(*a, *e)),
                Prim::Poly { pts, .. } => pts.iter().for_each(|q| b.extend_with(*q)),
                Prim::Circle { c, r, .. } => b = b.union(Rect::from_center_size(*c, Vec2::splat(r * 2.0))),
                Prim::Text { pos, size, width, .. } => {
                    b = b.union(Rect::from_min_size(*pos, vec2(*width, size * TEXT_H)))
                }
            }
        }
        b
    }

    fn text(&mut self, pos: Pos2, text: String, size: f32, color: Color32, underline: bool, m: Measure) {
        let width = m(&text, size);
        self.prims.push(Prim::Text { pos, text, size, color, underline, width });
    }
}

pub struct ViewOpts {
    pub show_attrs: bool,
    pub show_types: bool,
}

struct BoxLayout {
    rect: Rect,
    header_h: f32,
    lines: Vec<(String, bool)>,
}

fn layout(center: Pos2, title: &str, lines: Vec<(String, bool)>, th: &Theme, m: Measure) -> BoxLayout {
    let f = &th.formes;
    let fs = f.taille_police;
    let lh = fs * f.interligne;
    let mut w = m(title, fs * 1.05) + 2.0 * f.marge;
    for (t, _) in &lines {
        w = w.max(m(t, fs) + 2.0 * f.marge);
    }
    let w = w.max(f.largeur_min).round();
    let header_h = lh + f.marge * 0.6;
    let h = header_h + if lines.is_empty() { 0.0 } else { lines.len() as f32 * lh + f.marge * 0.8 };
    BoxLayout { rect: Rect::from_center_size(center, vec2(w, h.round())), header_h, lines }
}

struct BoxStyle {
    radius: f32,
    fill: Color32,
    header: Option<Color32>,
    border: Color32,
    width: f32,
    center_lines: bool,
}

fn draw_box(sc: &mut Scene, bl: &BoxLayout, title: &str, st: &BoxStyle, th: &Theme, m: Measure) {
    let f = &th.formes;
    let fs = f.taille_police;
    let lh = fs * f.interligne;
    let r = bl.rect;
    let none = Color32::TRANSPARENT;
    sc.prims.push(Prim::Rect { rect: r, radius: st.radius, fill: st.fill, stroke: none, width: 0.0 });
    if let Some(h) = st.header {
        let hr = Rect::from_min_size(r.min, vec2(r.width(), bl.header_h));
        sc.prims.push(Prim::Rect { rect: hr, radius: st.radius, fill: h, stroke: none, width: 0.0 });
        if !bl.lines.is_empty() {
            let low = Rect::from_min_max(pos2(r.min.x, hr.max.y - st.radius), hr.max);
            sc.prims.push(Prim::Rect { rect: low, radius: 0.0, fill: h, stroke: none, width: 0.0 });
        }
    }
    sc.prims.push(Prim::Rect { rect: r, radius: st.radius, fill: none, stroke: st.border, width: st.width });
    if !bl.lines.is_empty() {
        let y = r.min.y + bl.header_h;
        sc.prims.push(Prim::Line {
            a: pos2(r.min.x, y),
            b: pos2(r.max.x, y),
            color: st.border,
            width: st.width * 0.8,
            dashed: false,
        });
    }
    let tc = th.c().texte.0;
    let ts = fs * 1.05;
    let tw = m(title, ts);
    let ty = r.min.y + (bl.header_h - ts * TEXT_H) / 2.0;
    let title_c = readable(st.header.unwrap_or(st.fill), tc);
    sc.text(pos2(r.center().x - tw / 2.0, ty), title.to_string(), ts, title_c, false, m);
    // Sans en-tête (associations), les lignes sont sur le fond coloré.
    let tc = if st.header.is_none() { title_c } else { tc };
    let y0 = r.min.y + bl.header_h + f.marge * 0.4;
    for (i, (t, u)) in bl.lines.iter().enumerate() {
        let y = y0 + i as f32 * lh + (lh - fs * TEXT_H) / 2.0;
        let x = if st.center_lines { r.center().x - m(t, fs) / 2.0 } else { r.min.x + f.marge };
        sc.text(pos2(x, y), t.clone(), fs, tc, *u, m);
    }
}

/// Texte lisible sur `bg` : blanc sur fond foncé, sombre sur fond clair.
fn readable(bg: Color32, text: Color32) -> Color32 {
    let lum = |c: Color32| 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if lum(bg) < 150.0 {
        Color32::WHITE
    } else if lum(text) > 150.0 {
        Color32::from_rgb(29, 31, 35)
    } else {
        text
    }
}

fn rgb(c: Option<[u8; 3]>) -> Option<Color32> {
    c.map(|[r, g, b]| Color32::from_rgb(r, g, b))
}

fn attr_line(a: &Attribute, types: bool) -> (String, bool) {
    let mut s = a.name.clone();
    if types {
        s += &format!(" : {}", a.type_label());
    }
    if a.historized {
        s += " [H]";
    }
    (s, a.identifier)
}

fn p(v: [f32; 2]) -> Pos2 {
    pos2(v[0], v[1])
}

pub fn build_mcd(mcd: &Mcd, th: &Theme, v: &ViewOpts, sel: &[Sel], m: Measure) -> Scene {
    let k = th.c();
    let f = &th.formes;
    let w = f.epaisseur_trait;
    let fs = f.taille_police;
    let selc = k.selection.0;
    let mut sc = Scene::default();

    let lines = |attrs: &[Attribute]| -> Vec<(String, bool)> {
        if v.show_attrs {
            attrs.iter().map(|a| attr_line(a, v.show_types)).collect()
        } else {
            vec![]
        }
    };
    let title = |n: &str, h: bool| if h { format!("{n} [H]") } else { n.to_string() };
    let ent: HashMap<u32, BoxLayout> = mcd
        .entities
        .iter()
        .map(|e| (e.id, layout(p(e.pos), &title(&e.name, e.historized), lines(&e.attrs), th, m)))
        .collect();
    let asc: HashMap<u32, BoxLayout> = mcd
        .associations
        .iter()
        .map(|a| (a.id, layout(p(a.pos), &title(&a.name, a.historized), lines(&a.attrs), th, m)))
        .collect();

    // Liens (pattes) avec cardinalités ; poignées des points de cassure dessinées en dernier.
    let mut handles: Vec<(Sel, Pos2)> = vec![];
    for a in &mcd.associations {
        let ar = asc[&a.id].rect;
        let mut count: HashMap<u32, usize> = HashMap::new();
        for l in &a.links {
            *count.entry(l.entity).or_default() += 1;
        }
        let mut seen: HashMap<u32, usize> = HashMap::new();
        for (i, l) in a.links.iter().enumerate() {
            let Some(er) = ent.get(&l.entity).map(|b| b.rect) else { continue };
            let n = count[&l.entity];
            let j = seen.entry(l.entity).or_default();
            let idx = *j;
            *j += 1;
            let mut dir = (er.center() - ar.center()).normalized();
            if !dir.x.is_finite() || dir.length() < 0.5 {
                dir = vec2(0.0, -1.0);
            }
            let perp = vec2(-dir.y, dir.x);
            let rank = idx as f32 - (n as f32 - 1.0) / 2.0;
            let off = if l.bends.is_empty() { perp * (rank * 44.0) } else { Vec2::ZERO };
            // Plusieurs pattes vers la même entité : étiquettes vers l'extérieur.
            let side = if rank < 0.0 { -1.0 } else { 1.0 };
            let mut pts = vec![ar.center() + off];
            pts.extend(l.bends.iter().map(|b| p(*b)));
            pts.push(er.center() + off);
            let n = pts.len();
            pts[0] = clip(ar, pts[0], pts[1]);
            pts[n - 1] = clip(er, pts[n - 1], pts[n - 2]);
            let (p1, p2) = (pts[n - 2], pts[n - 1]);
            let d = (p2 - p1).normalized();
            let perp = if d.x.is_finite() && !l.bends.is_empty() { vec2(-d.y, d.x) } else { perp };
            let on = sel.contains(&Sel::Link(a.id, i)) || sel.contains(&Sel::Assoc(a.id));
            let color = if on { selc } else { k.lien.0 };
            for s in 0..n - 1 {
                let (x, y) = (pts[s], pts[s + 1]);
                sc.prims.push(Prim::Line { a: x, b: y, color, width: if on { w * 2.0 } else { w }, dashed: false });
                sc.segs.push((Sel::Link(a.id, i), x, y, s));
            }
            if on || sel.iter().any(|s| matches!(s, Sel::Bend(x, y, _) if *x == a.id && *y == i)) {
                for (b, q) in l.bends.iter().enumerate() {
                    handles.push((Sel::Bend(a.id, i, b), p(*q)));
                }
            }
            let mut lab = l.card.label();
            if l.relative {
                lab = format!("({lab})");
            }
            match l.stability {
                Stability::Verrouillee => lab += " [V]",
                Stability::Definitive => lab += " [D]",
                Stability::Aucune => {}
            }
            if !l.role.is_empty() {
                lab += &format!("  {}", l.role);
            }
            let cs = fs * 0.95;
            let tw = m(&lab, cs);
            let back = (p1 - p2).normalized();
            let along = if back.x.is_finite() { back } else { vec2(0.0, 1.0) };
            let c = p2 + along * (12.0 + tw / 2.0 * along.x.abs()) + perp * side * (8.0 + tw / 2.0 * along.y.abs());
            sc.text(pos2(c.x - tw / 2.0, c.y - cs * TEXT_H / 2.0), lab, cs, k.cardinalite.0, l.relative, m);
        }
    }

    // Héritages.
    for h in &mcd.inheritances {
        let node = p(h.pos);
        let on = sel.contains(&Sel::Inh(h.id));
        let col = if on { selc } else { k.heritage.0 };
        let top = node + vec2(0.0, -10.0);
        let bottom = node + vec2(0.0, 9.0);
        if let Some(pr) = ent.get(&h.parent).map(|b| b.rect) {
            let tip = clip(pr, pr.center(), top);
            sc.prims.push(Prim::Line { a: top, b: tip, color: col, width: w, dashed: false });
            arrow(&mut sc, tip, tip - top, col);
        }
        for c in &h.children {
            if let Some(cr) = ent.get(c).map(|b| b.rect) {
                let s = clip(cr, cr.center(), bottom);
                sc.prims.push(Prim::Line { a: s, b: bottom, color: col, width: w, dashed: false });
            }
        }
        sc.prims.push(Prim::Poly {
            pts: vec![top, node + vec2(-12.0, 9.0), node + vec2(12.0, 9.0)],
            fill: k.entite_fond.0,
            stroke: col,
            width: if on { w * 2.0 } else { w },
        });
        let lab = h.kind.label();
        if !lab.is_empty() {
            sc.text(node + vec2(15.0, -fs * 0.6), lab.to_string(), fs * 0.9, col, false, m);
        }
        sc.boxes.push((Sel::Inh(h.id), Rect::from_center_size(node, vec2(28.0, 24.0))));
    }

    // Contraintes entre associations.
    for c in &mcd.constraints {
        let node = p(c.pos);
        let on = sel.contains(&Sel::Constraint(c.id));
        let col = if on { selc } else { k.contrainte.0 };
        for t in &c.targets {
            if let Some(ar) = asc.get(t).map(|b| b.rect) {
                let e = clip(ar, ar.center(), node);
                sc.prims.push(Prim::Line { a: node, b: e, color: col, width: w, dashed: true });
            }
        }
        sc.prims.push(Prim::Circle { c: node, r: 14.0, fill: k.entite_fond.0, stroke: col, width: if on { w * 2.0 } else { w } });
        let lab = c.kind.label();
        let tw = m(lab, fs * 0.9);
        sc.text(node - vec2(tw / 2.0, fs * 0.9 * TEXT_H / 2.0), lab.into(), fs * 0.9, col, false, m);
        sc.boxes.push((Sel::Constraint(c.id), Rect::from_center_size(node, vec2(30.0, 30.0))));
    }

    // Boîtes : associations puis entités (dessus).
    for a in &mcd.associations {
        let on = sel.iter().any(|s| matches!(s, Sel::Assoc(id) | Sel::Link(id, _) | Sel::Bend(id, ..) if *id == a.id));
        let st = BoxStyle {
            radius: f.arrondi_association,
            fill: rgb(a.color).unwrap_or(k.association_fond.0),
            header: None,
            border: if on { selc } else { k.association_bord.0 },
            width: if on { w * 2.0 } else { w },
            center_lines: true,
        };
        let bl = &asc[&a.id];
        draw_box(&mut sc, bl, &title(&a.name, a.historized), &st, th, m);
        sc.boxes.push((Sel::Assoc(a.id), bl.rect));
    }
    for e in &mcd.entities {
        let on = sel.contains(&Sel::Entity(e.id));
        let st = BoxStyle {
            radius: f.arrondi_entite,
            fill: k.entite_fond.0,
            header: Some(rgb(e.color).unwrap_or(k.entite_entete.0)),
            border: if on { selc } else { k.entite_bord.0 },
            width: if on { w * 2.0 } else { w },
            center_lines: false,
        };
        let bl = &ent[&e.id];
        draw_box(&mut sc, bl, &title(&e.name, e.historized), &st, th, m);
        sc.boxes.push((Sel::Entity(e.id), bl.rect));
    }
    for (s, q) in handles {
        let r = Rect::from_center_size(q, Vec2::splat(8.0));
        let fill = if sel.contains(&s) { selc } else { k.entite_fond.0 };
        sc.prims.push(Prim::Rect { rect: r, radius: 1.0, fill, stroke: selc, width: 1.2 });
        sc.boxes.push((s, r.expand(3.0)));
    }
    sc
}

pub fn build_mld(mld: &Mld, th: &Theme, sel: Option<Sel>, m: Measure) -> Scene {
    let k = th.c();
    let w = th.formes.epaisseur_trait;
    let mut sc = Scene::default();
    let boxes: Vec<BoxLayout> = mld
        .tables
        .iter()
        .map(|t| {
            let lines = t
                .columns
                .iter()
                .map(|c| {
                    let fk = if t.is_fk(&c.name) { "#" } else { "" };
                    (format!("{fk}{} : {}", c.name, c.type_label()), t.pk.contains(&c.name))
                })
                .collect();
            layout(p(t.pos), &t.name, lines, th, m)
        })
        .collect();
    let idx: HashMap<&str, usize> = mld.tables.iter().enumerate().map(|(i, t)| (t.name.as_str(), i)).collect();

    for (i, t) in mld.tables.iter().enumerate() {
        let r = boxes[i].rect;
        let mut seen: HashMap<usize, usize> = HashMap::new();
        for fk in &t.fks {
            let Some(&j) = idx.get(fk.ref_table.as_str()) else { continue };
            let col = k.lien.0;
            if i == j {
                let (x, y) = (r.max.x, r.center().y);
                let pts = [pos2(x, y - 12.0), pos2(x + 24.0, y - 12.0), pos2(x + 24.0, y + 12.0), pos2(x, y + 12.0)];
                for s in pts.windows(2) {
                    sc.prims.push(Prim::Line { a: s[0], b: s[1], color: col, width: w, dashed: false });
                }
                arrow(&mut sc, pts[3], vec2(-1.0, 0.0), col);
                continue;
            }
            let n = seen.entry(j).or_default();
            let rr = boxes[j].rect;
            let d = (rr.center() - r.center()).normalized();
            let off = vec2(-d.y, d.x) * (*n as f32 * 14.0);
            *n += 1;
            let a = clip(r, r.center() + off, rr.center() + off);
            let b = clip(rr, rr.center() + off, r.center() + off);
            sc.prims.push(Prim::Line { a, b, color: col, width: w, dashed: false });
            arrow(&mut sc, b, b - a, col);
        }
    }
    for (i, t) in mld.tables.iter().enumerate() {
        let on = sel == Some(Sel::Table(i));
        let st = BoxStyle {
            radius: th.formes.arrondi_table,
            fill: k.table_fond.0,
            header: Some(k.table_entete.0),
            border: if on { k.selection.0 } else { k.table_bord.0 },
            width: if on { w * 2.0 } else { w },
            center_lines: false,
        };
        draw_box(&mut sc, &boxes[i], &t.name, &st, th, m);
        sc.boxes.push((Sel::Table(i), boxes[i].rect));
    }
    sc
}
