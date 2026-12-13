//! Panneau de droite : propriétés de l'objet sélectionné.

use crate::app::App;
use crate::model::*;
use crate::scene::Sel;
use eframe::egui::{self, ComboBox, DragValue, TextEdit, Ui};

fn row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.add_sized([90.0, 20.0], egui::Label::new(label));
        add(ui);
    });
}

/// Saisie libre d'une cardinalité (ex. 2,5) : min, max, ou « n » pour plusieurs.
pub(crate) fn card_custom(ui: &mut Ui, card: &mut Card) {
    ui.spacing_mut().item_spacing.x = 2.0;
    ui.add(egui::DragValue::new(&mut card.min).range(0..=999)).on_hover_text("Minimum (glisser ou double-clic pour saisir)");
    ui.label(",");
    let mut many = card.max.is_none();
    if let Some(max) = &mut card.max {
        ui.add(egui::DragValue::new(max).range(card.min.max(1)..=999)).on_hover_text("Maximum");
    }
    if ui.toggle_value(&mut many, "n").on_hover_text("Maximum illimité (n)").changed() {
        card.max = if many { None } else { Some(card.min.max(1)) };
    }
    if let Some(m) = card.max {
        card.max = Some(m.max(card.min).max(1));
    }
}

/// Teintes franches proposées d'office (le texte passe en blanc sur les plus foncées).
const SUGGESTIONS: [[u8; 3]; 8] = [
    [59, 130, 246],  // bleu
    [34, 197, 94],   // vert
    [250, 204, 21],  // jaune
    [249, 115, 22],  // orange
    [239, 68, 68],   // rouge
    [168, 85, 247],  // violet
    [20, 184, 166],  // turquoise
    [100, 116, 139], // ardoise
];

fn swatch(ui: &mut Ui, c: [u8; 3], on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    let v = ui.visuals();
    let stroke = if on {
        egui::Stroke::new(2.0_f32, v.selection.stroke.color)
    } else {
        egui::Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color)
    };
    ui.painter().rect(r, 3.0, egui::Color32::from_rgb(c[0], c[1], c[2]), stroke);
    resp.on_hover_text(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
}

/// Choix de couleur : sélecteur libre, « par défaut », couleurs déjà utilisées dans le modèle
/// et suggestions. Renvoie `Some(nouvelle valeur)` si l'utilisateur a changé la couleur.
fn color_picker(ui: &mut Ui, cur: Option<[u8; 3]>, used: &[[u8; 3]]) -> Option<Option<[u8; 3]>> {
    let mut out = None;
    row(ui, "Couleur", |ui| {
        let mut c = cur.unwrap_or([255, 255, 255]);
        if ui.color_edit_button_srgb(&mut c).changed() {
            out = Some(Some(c));
        }
        if ui.add_enabled(cur.is_some(), egui::Button::new("Par défaut")).clicked() {
            out = Some(None);
        }
    });
    let mut line = |ui: &mut Ui, label: &str, colors: &[[u8; 3]]| {
        if colors.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([90.0, 20.0], egui::Label::new(label));
            for c in colors {
                if swatch(ui, *c, cur == Some(*c)).clicked() {
                    out = Some(Some(*c));
                }
            }
        });
    };
    line(ui, "Déjà utilisées", used);
    line(ui, "Suggestions", &SUGGESTIONS);
    out
}

