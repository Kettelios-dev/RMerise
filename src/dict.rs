//! Dictionnaire de données : tableau des objets et de leurs attributs, relié au MCD,
//! avec import/export CSV compatible Excel.

use crate::app::{App, Tab};
use crate::model::*;
use eframe::egui::{self, ComboBox, TextEdit, Ui};

const HEADERS: [&str; 14] = [
    "objet", "type_objet", "attribut", "type", "taille", "cle_primaire", "obligatoire", "unique", "auto_increment",
    "defaut", "commentaire", "entite_liee", "cardinalite", "role",
];

// ---------- CSV ----------

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn yes(b: bool) -> &'static str {
    if b {
        "oui"
    } else {
        ""
    }
}

/// Export : séparateur `;` et BOM UTF-8, pour une ouverture directe dans Excel.
pub fn to_csv(m: &Mcd) -> String {
    let mut out = String::from("\u{feff}");
    out += &HEADERS.join(";");
    out += "\r\n";
    let mut push = |obj: &str, kind: &str, a: Option<&Attribute>| {
        let row: Vec<String> = match a {
            Some(a) => vec![
                obj.into(),
                kind.into(),
                a.name.clone(),
                a.typ.clone(),
                a.size.clone(),
                yes(a.identifier).into(),
                yes(a.not_null).into(),
                yes(a.unique).into(),
                yes(a.auto_increment).into(),
                a.default.clone(),
                a.comment.clone(),
            ],
            None => vec![obj.into(), kind.into()],
        };
        out += &row.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(";");
        out += "\r\n";
    };
    for e in &m.entities {
        if e.attrs.is_empty() {
            push(&e.name, "Entité", None);
        }
        for a in &e.attrs {
            push(&e.name, "Entité", Some(a));
        }
    }
    for x in &m.associations {
        if x.attrs.is_empty() {
            push(&x.name, "Association", None);
        }
        for a in &x.attrs {
            push(&x.name, "Association", Some(a));
        }
    }
    // Une ligne « Lien » par patte d'association : entité liée, cardinalité, rôle.
    for x in &m.associations {
        for l in &x.links {
            let ent = m.entity(l.entity).map_or(String::new(), |e| e.name.clone());
            let mut row = vec![csv_field(&x.name), "Lien".into()];
            row.extend(std::iter::repeat(String::new()).take(9));
            row.extend([csv_field(&ent), l.card.label(), csv_field(&l.role)]);
            out += &row.join(";");
            out += "\r\n";
        }
    }
    out
}

/// « 0,n », « 1.1 », « 1..1 », « 0-N », « 1;* »… ; None si illisible.
pub(crate) fn parse_card(s: &str) -> Option<Card> {
    let parts: Vec<&str> = s.split(|c: char| !c.is_ascii_alphanumeric() && c != '*').filter(|p| !p.is_empty()).collect();
    let [min, max] = parts[..] else { return None };
    let max = match max {
        "n" | "N" | "*" => None,
        m => Some(m.parse().ok()?),
    };
    Some(Card::new(min.parse().ok()?, max))
}

/// Décode un fichier texte : UTF-8 (avec ou sans BOM), sinon Windows-1252 (CSV « classique » d'Excel).
pub fn decode(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_string(),
        Err(_) => bytes
            .iter()
            .map(|&b| match b {
                0x80 => '€',
                0x8C => 'Œ',
                0x92 => '’',
                0x96 => '–',
                0x97 => '—',
                0x9C => 'œ',
                b => b as char,
            })
            .collect(),
    }
}

fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let first = text.lines().next().unwrap_or("");
    let sep = [';', '\t', ',']
        .into_iter()
        .max_by_key(|c| first.matches(*c).count())
        .unwrap_or(';');
    let mut rows = vec![];
    let mut row = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    rows
}

pub(crate) fn norm(s: &str) -> String {
    crate::mld::sanitize(s).to_lowercase()
}