fn attrs_editor(ui: &mut Ui, attrs: &mut Vec<Attribute>, open: &mut Option<usize>, expert: bool) {
    let mut del = None;
    let mut swap = None;
    let n = attrs.len();
    if n > 0 {
        egui::Grid::new("attributs").num_columns(6).spacing([6.0, 4.0]).show(ui, |ui| {
            for h in ["Nom", "Type", "Taille", "Clé primaire", "", ""] {
                ui.label(egui::RichText::new(h).small().weak());
            }
            ui.end_row();
            for (i, a) in attrs.iter_mut().enumerate() {
                ui.add_sized([110.0, 20.0], TextEdit::singleline(&mut a.name));
                ComboBox::from_id_salt(("type", i)).width(92.0).selected_text(&a.typ).show_ui(ui, |ui| {
                    for t in TYPES {
                        ui.selectable_value(&mut a.typ, t.to_string(), *t);
                    }
                });
                ui.add_sized([38.0, 20.0], TextEdit::singleline(&mut a.size));
                let txt = if a.identifier { "🔑 Clé" } else { "Non" };
                ui.toggle_value(&mut a.identifier, txt)
                    .on_hover_text("Cliquer pour faire de cet attribut (une partie de) la clé primaire");
                let more = *open == Some(i);
                if ui.selectable_label(more, "⚙").on_hover_text("Plus d'options").clicked() {
                    *open = if more { None } else { Some(i) };
                }
                if ui.small_button("🗑").on_hover_text("Supprimer l'attribut").clicked() {
                    del = Some(i);
                }
                ui.end_row();
            }
        });
    }
    if let Some(i) = (*open).filter(|&i| i < n) {
        let a = &mut attrs[i];
        ui.push_id(("options", i), |ui| {
            {
                ui.label(egui::RichText::new(format!("Options de « {} »", a.name)).strong());
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut a.not_null, "Obligatoire");
                        // Options avancées : visibles en mode expert, ou si déjà utilisées.
                        if expert || a.unique {
                            ui.checkbox(&mut a.unique, "Unique");
                        }
                        if expert || a.auto_increment {
                            ui.checkbox(&mut a.auto_increment, "Auto-incrément");
                        }
                        if expert || a.unsigned {
                            ui.checkbox(&mut a.unsigned, "Non signé");
                        }
                        if expert || a.historized {
                            ui.checkbox(&mut a.historized, "Historisé [H]");
                        }
                    });
                    if expert || !a.default.is_empty() {
                        row(ui, "Défaut", |ui| {
                            ui.add(TextEdit::singleline(&mut a.default).desired_width(150.0));
                        });
                    }
                    row(ui, "Commentaire", |ui| {
                        ui.add(TextEdit::singleline(&mut a.comment).desired_width(150.0));
                    });
                    ui.horizontal(|ui| {
                        if ui.add_enabled(i > 0, egui::Button::new("⏶ Monter")).clicked() {
                            swap = Some((i, i - 1));
                        }
                        if ui.add_enabled(i + 1 < n, egui::Button::new("⏷ Descendre")).clicked() {
                            swap = Some((i, i + 1));
                        }
                    });
                });
            }
        });
    }
    if let Some(i) = del {
        attrs.remove(i);
        *open = None;
    }
    if let Some((a, b)) = swap {
        attrs.swap(a, b);
        *open = Some(b);
    }
    if ui.button("+ Ajouter un attribut").clicked() {
        attrs.push(Attribute { name: format!("attribut{}", attrs.len() + 1), ..Default::default() });
        *open = None;
    }
}

impl App {
    pub(crate) fn inspector(&mut self, ui: &mut Ui) {
        if self.sel.len() > 1 {
            return self.insp_multi(ui);
        }
        match self.single() {
            Some(Sel::Entity(id)) => self.insp_entity(ui, id),
            Some(Sel::Assoc(id)) | Some(Sel::Link(id, _)) | Some(Sel::Bend(id, ..)) => self.insp_assoc(ui, id),
            Some(Sel::Inh(id)) => self.insp_inh(ui, id),
            Some(Sel::Constraint(id)) => self.insp_constraint(ui, id),
            _ => self.insp_model(ui),
        }
    }

    /// Couleurs personnalisées présentes dans le modèle (sans doublon).
    fn used_colors(&self) -> Vec<[u8; 3]> {
        let mut v: Vec<[u8; 3]> = vec![];
        let all = self.mcd.entities.iter().map(|e| e.color).chain(self.mcd.associations.iter().map(|a| a.color));
        for c in all.flatten() {
            if !v.contains(&c) {
                v.push(c);
            }
        }
        v
    }