fn truthy(s: &str) -> bool {
    matches!(norm(s).as_str(), "oui" | "o" | "x" | "1" | "true" | "vrai" | "yes" | "y" | "pk")
}

fn find_or_add_entity(m: &mut Mcd, name: &str, created: &mut usize) -> u32 {
    if let Some(e) = m.entities.iter().find(|e| norm(&e.name) == norm(name)) {
        return e.id;
    }
    *created += 1;
    let p = m.free_pos();
    let id = m.add_entity(name, p);
    m.entity_mut(id).unwrap().attrs.clear();
    id
}

fn find_or_add_assoc(m: &mut Mcd, name: &str, created: &mut usize) -> u32 {
    if let Some(a) = m.associations.iter().find(|a| norm(&a.name) == norm(name)) {
        return a.id;
    }
    *created += 1;
    let p = m.free_pos();
    m.add_assoc(name, p)
}

/// Fusionne un CSV dans le modèle : crée les objets et attributs absents, met à jour les autres.
/// Renvoie (lignes lues, objets créés).
pub fn import_csv(m: &mut Mcd, text: &str) -> Result<(usize, usize), String> {
    let rows = parse_csv(text);
    let Some((head, body)) = rows.split_first() else { return Err("fichier vide".into()) };
    let col = |names: &[&str]| head.iter().position(|h| names.contains(&norm(h).as_str()));
    let c_obj = col(&["objet", "entite", "table", "association"]).ok_or("colonne « objet » (ou « entité ») introuvable")?;
    let c_attr = col(&["attribut", "nom", "champ", "colonne", "propriete", "code"]);
    let c_link = col(&["entite_liee", "liee_a", "vers", "entite_reliee"]);
    let c_card = col(&["cardinalite", "cardinalites", "card"]);
    let c_role = col(&["role"]);
    if c_attr.is_none() && c_link.is_none() {
        return Err("colonne « attribut » (ou « entite_liee ») introuvable".into());
    }
    let c_kind = col(&["type_objet", "nature"]);
    let c_typ = col(&["type", "type_donnee"]);
    let c_size = col(&["taille", "longueur"]);
    let c_pk = col(&["cle_primaire", "cle", "pk", "identifiant", "id"]);
    let c_nn = col(&["obligatoire", "not_null", "requis"]);
    let c_uq = col(&["unique"]);
    let c_ai = col(&["auto_increment", "auto", "auto_incr"]);
    let c_def = col(&["defaut", "valeur_defaut", "default"]);
    let c_com = col(&["commentaire", "description", "libelle", "regle"]);

    let mut created = 0;
    for r in body {
        let get = |c: Option<usize>| c.and_then(|i| r.get(i)).map(|s| s.trim()).unwrap_or("");
        let obj = get(Some(c_obj));
        if obj.is_empty() {
            continue;
        }
        let linked = get(c_link);
        let kind = norm(get(c_kind));
        let attrs: &mut Vec<Attribute> = if kind.starts_with("assoc") || kind == "lien" || !linked.is_empty() {
            let id = find_or_add_assoc(m, obj, &mut created);
            if !linked.is_empty() {
                let ent = find_or_add_entity(m, linked, &mut created);
                let role = get(c_role).to_string();
                let card = parse_card(get(c_card));
                let x = m.assoc_mut(id).unwrap();
                let i = match x.links.iter().position(|l| l.entity == ent && norm(&l.role) == norm(&role)) {
                    Some(i) => i,
                    None => {
                        x.links.push(Link { entity: ent, role, ..Default::default() });
                        x.links.len() - 1
                    }
                };
                if let Some(c) = card {
                    x.links[i].card = c;
                }
            }
            &mut m.assoc_mut(id).unwrap().attrs
        } else {
            let id = find_or_add_entity(m, obj, &mut created);
            &mut m.entity_mut(id).unwrap().attrs
        };
        let name = get(c_attr);
        if name.is_empty() {
            continue;
        }
        let a = match attrs.iter().position(|a| norm(&a.name) == norm(name)) {
            Some(i) => &mut attrs[i],
            None => {
                attrs.push(Attribute { name: name.into(), typ: "VARCHAR".into(), size: String::new(), ..Default::default() });
                attrs.last_mut().unwrap()
            }
        };
        if c_typ.is_some() && !get(c_typ).is_empty() {
            a.typ = get(c_typ).to_uppercase();
        }
        if c_size.is_some() {
            a.size = get(c_size).into();
        }
        let flag = |c: Option<usize>, v: &mut bool| {
            if c.is_some() {
                *v = truthy(get(c));
            }
        };
        flag(c_pk, &mut a.identifier);
        flag(c_nn, &mut a.not_null);
        flag(c_uq, &mut a.unique);
        flag(c_ai, &mut a.auto_increment);
        if c_def.is_some() {
            a.default = get(c_def).into();
        }
        if c_com.is_some() {
            a.comment = get(c_com).into();
        }
    }
    Ok((body.len(), created))
}