    fn insp_multi(&mut self, ui: &mut Ui) {
        let ids: Vec<Sel> = self.sel.clone();
        let colored = |s: &Sel| matches!(s, Sel::Entity(_) | Sel::Assoc(_));
        let n_col = ids.iter().filter(|s| colored(s)).count();
        ui.heading(format!("{} éléments sélectionnés", ids.len()));
        ui.weak("Ctrl+clic pour ajouter ou retirer un élément.");
        ui.separator();
        if n_col > 0 {
            ui.strong(format!("Couleur des {n_col} entité(s)/association(s)"));
            let cur = ids.iter().find_map(|s| match s {
                Sel::Entity(id) => self.mcd.entity(*id).map(|e| e.color),
                Sel::Assoc(id) => self.mcd.assoc(*id).map(|a| a.color),
                _ => None,
            });
            let used = self.used_colors();
            if let Some(c) = color_picker(ui, cur.flatten(), &used) {
                for s in &ids {
                    match s {
                        Sel::Entity(id) => {
                            if let Some(e) = self.mcd.entity_mut(*id) {
                                e.color = c
                            }
                        }
                        Sel::Assoc(id) => {
                            if let Some(a) = self.mcd.assoc_mut(*id) {
                                a.color = c
                            }
                        }
                        _ => {}
                    }
                }
            }
            ui.separator();
        }
        if ui.button("🗑 Supprimer la sélection").clicked() {
            self.delete_selection();
        }
    }

    fn insp_model(&mut self, ui: &mut Ui) {
        ui.heading("Modèle");
        row(ui, "Nom", |ui| {
            ui.text_edit_singleline(&mut self.mcd.name);
        });
        ui.weak(format!(
            "{} entité(s), {} association(s), {} héritage(s), {} contrainte(s)",
            self.mcd.entities.len(),
            self.mcd.associations.len(),
            self.mcd.inheritances.len(),
            self.mcd.constraints.len()
        ));
        ui.separator();
        ui.checkbox(&mut self.vopts.show_attrs, "Afficher les attributs");
        ui.checkbox(&mut self.vopts.show_types, "Afficher les types");
        ui.separator();
        ui.weak("Cliquez sur un objet pour le modifier.\nOutil « Lien » : entité puis association,\nou deux entités pour créer l'association entre elles.");
        if !self.expert() {
            ui.separator();
            ui.weak("Mode débutant : seules les options essentielles sont affichées.\nBasculez sur « Expert » (en haut à droite) pour l'historisation,\nla conversion MLD, les contraintes, les déclencheurs SQL…");
        }
    }

    fn insp_entity(&mut self, ui: &mut Ui, id: u32) {
        let expert = self.expert();
        let used = self.used_colors();
        let open = &mut self.attr_open;
        let Some(e) = self.mcd.entities.iter_mut().find(|e| e.id == id) else { return };
        ui.heading("Entité");
        let old = e.name.clone();
        row(ui, "Nom", |ui| {
            ui.text_edit_singleline(&mut e.name);
        });
        sync_id(&old, &e.name, &mut e.attrs);
        if expert || e.historized {
            ui.checkbox(&mut e.historized, "Entité historisée [H]");
        }
        if let Some(c) = color_picker(ui, e.color, &used) {
            e.color = c;
        }
        row(ui, "Commentaire", |ui| {
            ui.add(TextEdit::multiline(&mut e.comment).desired_rows(2));
        });
        ui.separator();
        ui.strong("Attributs");
        attrs_editor(ui, &mut e.attrs, open, expert);
    }