// ---------- Interface ----------

/// Ligne d'attribut dans la grille ; renvoie true si l'utilisateur demande sa suppression.
/// Colonnes avancées affichées (mode expert, ou option déjà utilisée dans le modèle).
#[derive(Clone, Copy)]
struct Cols {
    unique: bool,
    auto: bool,
    default: bool,
}

impl Cols {
    fn count(self) -> usize {
        self.unique as usize + self.auto as usize + self.default as usize
    }
}

fn attr_row(ui: &mut Ui, a: &mut Attribute, salt: (u32, usize), cols: Cols) -> bool {
    ui.add_sized([150.0, 20.0], TextEdit::singleline(&mut a.name));
    ComboBox::from_id_salt(("dt", salt)).width(100.0).selected_text(&a.typ).show_ui(ui, |ui| {
        for t in TYPES {
            ui.selectable_value(&mut a.typ, t.to_string(), *t);
        }
    });
    ui.add_sized([50.0, 20.0], TextEdit::singleline(&mut a.size));
    let txt = if a.identifier { "🔑 Clé" } else { "Non" };
    ui.toggle_value(&mut a.identifier, txt);
    ui.checkbox(&mut a.not_null, "");
    if cols.unique {
        ui.checkbox(&mut a.unique, "");
    }
    if cols.auto {
        ui.checkbox(&mut a.auto_increment, "");
    }
    if cols.default {
        ui.add_sized([90.0, 20.0], TextEdit::singleline(&mut a.default));
    }
    ui.add_sized([200.0, 20.0], TextEdit::singleline(&mut a.comment));
    ui.small_button("🗑").on_hover_text("Supprimer l'attribut").clicked()
}

enum Act {
    DelAttr(bool, usize, usize),
    DelObj(bool, usize),
    AddAttr(bool, usize),
    AddLink(usize),
    DelLink(usize, usize),
}

impl App {
    pub(crate) fn dictionary_view(&mut self, ui: &mut Ui) {
        egui::Frame::none().inner_margin(10.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Dictionnaire de données");
                ui.separator();
                if ui.button("+ Entité").clicked() {
                    let p = self.mcd.free_pos();
                    let n = format!("Entité {}", self.mcd.entities.len() + 1);
                    self.mcd.add_entity(&n, p);
                }
                if ui.button("+ Association").clicked() {
                    let p = self.mcd.free_pos();
                    let n = format!("Association {}", self.mcd.associations.len() + 1);
                    self.mcd.add_assoc(&n, p);
                }
                ui.separator();
                if ui.button("Importer CSV (Excel)…").clicked() {
                    self.import_dict();
                }
                if ui.button("Exporter CSV…").clicked() {
                    self.export_dict();
                }
                ui.separator();
                ui.add(TextEdit::singleline(&mut self.dict_filter).hint_text("Filtrer…").desired_width(160.0));
                ui.separator();
                if ui.button("Voir le MCD").clicked() {
                    self.tab = Tab::Mcd;
                    self.fit = 3;
                }
                if ui.button("Convertir en MLD").clicked() {
                    self.tab = Tab::Mld;
                    self.fit = 3;
                }
            });
            ui.weak(
                "Une ligne par attribut. Tout changement est reporté aussitôt dans le MCD (les nouvelles entités y sont placées automatiquement). \
                 Depuis Excel : « Enregistrer sous > CSV (séparateur : point-virgule) ».",
            );
            ui.add_space(6.0);