    fn insp_assoc(&mut self, ui: &mut Ui, id: u32) {
        let ents: Vec<(u32, String)> = self.mcd.entities.iter().map(|e| (e.id, e.name.clone())).collect();
        let name_of = |id: u32| ents.iter().find(|e| e.0 == id).map_or("?".to_string(), |e| e.1.clone());
        let sel = self.single();
        let expert = self.expert();
        let used = self.used_colors();
        let open = &mut self.attr_open;
        let Some(a) = self.mcd.associations.iter_mut().find(|a| a.id == id) else { return };
        ui.heading("Association");
        row(ui, "Nom", |ui| {
            ui.text_edit_singleline(&mut a.name);
        });
        if expert || a.historized {
            ui.checkbox(&mut a.historized, "Association historisée [H]");
        }
        if let Some(c) = color_picker(ui, a.color, &used) {
            a.color = c;
        }
        row(ui, "Commentaire", |ui| {
            ui.add(TextEdit::multiline(&mut a.comment).desired_rows(2));
        });
        ui.separator();
        ui.strong("Attributs portés");
        attrs_editor(ui, &mut a.attrs, open, expert);

        ui.separator();
        ui.strong("Liens");
        let mut del = None;
        for (i, l) in a.links.iter_mut().enumerate() {
            ui.push_id(("lien", i), |ui| {
                let mut frame = egui::Frame::group(ui.style());
                if matches!(sel, Some(Sel::Link(x, j)) | Some(Sel::Bend(x, j, _)) if x == id && j == i) {
                    frame = frame.stroke(egui::Stroke::new(1.5_f32, ui.visuals().selection.stroke.color));
                }
                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ComboBox::from_id_salt("ent").width(120.0).selected_text(name_of(l.entity)).show_ui(ui, |ui| {
                            for (eid, n) in &ents {
                                ui.selectable_value(&mut l.entity, *eid, n);
                            }
                        });
                        ComboBox::from_id_salt("card").width(50.0).selected_text(l.card.label()).show_ui(ui, |ui| {
                            for c in Card::PRESETS {
                                ui.selectable_value(&mut l.card, c, c.label());
                            }
                        });
                        if ui.small_button("🗑").on_hover_text("Supprimer le lien").clicked() {
                            del = Some(i);
                        }
                    });
                    let custom = !Card::PRESETS.contains(&l.card);
                    if expert || custom {
                    ui.horizontal(|ui| {
                        ui.label("Min");
                        ui.add(DragValue::new(&mut l.card.min).range(0..=999));
                        ui.label("Max");
                        let mut many = l.card.max.is_none();
                        if ui.checkbox(&mut many, "n").changed() {
                            l.card.max = if many { None } else { Some(1) };
                        }
                        if let Some(mx) = &mut l.card.max {
                            ui.add(DragValue::new(mx).range(1..=999));
                        }
                    });
                    }
                    ui.horizontal(|ui| {
                        ui.label("Rôle");
                        ui.add(TextEdit::singleline(&mut l.role).desired_width(90.0))
                            .on_hover_text("Utile quand l'association relie deux fois la même entité (ex. chef / encadré)");
                        if expert || l.stability != Stability::default() {
                            ui.label("Stabilité");
                            ComboBox::from_id_salt("stab").width(90.0).selected_text(l.stability.label()).show_ui(ui, |ui| {
                                for s in Stability::ALL {
                                    ui.selectable_value(&mut l.stability, s, s.label());
                                }
                            });
                        }
                    });
                    if l.card.is_many() {
                        l.relative = false;
                    }
                    if expert || l.relative {
                        ui.add_enabled(!l.card.is_many(), egui::Checkbox::new(&mut l.relative, "Identification relative"))
                            .on_hover_text("L'entité est identifiée par l'autre entité de l'association (lien 1,1)");
                    }
                    if expert || !l.bends.is_empty() {
                        ui.horizontal(|ui| {
                            ui.weak(format!("Points de cassure : {}", l.bends.len()));
                            if ui.add_enabled(!l.bends.is_empty(), egui::Button::new("Redresser").small()).clicked() {
                                l.bends.clear();
                            }
                        });
                    }
                });
            });
        }
        if let Some(i) = del {
            a.links.remove(i);
            a.conversion = Conversion::Auto;
        }
        if ui.add_enabled(!ents.is_empty(), egui::Button::new("+ Ajouter un lien")).clicked() {
            a.links.push(Link { entity: ents[0].0, ..Default::default() });
        }

        if !expert && a.conversion == Conversion::Auto {
            return;
        }
        ui.separator();
        ui.strong("Conversion en MLD");
        let label = |c: Conversion, links: &[Link]| match c {
            Conversion::Auto => "Automatique".to_string(),
            Conversion::Table => "Toujours une table".to_string(),
            Conversion::FkIn(i) => {
                format!("Clé étrangère dans {}", links.get(i).map_or("?".to_string(), |l| name_of(l.entity)))
            }
        };
        let mut options = vec![Conversion::Auto, Conversion::Table];
        if a.links.len() == 2 {
            options.extend((0..2).filter(|&i| !a.links[i].card.is_many()).map(Conversion::FkIn));
        }
        let current = label(a.conversion, &a.links);
        let mut conv = a.conversion;
        ComboBox::from_id_salt("conv").width(240.0).selected_text(current).show_ui(ui, |ui| {
            for o in options {
                ui.selectable_value(&mut conv, o, label(o, &a.links));
            }
        });
        a.conversion = conv;
        ui.weak("Automatique : table si plusieurs « n » (ou plus de deux liens),\nsinon clé étrangère côté 1,1 / 0,1.");
    }

    fn insp_inh(&mut self, ui: &mut Ui, id: u32) {
        let ents: Vec<(u32, String)> = self.mcd.entities.iter().map(|e| (e.id, e.name.clone())).collect();
        let name_of = |id: u32| ents.iter().find(|e| e.0 == id).map_or("?".to_string(), |e| e.1.clone());
        let expert = self.expert();
        let Some(h) = self.mcd.inheritances.iter_mut().find(|h| h.id == id) else { return };
        ui.heading("Héritage");
        row(ui, "Mère", |ui| {
            ComboBox::from_id_salt("mere").width(160.0).selected_text(name_of(h.parent)).show_ui(ui, |ui| {
                for (eid, n) in &ents {
                    ui.selectable_value(&mut h.parent, *eid, n);
                }
            });
        });
        if expert || h.kind != InhKind::default() {
        row(ui, "Contrainte", |ui| {
            ComboBox::from_id_salt("kind").width(160.0).selected_text(h.kind.long()).show_ui(ui, |ui| {
                for k in InhKind::ALL {
                    ui.selectable_value(&mut h.kind, k, k.long());
                }
            });
        });
        }
        if expert || h.strategy != InhStrategy::default() {
        row(ui, "Conversion", |ui| {
            ComboBox::from_id_salt("strat").width(200.0).selected_text(h.strategy.label()).show_ui(ui, |ui| {
                for s in InhStrategy::ALL {
                    ui.selectable_value(&mut h.strategy, s, s.label());
                }
            });
        });
        }
        ui.separator();
        ui.strong("Entités filles");
        let mut del = None;
        for (i, c) in h.children.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(name_of(*c));
                if ui.small_button("🗑").clicked() {
                    del = Some(i);
                }
            });
        }
        if let Some(i) = del {
            h.children.remove(i);
        }
        let mut add = None;
        ComboBox::from_id_salt("ajout").selected_text("Ajouter une fille…").show_ui(ui, |ui| {
            for (eid, n) in ents.iter().filter(|(e, _)| *e != h.parent && !h.children.contains(e)) {
                if ui.selectable_label(false, n).clicked() {
                    add = Some(*eid);
                }
            }
        });
        if let Some(e) = add {
            h.children.push(e);
        }
        if h.children.is_empty() {
            ui.colored_label(egui::Color32::from_rgb(180, 100, 0), "Un héritage sans fille est ignoré.");
        }
    }

    fn insp_constraint(&mut self, ui: &mut Ui, id: u32) {
        let assocs: Vec<(u32, String)> = self.mcd.associations.iter().map(|a| (a.id, a.name.clone())).collect();
        let Some(c) = self.mcd.constraints.iter_mut().find(|c| c.id == id) else { return };
        ui.heading("Contrainte");
        row(ui, "Type", |ui| {
            ComboBox::from_id_salt("ck").width(160.0).selected_text(c.kind.long()).show_ui(ui, |ui| {
                for k in ConstraintKind::ALL {
                    ui.selectable_value(&mut c.kind, k, k.long());
                }
            });
        });
        row(ui, "Commentaire", |ui| {
            ui.add(TextEdit::multiline(&mut c.comment).desired_rows(2));
        });
        ui.separator();
        ui.strong("Associations concernées");
        for (aid, n) in &assocs {
            let mut on = c.targets.contains(aid);
            if ui.checkbox(&mut on, n).changed() {
                if on {
                    c.targets.push(*aid);
                } else {
                    c.targets.retain(|t| t != aid);
                }
            }
        }
        ui.weak("Astuce : avec l'outil « Contrainte » actif,\ncliquer une association l'ajoute ou la retire.");
    }
}