            let filter = if self.dict_filter.trim().is_empty() { String::new() } else { norm(&self.dict_filter) };
            let keep = |name: &str, attrs: &[Attribute]| {
                filter.is_empty() || norm(name).contains(&filter) || attrs.iter().any(|a| norm(&a.name).contains(&filter))
            };
            let mut act = None;
            let expert = self.expert();
            let all = || self.mcd.entities.iter().flat_map(|e| &e.attrs).chain(self.mcd.associations.iter().flat_map(|a| &a.attrs));
            let cols = Cols {
                unique: expert || all().any(|a| a.unique),
                auto: expert || all().any(|a| a.auto_increment),
                default: expert || all().any(|a| !a.default.is_empty()),
            };
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("dictionnaire").striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    let mut heads = vec!["Objet", "Attribut", "Type", "Taille", "Clé primaire", "Obligatoire"];
                    if cols.unique {
                        heads.push("Unique");
                    }
                    if cols.auto {
                        heads.push("Auto-incr.");
                    }
                    if cols.default {
                        heads.push("Défaut");
                    }
                    heads.extend(["Commentaire / règle", ""]);
                    for h in heads {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for assoc in [false, true] {
                        let count = if assoc { self.mcd.associations.len() } else { self.mcd.entities.len() };
                        for oi in 0..count {
                            let (id, name, attrs) = if assoc {
                                let a = &mut self.mcd.associations[oi];
                                (a.id, &mut a.name, &mut a.attrs)
                            } else {
                                let e = &mut self.mcd.entities[oi];
                                (e.id, &mut e.name, &mut e.attrs)
                            };
                            if !keep(name, attrs) {
                                continue;
                            }
                            let old = name.clone();
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(if assoc { "Assoc." } else { "Entité" }).small().weak());
                                ui.add_sized([150.0, 20.0], TextEdit::singleline(name).font(egui::TextStyle::Heading));
                            });
                            if !assoc {
                                sync_id(&old, name, attrs);
                            }
                            if ui.button("+ attribut").clicked() {
                                act = Some(Act::AddAttr(assoc, oi));
                            }
                            for _ in 0..5 + cols.count() {
                                ui.label("");
                            }
                            if ui.small_button("🗑").on_hover_text("Supprimer l'objet").clicked() {
                                act = Some(Act::DelObj(assoc, oi));
                            }
                            ui.end_row();
                            for (ai, a) in attrs.iter_mut().enumerate() {
                                ui.label("");
                                if attr_row(ui, a, (id, ai), cols) {
                                    act = Some(Act::DelAttr(assoc, oi, ai));
                                }
                                ui.end_row();
                            }
                        }
                    }
                });
                ui.add_space(14.0);
                ui.heading("Associations : entités liées et cardinalités");
                ui.weak("Cardinalité lue côté entité : « 1,1 » = chaque Commande est passée par exactement 1 Client.");
                ui.add_space(4.0);
                if self.mcd.entities.is_empty() {
                    ui.label("Créez d'abord des entités.");
                } else {
                    self.links_grid(ui, &filter, &mut act);
                }
            });
            match act {
                Some(Act::AddLink(i)) => {
                    let e = self.mcd.entities[0].id;
                    self.mcd.associations[i].links.push(Link { entity: e, ..Default::default() });
                }
                Some(Act::DelLink(i, l)) => {
                    let id = self.mcd.associations[i].id;
                    self.mcd.remove_link(id, l);
                }
                _ => {}
            }
            match act {
                Some(Act::AddAttr(assoc, i)) => {
                    let attrs =
                        if assoc { &mut self.mcd.associations[i].attrs } else { &mut self.mcd.entities[i].attrs };
                    attrs.push(Attribute { name: format!("attribut{}", attrs.len() + 1), ..Default::default() });
                }
                Some(Act::DelAttr(assoc, i, a)) => {
                    if assoc {
                        self.mcd.associations[i].attrs.remove(a);
                    } else {
                        self.mcd.entities[i].attrs.remove(a);
                    }
                }
                Some(Act::DelObj(assoc, i)) => {
                    if assoc {
                        let id = self.mcd.associations[i].id;
                        self.mcd.remove_assoc(id);
                    } else {
                        let id = self.mcd.entities[i].id;
                        self.mcd.remove_entity(id);
                    }
                    self.sel.clear();
                }
                _ => {}
            }
        });
    }

    fn links_grid(&mut self, ui: &mut Ui, filter: &str, act: &mut Option<Act>) {
        let ents: Vec<(u32, String)> = self.mcd.entities.iter().map(|e| (e.id, e.name.clone())).collect();
        let name_of = |id: u32| ents.iter().find(|e| e.0 == id).map_or("?".to_string(), |e| e.1.clone());
        let expert = self.expert();
        let show_rel = expert || self.mcd.associations.iter().any(|a| a.links.iter().any(|l| l.relative));
        egui::Grid::new("dico_liens").striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
            let mut heads = vec!["Association", "Entité liée", "Cardinalité", "Rôle (facultatif)"];
            if show_rel {
                heads.push("Identifiant relatif");
            }
            heads.push("");
            for h in heads {
                ui.strong(h);
            }
            ui.end_row();
            for (ai, x) in self.mcd.associations.iter_mut().enumerate() {
                let linked = x.links.iter().any(|l| norm(&name_of(l.entity)).contains(filter));
                if !filter.is_empty() && !norm(&x.name).contains(filter) && !linked {
                    continue;
                }
                ui.add_sized([150.0, 20.0], TextEdit::singleline(&mut x.name).font(egui::TextStyle::Heading));
                if ui.button("+ lien").on_hover_text("Relier une entité à cette association").clicked() {
                    *act = Some(Act::AddLink(ai));
                }
                let warn = if x.links.len() < 2 { "⚠ au moins 2 liens nécessaires" } else { "" };
                ui.label(egui::RichText::new(warn).color(ui.visuals().warn_fg_color));
                for _ in 0..2 + show_rel as usize {
                    ui.label("");
                }
                ui.end_row();
                for (li, l) in x.links.iter_mut().enumerate() {
                    ui.label("");
                    ComboBox::from_id_salt(("dl_e", x.id, li)).width(150.0).selected_text(name_of(l.entity)).show_ui(
                        ui,
                        |ui| {
                            for (id, n) in &ents {
                                ui.selectable_value(&mut l.entity, *id, n);
                            }
                        },
                    );
                    ui.horizontal(|ui| {
                        for c in Card::PRESETS {
                            ui.selectable_value(&mut l.card, c, c.label());
                        }
                        // Saisie libre (ex. 2,5) repliée ; toujours visible si la cardinalité est déjà personnalisée.
                        let custom = !Card::PRESETS.contains(&l.card);
                        let id = egui::Id::new(("card_autre", x.id, li));
                        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
                        if expert
                            && ui.selectable_label(custom || open, "autre…").on_hover_text("Cardinalité personnalisée, ex. 2,5").clicked()
                        {
                            open = !open;
                            ui.data_mut(|d| d.insert_temp(id, open));
                        }
                        let open = open && expert;
                        if custom || open {
                            crate::inspector::card_custom(ui, &mut l.card);
                        }
                    });
                    ui.add_sized([130.0, 20.0], TextEdit::singleline(&mut l.role));
                    if show_rel {
                        let t = if l.relative { "Oui" } else { "Non" };
                        ui.toggle_value(&mut l.relative, t).on_hover_text("L'entité est identifiée à travers ce lien (1,1)");
                        if l.relative {
                            l.card = Card::new(1, Some(1));
                        }
                    }
                    if ui.small_button("🗑").on_hover_text("Supprimer le lien").clicked() {
                        *act = Some(Act::DelLink(ai, li));
                    }
                    ui.end_row();
                }
            }
        });
    }

    fn import_dict(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv", "txt"]).pick_file() else { return };
        let text = match std::fs::read(&p) {
            Ok(b) => decode(&b),
            Err(e) => {
                self.status = format!("Lecture impossible : {e}");
                return;
            }
        };
        self.status = match import_csv(&mut self.mcd, &text) {
            Ok((rows, created)) => format!("{rows} ligne(s) importée(s), {created} objet(s) créé(s)."),
            Err(e) => format!("Import impossible : {e}"),
        };
    }

    fn export_dict(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter("CSV", &["csv"])
            .set_file_name(format!("{}_dictionnaire.csv", crate::mld::sanitize(&self.mcd.name)))
            .save_file()
        else {
            return;
        };
        self.status = match std::fs::write(&p, to_csv(&self.mcd)) {
            Ok(()) => format!("Exporté : {}", p.display()),
            Err(e) => format!("Erreur d'export : {e}"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_csv() {
        let m = example();
        let csv = to_csv(&m);
        let mut n = Mcd::default();
        let (_, created) = import_csv(&mut n, &decode(csv.as_bytes())).unwrap();
        assert_eq!(created, m.entities.len() + m.associations.len());
        for e in &m.entities {
            let f = n.entities.iter().find(|x| x.name == e.name).unwrap();
            assert_eq!(f.attrs, e.attrs, "{}", e.name);
        }
        assert_eq!(n.associations.iter().find(|a| a.name == "Contenir").unwrap().attrs.len(), 1);
        // Liens et cardinalités, y compris l'association réflexive à rôles (Encadrer).
        let ename = |m: &Mcd, id| m.entity(id).unwrap().name.clone();
        for x in &m.associations {
            let y = n.associations.iter().find(|a| a.name == x.name).unwrap();
            let k = |m: &Mcd, a: &Association| {
                a.links.iter().map(|l| (ename(m, l.entity), l.card, l.role.clone())).collect::<Vec<_>>()
            };
            assert_eq!(k(&m, x), k(&n, y), "{}", x.name);
        }
    }

    #[test]
    fn liens_depuis_tableau() {
        let text = "Association;Entité liée;Cardinalité\nPasser;Client;0..N\nPasser;Commande;1-1\nPasser;Client;1,n\n";
        let mut m = Mcd::default();
        let (_, created) = import_csv(&mut m, text).unwrap();
        assert_eq!(created, 3);
        let x = &m.associations[0];
        assert_eq!(x.links.len(), 2, "le doublon Client met à jour le lien existant");
        assert_eq!(x.links[0].card, Card::new(1, None));
        assert_eq!(x.links[1].card, Card::new(1, Some(1)));
        assert_eq!(parse_card("bof"), None);
    }

    #[test]
    fn tableau_excel_libre() {
        // Colonnes dans un autre ordre, virgules, guillemets, « x » pour oui, Windows-1252.
        let bytes = b"Table,Nom,Cl\xe9,Type,Longueur\nClient,id_client,x,int,\nClient,nom,,varchar,50\n\"Commande\",\"date, heure\",,datetime,\n";
        let mut m = Mcd::default();
        let (rows, created) = import_csv(&mut m, &decode(bytes)).unwrap();
        assert_eq!((rows, created), (3, 2));
        let c = &m.entities[0];
        assert!(c.attrs[0].identifier && c.attrs[0].typ == "INT");
        assert_eq!(c.attrs[1].size, "50");
        assert_eq!(m.entities[1].attrs[0].name, "date, heure");
        // Les entités créées ne se chevauchent pas dans le MCD.
        assert_ne!(m.entities[0].pos, m.entities[1].pos);
    }
}
