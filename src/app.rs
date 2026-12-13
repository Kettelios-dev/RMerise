//! Fenêtre principale : menus, onglets MCD / MLD / SQL, outils et interactions.

use crate::check::Level;
use crate::canvas::{self, View};
use crate::mld;
use crate::model::*;
use crate::reverse;
use crate::scene::{self, Sel, ViewOpts};
use crate::sql::{self, Dialect, SqlOptions};
use crate::theme::{data_dir, Theme};
use eframe::egui::{
    self, Color32, CursorIcon, FontId, Key, KeyboardShortcut, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

pub const EXT: &str = "rmerise";
/// Ancienne extension, toujours ouverte.
pub const OLD_EXT: &str = "merisier";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Mcd,
    Mld,
    Sql,
    Dict,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Entity,
    Assoc,
    Link,
    Inherit,
    Constraint,
}

impl Tool {
    const ALL: [(Tool, &'static str, &'static str); 6] = [
        (
            Tool::Select,
            "Sélection",
            "Clic : sélectionner · Ctrl+clic : ajouter/retirer · glisser le fond : sélection rectangulaire\nDouble-clic sur un lien : point de cassure · double-clic sur un point : le supprimer",
        ),
        (Tool::Entity, "Entité", "Cliquer sur le fond pour créer une entité"),
        (Tool::Assoc, "Association", "Cliquer sur le fond pour créer une association"),
        (Tool::Link, "Lien", "Cliquer une entité puis une association (ou deux entités pour créer l'association)"),
        (Tool::Inherit, "Héritage", "Cliquer l'entité mère puis l'entité fille"),
        (Tool::Constraint, "Contrainte", "Cliquer sur le fond pour créer, puis cliquer les associations concernées"),
    ];
}

/// Glisser en cours avec le bouton principal.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    Pan,
    /// Déplacement de la sélection.
    Move,
    /// Sélection rectangulaire (coins en coordonnées monde).
    Band(Pos2, Pos2),
    Table(usize),
}

pub struct App {
    pub(crate) mcd: Mcd,
    committed: Mcd,
    saved: Mcd,
    undo: Vec<Mcd>,
    redo: Vec<Mcd>,
    path: Option<PathBuf>,
    pub(crate) theme: Theme,
    pub(crate) status: String,
    pub(crate) tab: Tab,
    tool: Tool,
    pub(crate) sel: Vec<Sel>,
    pending: Option<Sel>,
    view_mcd: View,
    view_mld: View,
    drag: Drag,
    press_ctrl: bool,
    pub(crate) vopts: ViewOpts,
    sql: SqlOptions,
    mld_text: bool,
    pub(crate) attr_open: Option<usize>,
    library: Vec<Entity>,
    canvas_rect: Rect,
    /// Images restantes pendant lesquelles on recadre (la taille du canevas se stabilise après la 1re image).
    pub(crate) fit: u8,
    pub(crate) dict_filter: String,
    pub(crate) show_check: bool,
    pub(crate) issues: Vec<crate::check::Issue>,
    /// Étape en cours du tutoriel.
    pub(crate) tuto: Option<usize>,
    /// Fenêtre d'accueil (premier lancement).
    pub(crate) welcome: bool,
    /// Date de modification du fichier ouvert, pour détecter les écritures externes (serveur MCP…).
    file_mtime: Option<SystemTime>,
    last_poll: Instant,
    show_mcp: bool,
    /// Images du skin (section [skin] de theme.toml).
    skin: crate::skin::Loaded,
    title: String,
    allow_close: bool,
    /// Modèle validé pour lequel MLD, vérification et SQL ont été calculés : on ne les refait
    /// que lorsqu'il change (et non à chaque image), ce qui garde l'interface fluide sur les gros modèles.
    derived_src: Option<Mcd>,
    mld_cache: mld::Mld,
    sql_cache: Option<(SqlOptions, String)>,
}

fn lib_path() -> PathBuf {
    data_dir().join("bibliotheque.json")
}

fn confirm(title: &str, text: &str) -> bool {
    rfd::MessageDialog::new()
        .set_title(title)
        .set_description(text)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}

impl App {
    fn reload_theme(&mut self, ctx: &egui::Context, ok: &str) {
        let (mut t, err) = Theme::load();
        t.apply(ctx);
        let (skin, skin_err) = crate::skin::Loaded::load(ctx, &mut t.skin);
        self.skin = skin;
        self.theme = t;
        self.status = err.or(skin_err).unwrap_or_else(|| ok.into());
    }

    /// Affichage > Skin : un choix par sous-dossier de skins/, mémorisé dans theme.toml.
    fn skin_menu(&mut self, ui: &mut egui::Ui) {
        let current = self.theme.skin.fichier.trim().replace('\\', "/");
        let mut pick = None;
        if ui.radio(current.is_empty(), "Aucun (réglages de theme.toml)").clicked() {
            pick = Some(String::new());
        }
        let names = crate::skin::list();
        for n in &names {
            let f = crate::skin::file_for(n);
            if ui.radio(current == f, n).clicked() {
                pick = Some(f);
            }
        }
        if names.is_empty() {
            ui.label(egui::RichText::new("Aucun skin dans le dossier skins").weak());
        }
        ui.separator();
        if ui.button("Ouvrir le dossier skins").clicked() {
            ui.close_menu();
            let _ = std::fs::create_dir_all(crate::skin::skins_dir());
            open_external(&crate::skin::skins_dir());
        }
        if ui.button("Créer un skin perso…").on_hover_text("Crée un dossier modèle à remplir avec vos images").clicked() {
            ui.close_menu();
            match crate::skin::create_template() {
                Ok(d) => {
                    self.status = format!("Skin créé : {} — ajoutez vos images et complétez skin.toml.", d.display());
                    open_external(&d);
                }
                Err(e) => self.status = format!("Impossible de créer le skin : {e}"),
            }
        }
        if let Some(f) = pick {
            ui.close_menu();
            if let Err(e) = Theme::save_skin(&f) {
                self.status = format!("theme.toml non enregistré : {e}");
                return;
            }
            let name = if f.is_empty() { "aucun".to_string() } else { f.split('/').nth(1).unwrap_or("").to_string() };
            self.reload_theme(ui.ctx(), &format!("Skin : {name}"));
        }
    }
}

fn open_external(p: &Path) {
    #[cfg(windows)]
    let r = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(p).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(p).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(p).spawn();
    let _ = r;
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, file: Option<PathBuf>) -> Self {
        let (theme, err) = Theme::load();
        theme.apply(&cc.egui_ctx);
        let library = std::fs::read_to_string(lib_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut app = App {
            mcd: Mcd::default(),
            committed: Mcd::default(),
            saved: Mcd::default(),
            undo: vec![],
            redo: vec![],
            path: None,
            theme,
            status: err.unwrap_or_else(|| "Prêt. Choisissez un outil à gauche, ou Fichier > Ouvrir l'exemple.".into()),
            tab: Tab::Mcd,
            tool: Tool::Select,
            sel: vec![],
            pending: None,
            view_mcd: View::default(),
            view_mld: View::default(),
            drag: Drag::None,
            press_ctrl: false,
            vopts: ViewOpts { show_attrs: true, show_types: false },
            sql: SqlOptions::default(),
            mld_text: false,
            attr_open: None,
            library,
            canvas_rect: Rect::NOTHING,
            fit: 0,
            dict_filter: String::new(),
            show_check: false,
            issues: vec![],
            tuto: None,
            welcome: false,
            file_mtime: None,
            last_poll: Instant::now(),
            show_mcp: false,
            skin: Default::default(),
            title: String::new(),
            derived_src: None,
            mld_cache: mld::Mld::default(),
            sql_cache: None,
            allow_close: false,
        };
        if let Some(f) = file {
            app.open_path(&f);
        }
        app.welcome = !app.theme.interface.tutoriel_vu && app.path.is_none();
        let (skin, err) = crate::skin::Loaded::load(&cc.egui_ctx, &mut app.theme.skin);
        app.skin = skin;
        if let Some(e) = err {
            app.status = e;
        }
        app
    }

    pub(crate) fn mark_tutorial_seen(&mut self) {
        if !self.theme.interface.tutoriel_vu {
            self.theme.interface.tutoriel_vu = true;
            let _ = self.theme.save_mode();
        }
    }

    fn dirty(&self) -> bool {
        self.mcd != self.saved
    }

    fn replace_model(&mut self, m: Mcd, path: Option<PathBuf>) {
        self.mcd = m.clone();
        self.committed = m.clone();
        self.saved = if path.is_some() { m } else { Mcd::default() };
        self.undo.clear();
        self.redo.clear();
        self.path = path;
        self.sel.clear();
        self.pending = None;
        self.view_mld = View::default();
        self.fit = 3;
    }

    // ---------- Fichiers ----------

    fn new_file(&mut self) {
        self.new_file_confirmed();
    }

    /// Nouveau modèle vide ; false si l'utilisateur refuse de perdre ses modifications.
    pub(crate) fn new_file_confirmed(&mut self) -> bool {
        if self.dirty() && !confirm("Nouveau", "Abandonner les modifications non enregistrées ?") {
            return false;
        }
        self.replace_model(Mcd::default(), None);
        self.view_mcd = View::default();
        self.fit = 0;
        self.status = "Nouveau modèle.".into();
        true
    }

    fn open(&mut self) {
        if self.dirty() && !confirm("Ouvrir", "Abandonner les modifications non enregistrées ?") {
            return;
        }
        if let Some(p) = rfd::FileDialog::new().add_filter("Modèle Rmerise", &[EXT, OLD_EXT]).pick_file() {
            self.open_path(&p);
        }
    }

    fn open_path(&mut self, p: &Path) -> bool {
        match Mcd::load(p) {
            Ok(m) => {
                self.replace_model(m, Some(p.to_path_buf()));
                self.file_mtime = mtime(p);
                self.status = format!("Ouvert : {}", p.display());
                true
            }
            Err(e) => {
                self.status = format!("Impossible d'ouvrir {} : {e}", p.display());
                false
            }
        }
    }

    fn save(&mut self, as_new: bool) {
        let path = match (&self.path, as_new) {
            (Some(p), false) => Some(p.clone()),
            _ => rfd::FileDialog::new()
                .add_filter("Modèle Rmerise", &[EXT])
                .set_file_name(format!("{}.{EXT}", mld::sanitize(self.model_name())))
                .save_file(),
        };
        let Some(p) = path else { return };
        let changed_elsewhere = Some(&p) == self.path.as_ref() && mtime(&p).is_some() && mtime(&p) != self.file_mtime;
        if changed_elsewhere
            && !confirm("Enregistrer", "Le fichier a été modifié par un autre programme (Claude…) depuis son ouverture. L'écraser avec votre version ?")
        {
            return;
        }
        match self.mcd.save(&p) {
            Ok(()) => {
                self.saved = self.mcd.clone();
                self.file_mtime = mtime(&p);
                self.path = Some(p.clone());
                self.status = format!("Enregistré : {}", p.display());
            }
            Err(e) => self.status = format!("Erreur d'enregistrement : {e}"),
        }
    }

    /// Recharge le fichier s'il a été modifié par un autre programme (en gardant la vue).
    fn poll_file(&mut self) {
        let Some(p) = self.path.clone() else { return };
        let m = mtime(&p);
        if m.is_none() || m == self.file_mtime {
            return;
        }
        if self.dirty() {
            self.file_mtime = m;
            self.status = "⚠ Le fichier a été modifié par un autre programme. Fichier > Recharger pour voir ses changements \
                           (vos modifications non enregistrées seront perdues)."
                .into();
            return;
        }
        self.reload_keep_view(&p);
    }

    fn reload_keep_view(&mut self, p: &Path) {
        let view = self.view_mcd;
        if self.open_path(p) {
            self.view_mcd = view;
            self.fit = 0;
            self.status = format!("Rechargé : {} a été modifié par un autre programme.", p.display());
        } else {
            // Fichier illisible : on garde le modèle affiché et on ne réessaie qu'au prochain changement.
            self.file_mtime = mtime(p);
        }
    }

    fn model_name(&self) -> &str {
        if self.mcd.name.trim().is_empty() {
            "modele"
        } else {
            &self.mcd.name
        }
    }

    fn save_text(&mut self, what: &str, ext: &str, content: String) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter(what, &[ext])
            .set_file_name(format!("{}.{ext}", mld::sanitize(self.model_name())))
            .save_file()
        {
            self.status = match std::fs::write(&p, content) {
                Ok(()) => format!("Exporté : {}", p.display()),
                Err(e) => format!("Erreur d'export : {e}"),
            };
        }
    }

    fn import_sql(&mut self) {
        if self.dirty() && !confirm("Rétro-conception", "Remplacer le modèle actuel (non enregistré) ?") {
            return;
        }
        let Some(p) = rfd::FileDialog::new().add_filter("Script SQL", &["sql", "txt"]).pick_file() else { return };
        let sql = match std::fs::read_to_string(&p) {
            Ok(s) => s,
            Err(e) => {
                self.status = format!("Lecture impossible : {e}");
                return;
            }
        };
        match reverse::reverse(&sql) {
            Ok(r) => {
                let mut m = r.mcd;
                m.name = p.file_stem().map_or("Rétro-conception".into(), |s| s.to_string_lossy().into_owned());
                self.replace_model(m, None);
                self.status = format!(
                    "Rétro-conception : {} table(s) lue(s){}.",
                    r.tables,
                    if r.skipped > 0 { format!(", {} instruction(s) non comprise(s) ignorée(s)", r.skipped) } else { String::new() }
                );
            }
            Err(e) => self.status = e,
        }
    }

    /// Recalcule MLD et vérification si le modèle validé a changé (fin d'une saisie ou d'un déplacement).
    fn refresh_derived(&mut self) {
        if self.derived_src.as_ref() == Some(&self.committed) {
            return;
        }
        self.mld_cache = mld::convert(&self.committed);
        self.issues = crate::check::check_with(&self.committed, &self.mld_cache);
        self.sql_cache = None;
        self.derived_src = Some(self.committed.clone());
    }

    fn measure(ctx: &egui::Context) -> impl Fn(&str, f32) -> f32 + '_ {
        move |t: &str, s: f32| ctx.fonts(|f| f.layout_no_wrap(t.to_owned(), FontId::proportional(s), Color32::WHITE).size().x)
    }

    fn svg(&self, ctx: &egui::Context, mld_view: bool) -> String {
        let m = Self::measure(ctx);
        let sc = if mld_view {
            scene::build_mld(&mld::convert(&self.mcd), &self.theme, None, &m)
        } else {
            scene::build_mcd(&self.mcd, &self.theme, &self.vopts, &[], &m)
        };
        canvas::to_svg(&sc, self.theme.c().fond.0)
    }

    fn export_svg(&mut self, ctx: &egui::Context, mld_view: bool) {
        let svg = self.svg(ctx, mld_view);
        self.save_text("Image SVG", "svg", svg);
    }

    fn export_png(&mut self, ctx: &egui::Context, mld_view: bool) {
        let svg = self.svg(ctx, mld_view);
        let Some(p) = rfd::FileDialog::new()
            .add_filter("Image PNG", &["png"])
            .set_file_name(format!("{}.png", mld::sanitize(self.model_name())))
            .save_file()
        else {
            return;
        };
        self.status = match canvas::svg_to_png(&svg, 2.0, &p) {
            Ok(()) => format!("Exporté : {}", p.display()),
            Err(e) => format!("Erreur d'export PNG : {e}"),
        };
    }

    // ---------- Annuler / rétablir ----------

    fn commit(&mut self, ctx: &egui::Context) {
        if self.mcd == self.committed {
            return;
        }
        let busy = ctx.input(|i| i.pointer.any_down()) || ctx.memory(|m| m.focused().is_some());
        if !busy {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.mcd != self.committed {
            let prev = std::mem::replace(&mut self.committed, self.mcd.clone());
            self.undo.push(prev);
            // Chaque étape est une copie complète : moins d'étapes pour un gros modèle
            // (200 pour un modèle courant, 20 au minimum) afin de borner la mémoire.
            let weight = 1 + self.mcd.entities.iter().map(|e| 1 + e.attrs.len()).sum::<usize>()
                + self.mcd.associations.iter().map(|a| 1 + a.attrs.len() + a.links.len()).sum::<usize>();
            let max = (200_000 / weight).clamp(20, 200);
            if self.undo.len() > max {
                self.undo.drain(..self.undo.len() - max);
            }
            self.redo.clear();
        }
    }

    fn undo(&mut self) {
        self.flush();
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.mcd, p));
            self.committed = self.mcd.clone();
            self.sel.clear();
        }
    }

    fn redo(&mut self) {
        if let Some(n) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.mcd, n));
            self.committed = self.mcd.clone();
            self.sel.clear();
        }
    }

    pub(crate) fn delete_selection(&mut self) {
        let mut sel = std::mem::take(&mut self.sel);
        // Indices décroissants : supprimer un point ou un lien ne décale pas les suivants.
        sel.sort_by_key(|s| std::cmp::Reverse(match s {
            Sel::Bend(_, i, k) => (2, *i, *k),
            Sel::Link(_, i) => (1, *i, 0),
            _ => (0, 0, 0),
        }));
        for s in sel {
            match s {
                Sel::Bend(a, i, k) => {
                    if let Some(l) = self.mcd.assoc_mut(a).and_then(|x| x.links.get_mut(i)) {
                        if k < l.bends.len() {
                            l.bends.remove(k);
                        }
                    }
                }
                Sel::Link(a, i) => self.mcd.remove_link(a, i),
                Sel::Entity(id) => self.mcd.remove_entity(id),
                Sel::Assoc(id) => self.mcd.remove_assoc(id),
                Sel::Inh(id) => self.mcd.inheritances.retain(|h| h.id != id),
                Sel::Constraint(id) => self.mcd.constraints.retain(|c| c.id != id),
                Sel::Table(_) => {}
            }
        }
    }

    fn select_all(&mut self) {
        let m = &self.mcd;
        self.sel = m
            .entities
            .iter()
            .map(|e| Sel::Entity(e.id))
            .chain(m.associations.iter().map(|a| Sel::Assoc(a.id)))
            .chain(m.inheritances.iter().map(|h| Sel::Inh(h.id)))
            .chain(m.constraints.iter().map(|c| Sel::Constraint(c.id)))
            .collect();
    }

    /// Unique élément sélectionné, s'il n'y en a qu'un.
    pub(crate) fn single(&self) -> Option<Sel> {
        match self.sel.as_slice() {
            [s] => Some(*s),
            _ => None,
        }
    }

    // ---------- Bibliothèque ----------

    fn save_library(&mut self) {
        let r = serde_json::to_string_pretty(&self.library).map_err(|e| e.to_string()).and_then(|s| {
            std::fs::write(lib_path(), s).map_err(|e| e.to_string())
        });
        if let Err(e) = r {
            self.status = format!("Bibliothèque non enregistrée : {e}");
        }
    }

    fn view_center(&self) -> [f32; 2] {
        let c = if self.canvas_rect.is_positive() {
            self.view_mcd.to_world(self.canvas_rect.min, self.canvas_rect.center())
        } else {
            Pos2::ZERO
        };
        [c.x, c.y]
    }

    // ---------- Raccourcis ----------

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let sc = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            self.save(true);
        }
        if sc(Modifiers::COMMAND, Key::S) {
            self.save(false);
        }
        if sc(Modifiers::COMMAND, Key::O) {
            self.open();
        }
        if sc(Modifiers::COMMAND, Key::N) {
            self.new_file();
        }
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        if sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || sc(Modifiers::COMMAND, Key::Y) {
            self.redo();
        }
        if sc(Modifiers::COMMAND, Key::Z) {
            self.undo();
        }
        if sc(Modifiers::COMMAND, Key::A) && self.tab == Tab::Mcd {
            self.select_all();
        }
        if ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) && self.tab == Tab::Mcd {
            self.delete_selection();
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.pending = None;
            self.tool = Tool::Select;
        }
    }

    // ---------- Menus ----------

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("Fichier", |ui| {
                if ui.button("Nouveau            Ctrl+N").clicked() {
                    ui.close_menu();
                    self.new_file();
                }
                if ui.button("Ouvrir…            Ctrl+O").clicked() {
                    ui.close_menu();
                    self.open();
                }
                if ui.add_enabled(self.path.is_some(), egui::Button::new("Recharger depuis le disque")).clicked() {
                    ui.close_menu();
                    if let Some(p) = self.path.clone() {
                        if !self.dirty() || confirm("Recharger", "Abandonner les modifications non enregistrées ?") {
                            self.reload_keep_view(&p);
                        }
                    }
                }
                if ui.button("Ouvrir l'exemple").clicked() {
                    ui.close_menu();
                    if !self.dirty() || confirm("Exemple", "Abandonner les modifications non enregistrées ?") {
                        self.replace_model(example(), None);
                    }
                }
                ui.separator();
                if ui.button("Enregistrer        Ctrl+S").clicked() {
                    ui.close_menu();
                    self.save(false);
                }
                if ui.button("Enregistrer sous…  Ctrl+Maj+S").clicked() {
                    ui.close_menu();
                    self.save(true);
                }
                ui.separator();
                if ui.button("Rétro-conception depuis un script SQL…").clicked() {
                    ui.close_menu();
                    self.import_sql();
                }
                ui.separator();
                if ui.button("Exporter le MCD en image SVG…").clicked() {
                    ui.close_menu();
                    self.export_svg(ui.ctx(), false);
                }
                if ui.button("Exporter le MLD en image SVG…").clicked() {
                    ui.close_menu();
                    self.export_svg(ui.ctx(), true);
                }
                if ui.button("Exporter le MCD en image PNG…").clicked() {
                    ui.close_menu();
                    self.export_png(ui.ctx(), false);
                }
                if ui.button("Exporter le MLD en image PNG…").clicked() {
                    ui.close_menu();
                    self.export_png(ui.ctx(), true);
                }
                if ui.button("Exporter le MLD (texte)…").clicked() {
                    ui.close_menu();
                    let t = mld::convert(&self.mcd).to_text();
                    self.save_text("Texte", "txt", t);
                }
                if ui.button("Exporter le script SQL…").clicked() {
                    ui.close_menu();
                    let s = sql::generate(&mld::convert(&self.mcd), &self.sql);
                    self.save_text("Script SQL", "sql", s);
                }
                ui.separator();
                if ui.button("Quitter").clicked() {
                    ui.close_menu();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Édition", |ui| {
                if ui.add_enabled(!self.undo.is_empty() || self.mcd != self.committed, egui::Button::new("Annuler   Ctrl+Z")).clicked() {
                    ui.close_menu();
                    self.undo();
                }
                if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Rétablir  Ctrl+Y")).clicked() {
                    ui.close_menu();
                    self.redo();
                }
                ui.separator();
                if ui.add_enabled(!self.sel.is_empty(), egui::Button::new("Supprimer la sélection   Suppr")).clicked() {
                    ui.close_menu();
                    self.delete_selection();
                }
            });
            ui.menu_button("Affichage", |ui| {
                ui.checkbox(&mut self.vopts.show_attrs, "Afficher les attributs");
                ui.checkbox(&mut self.vopts.show_types, "Afficher les types");
                ui.checkbox(&mut self.theme.formes.afficher_grille, "Afficher la grille");
                let mut dark = self.theme.interface.sombre;
                if ui.checkbox(&mut dark, "Mode sombre").changed() {
                    self.toggle_dark(ui.ctx());
                }
                let mut ex = self.expert();
                if ui.checkbox(&mut ex, "Mode expert (options avancées)").changed() {
                    self.set_expert(ex);
                }
                ui.separator();
                if ui.button("Tout voir").clicked() {
                    ui.close_menu();
                    self.fit = 3;
                }
                if ui.button("Zoom 100 %").clicked() {
                    ui.close_menu();
                    self.view_mcd.zoom = 1.0;
                    self.view_mld.zoom = 1.0;
                }
                ui.separator();
                ui.menu_button("Skin", |ui| self.skin_menu(ui));
                if ui.button("Recharger le thème").clicked() {
                    ui.close_menu();
                    self.reload_theme(ui.ctx(), "Thème rechargé.");
                }
                if ui.button("Modifier le thème (theme.toml)").clicked() {
                    ui.close_menu();
                    let _ = Theme::load();
                    open_external(&Theme::path());
                }
            });
            ui.menu_button("Bibliothèque", |ui| {
                let sel_entity = self.sel.iter().find_map(|s| match s {
                    Sel::Entity(id) => self.mcd.entity(*id).cloned(),
                    _ => None,
                });
                if ui.add_enabled(sel_entity.is_some(), egui::Button::new("Ajouter l'entité sélectionnée")).clicked() {
                    ui.close_menu();
                    if let Some(e) = sel_entity {
                        self.library.retain(|x| x.name != e.name);
                        self.library.push(e);
                        self.save_library();
                        self.status = "Entité ajoutée à la bibliothèque.".into();
                    }
                }
                ui.separator();
                if self.library.is_empty() {
                    ui.weak("Bibliothèque vide");
                }
                let mut insert = None;
                let mut remove = None;
                for (i, e) in self.library.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button(format!("Insérer « {} »", e.name)).clicked() {
                            insert = Some(i);
                        }
                        if ui.small_button("🗑").on_hover_text("Retirer de la bibliothèque").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = insert {
                    ui.close_menu();
                    let mut e = self.library[i].clone();
                    e.id = self.mcd.new_id();
                    e.pos = self.view_center();
                    self.sel = vec![Sel::Entity(e.id)];
                    self.mcd.entities.push(e);
                    self.tab = Tab::Mcd;
                }
                if let Some(i) = remove {
                    self.library.remove(i);
                    self.save_library();
                }
            });
            ui.menu_button("Aide", |ui| {
                if ui.button("🎓 Tutoriel pas à pas…").clicked() {
                    ui.close_menu();
                    self.start_tutorial();
                }
                if ui.button("Connecter Claude (MCP)…").clicked() {
                    ui.close_menu();
                    self.show_mcp = true;
                }
                ui.separator();
                ui.label("Molette : défiler · Ctrl+molette : zoom");
                ui.label("Clic droit/milieu glissé : déplacer la vue");
                ui.label("Glisser le fond : sélection rectangulaire · Ctrl+clic : ajouter/retirer");
                ui.label("Ctrl+A : tout sélectionner · Suppr : supprimer · Échap : outil Sélection");
                ui.label("Double-clic sur un lien : point de cassure (double-clic dessus : le retirer)");
                ui.label("Ctrl+Z / Ctrl+Y : annuler / rétablir");
                ui.separator();
                ui.label(format!("Thème : {}", Theme::path().display()));
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (t, l) in [(Tab::Dict, "Dictionnaire"), (Tab::Mcd, "MCD"), (Tab::Mld, "MLD"), (Tab::Sql, "SQL")] {
                ui.selectable_value(&mut self.tab, t, egui::RichText::new(l).strong());
            }
            if self.tab == Tab::Mcd {
                ui.separator();
                for (t, l, h) in Tool::ALL {
                    // Contraintes inter-associations : notion avancée.
                    if t == Tool::Constraint && !self.expert() {
                        continue;
                    }
                    if ui.selectable_label(self.tool == t, l).on_hover_text(h).clicked() {
                        self.tool = t;
                        self.pending = None;
                    }
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (icon, tip) = if self.theme.interface.sombre { ("☀", "Passer en mode clair") } else { ("🌙", "Passer en mode sombre") };
                if ui.button(icon).on_hover_text(tip).clicked() {
                    self.toggle_dark(ui.ctx());
                }
                let errs = self.issues.iter().filter(|i| i.level == Level::Erreur).count();
                let warns = self.issues.len() - errs;
                let (txt, col) = if errs > 0 {
                    (format!("❌ {errs} erreur(s), {warns} avert."), ui.visuals().error_fg_color)
                } else if warns > 0 {
                    (format!("⚠ {warns} avertissement(s)"), ui.visuals().warn_fg_color)
                } else {
                    ("✔ Modèle correct".to_string(), ui.visuals().text_color())
                };
                // Bouton simple (pas de fond « sélectionné ») pour garder la couleur lisible.
                let b = ui.button(egui::RichText::new(txt).color(col));
                if b.on_hover_text("Vérifier le MCD et le MLD (cardinalités, identifiants, noms…)").clicked() {
                    self.show_check = !self.show_check;
                }
                ui.separator();
                // Bascule débutant / expert (affichée de droite à gauche).
                let expert = self.expert();
                if ui
                    .selectable_label(expert, "Expert")
                    .on_hover_text("Toutes les options : historisation, stabilité, conversion MLD,\ncontraintes inter-associations, déclencheurs SQL…")
                    .clicked()
                    && !expert
                {
                    self.set_expert(true);
                }
                if ui
                    .selectable_label(!expert, "Débutant")
                    .on_hover_text("Interface simplifiée : seules les options essentielles sont affichées.\nRien n'est perdu : une option déjà utilisée reste visible.")
                    .clicked()
                    && expert
                {
                    self.set_expert(false);
                }
            });
        });
    }

    pub(crate) fn expert(&self) -> bool {
        self.theme.interface.expert
    }

    fn set_expert(&mut self, on: bool) {
        self.theme.interface.expert = on;
        if !on && self.tool == Tool::Constraint {
            self.tool = Tool::Select;
        }
        self.status = if on {
            "Mode expert : toutes les options sont affichées.".into()
        } else {
            "Mode débutant : options avancées masquées (celles déjà utilisées restent visibles).".into()
        };
        if let Err(e) = self.theme.save_mode() {
            self.status = format!("Mode non mémorisé : {e}");
        }
    }

    fn toggle_dark(&mut self, ctx: &egui::Context) {
        self.theme.interface.sombre = !self.theme.interface.sombre;
        self.theme.apply(ctx);
        if let Err(e) = self.theme.save_mode() {
            self.status = format!("Mode non mémorisé : {e}");
        }
    }

    // ---------- Vue MCD ----------

    fn mcd_canvas(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let m = Self::measure(&ctx);
        let sc = scene::build_mcd(&self.mcd, &self.theme, &self.vopts, &self.sel, &m);
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        self.canvas_rect = rect;
        if self.fit > 0 {
            self.fit -= 1;
            self.view_mcd.fit(rect, sc.bounds());
        }
        self.view_mcd.navigate(ui, &resp);
        let view = self.view_mcd;
        let tol = 6.0 / view.zoom;

        // Ctrl lu au moment de l'appui : le clic n'est validé qu'au relâchement.
        ui.input(|i| {
            for e in &i.events {
                if let egui::Event::PointerButton { button: PointerButton::Primary, pressed: true, modifiers, .. } = e {
                    self.press_ctrl = modifiers.command || modifiers.ctrl;
                }
            }
        });
        let ctrl = self.press_ctrl || ui.input(|i| i.modifiers.command);
        let pointer_world = resp.interact_pointer_pos().map(|p| view.to_world(rect.min, p));

        if resp.drag_started_by(PointerButton::Primary) {
            // Le glisser démarre après quelques pixels : on teste l'objet sous le point d'appui.
            let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            let w = origin.map_or(Pos2::ZERO, |p| view.to_world(rect.min, p));
            let hit = sc.hit(w, tol);
            self.drag = match (self.tool, hit) {
                (Tool::Select, Some(s)) if s.movable() => {
                    if !self.sel.contains(&s) {
                        if !ctrl {
                            self.sel.clear();
                        }
                        self.sel.push(s);
                    }
                    Drag::Move
                }
                (Tool::Select, None) => {
                    if !ctrl {
                        self.sel.clear();
                    }
                    Drag::Band(w, w)
                }
                _ => Drag::Pan,
            };
        }
        if resp.dragged_by(PointerButton::Primary) {
            let d = resp.drag_delta() / view.zoom;
            match &mut self.drag {
                Drag::Move => self.move_selection([d.x, d.y]),
                Drag::Band(_, b) => *b = pointer_world.unwrap_or(*b),
                Drag::Pan => self.view_mcd.pan += resp.drag_delta(),
                _ => {}
            }
        }
        if resp.drag_stopped() {
            if let Drag::Band(a, b) = self.drag {
                for s in sc.select_in(Rect::from_two_pos(a, b)) {
                    if !self.sel.contains(&s) {
                        self.sel.push(s);
                    }
                }
            }
            self.drag = Drag::None;
        }
        if resp.double_clicked() && self.tool == Tool::Select {
            if let Some(w) = pointer_world {
                match sc.hit(w, tol) {
                    Some(Sel::Bend(a, i, k)) => {
                        if let Some(l) = self.mcd.assoc_mut(a).and_then(|x| x.links.get_mut(i)) {
                            if k < l.bends.len() {
                                l.bends.remove(k);
                            }
                        }
                        self.sel = vec![Sel::Link(a, i)];
                    }
                    Some(Sel::Link(a, i)) => {
                        let seg = sc.seg_at(w, tol).map_or(0, |(_, s)| s);
                        if let Some(l) = self.mcd.assoc_mut(a).and_then(|x| x.links.get_mut(i)) {
                            l.bends.insert(seg.min(l.bends.len()), [w.x, w.y]);
                            self.sel = vec![Sel::Bend(a, i, seg.min(l.bends.len() - 1))];
                            self.status = "Point de cassure ajouté : glissez-le ; double-clic dessus pour le retirer.".into();
                        }
                    }
                    _ => {}
                }
            }
        } else if resp.clicked() {
            if let Some(w) = pointer_world {
                self.on_click(sc.hit(w, tol), [w.x, w.y], ctrl);
            }
        }

        canvas::paint(&painter, rect, &self.view_mcd, &sc, &self.theme, &self.skin);
        if let Drag::Band(a, b) = self.drag {
            let r = Rect::from_two_pos(view.to_screen(rect.min, a), view.to_screen(rect.min, b));
            let c = self.theme.c().selection.0;
            painter.rect(r, 0.0, c.gamma_multiply(0.08), Stroke::new(1.0_f32, c));
        }
        if let (Some(pend), Some(hp)) = (self.pending, resp.hover_pos()) {
            if let Some(r) = sc.rect_of(pend) {
                let a = self.view_mcd.to_screen(rect.min, r.center());
                painter.line_segment([a, hp], Stroke::new(1.5_f32, self.theme.c().accent.0));
            }
        }
        if let Some(hp) = resp.hover_pos() {
            let over = sc.hit(self.view_mcd.to_world(rect.min, hp), tol);
            if self.tool == Tool::Select && over.map_or(false, |s| s.movable()) {
                ctx.set_cursor_icon(if self.drag == Drag::Move { CursorIcon::Grabbing } else { CursorIcon::Grab });
            } else if self.tool != Tool::Select {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
        }
        if self.mcd.entities.is_empty() && self.mcd.associations.is_empty() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Modèle vide : outil « Entité » puis clic sur le fond,\nou Fichier > Ouvrir l'exemple",
                FontId::proportional(15.0),
                self.theme.c().texte_secondaire.0,
            );
        }
    }

    fn move_obj(&mut self, s: Sel, d: [f32; 2]) {
        let mv = |p: &mut [f32; 2]| {
            p[0] += d[0];
            p[1] += d[1];
        };
        match s {
            Sel::Entity(id) => {
                if let Some(e) = self.mcd.entity_mut(id) {
                    mv(&mut e.pos)
                }
            }
            Sel::Assoc(id) => {
                if let Some(a) = self.mcd.assoc_mut(id) {
                    mv(&mut a.pos)
                }
            }
            Sel::Inh(id) => {
                if let Some(h) = self.mcd.inheritances.iter_mut().find(|h| h.id == id) {
                    mv(&mut h.pos)
                }
            }
            Sel::Constraint(id) => {
                if let Some(c) = self.mcd.constraints.iter_mut().find(|c| c.id == id) {
                    mv(&mut c.pos)
                }
            }
            Sel::Bend(a, i, k) => {
                if let Some(b) = self.mcd.assoc_mut(a).and_then(|x| x.links.get_mut(i)).and_then(|l| l.bends.get_mut(k)) {
                    mv(b)
                }
            }
            Sel::Link(..) | Sel::Table(_) => {}
        }
    }

    /// Déplace toute la sélection ; en groupe, les points de cassure suivent leur association.
    fn move_selection(&mut self, d: [f32; 2]) {
        let group = self.sel.len() > 1;
        for s in self.sel.clone() {
            self.move_obj(s, d);
            if let (true, Sel::Assoc(a)) = (group, s) {
                if let Some(x) = self.mcd.assoc_mut(a) {
                    for b in x.links.iter_mut().flat_map(|l| l.bends.iter_mut()) {
                        b[0] += d[0];
                        b[1] += d[1];
                    }
                }
            }
        }
    }

    fn on_click(&mut self, hit: Option<Sel>, w: [f32; 2], ctrl: bool) {
        if self.sel.first().copied() != hit {
            self.attr_open = None;
        }
        let constraint = match self.single() {
            Some(Sel::Constraint(k)) => Some(k),
            _ => None,
        };
        match self.tool {
            Tool::Select if ctrl => {
                if let Some(h) = hit {
                    match self.sel.iter().position(|s| *s == h) {
                        Some(i) => {
                            self.sel.remove(i);
                        }
                        None => self.sel.push(h),
                    }
                }
            }
            Tool::Select => self.sel = hit.into_iter().collect(),
            Tool::Entity | Tool::Assoc if hit.is_none() => {
                let id = if self.tool == Tool::Entity {
                    let n = format!("Entité {}", self.mcd.entities.len() + 1);
                    let id = self.mcd.add_entity(&n, w);
                    Sel::Entity(id)
                } else {
                    let n = format!("Association {}", self.mcd.associations.len() + 1);
                    Sel::Assoc(self.mcd.add_assoc(&n, w))
                };
                self.sel = vec![id];
                self.tool = Tool::Select;
            }
            Tool::Entity | Tool::Assoc => self.sel = hit.into_iter().collect(),
            Tool::Link => match (self.pending, hit) {
                (None, Some(s @ (Sel::Entity(_) | Sel::Assoc(_)))) => {
                    self.pending = Some(s);
                    self.status = "Cliquez maintenant sur l'autre extrémité du lien (Échap pour annuler).".into();
                }
                (Some(Sel::Entity(e)), Some(Sel::Assoc(a))) | (Some(Sel::Assoc(a)), Some(Sel::Entity(e))) => {
                    if let Some(x) = self.mcd.assoc_mut(a) {
                        x.links.push(Link { entity: e, ..Default::default() });
                    }
                    self.pending = None;
                    self.sel = vec![Sel::Assoc(a)];
                    self.status = "Lien créé (0,n). Ajustez les cardinalités à droite.".into();
                }
                (Some(Sel::Entity(e1)), Some(Sel::Entity(e2))) => {
                    let (p1, p2) = (self.mcd.entity(e1).map(|e| e.pos), self.mcd.entity(e2).map(|e| e.pos));
                    let pos = match (p1, p2) {
                        (Some(a), Some(b)) if e1 != e2 => [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
                        (Some(a), _) => [a[0], a[1] + 170.0],
                        _ => w,
                    };
                    let n = format!("Association {}", self.mcd.associations.len() + 1);
                    let a = self.mcd.add_assoc(&n, pos);
                    if let Some(x) = self.mcd.assoc_mut(a) {
                        x.links = vec![Link { entity: e1, ..Default::default() }, Link { entity: e2, ..Default::default() }];
                    }
                    self.pending = None;
                    self.sel = vec![Sel::Assoc(a)];
                    self.status = "Association créée entre les deux entités.".into();
                }
                (Some(_), _) => {
                    self.pending = None;
                    self.status = "Un lien relie une entité à une association.".into();
                }
                (None, _) => {}
            },
            Tool::Inherit => match (self.pending, hit) {
                (None, Some(Sel::Entity(p))) => {
                    self.pending = Some(Sel::Entity(p));
                    self.status = "Entité mère choisie : cliquez sur l'entité fille.".into();
                }
                (Some(Sel::Entity(p)), Some(Sel::Entity(c))) if p != c => {
                    let h = self.mcd.add_inheritance(p, c);
                    self.pending = None;
                    self.sel = vec![Sel::Inh(h)];
                    self.status = "Héritage créé.".into();
                }
                _ => self.pending = None,
            },
            Tool::Constraint => match (hit, constraint) {
                (None, _) => {
                    let id = self.mcd.new_id();
                    self.mcd.constraints.push(Constraint { id, pos: w, ..Default::default() });
                    self.sel = vec![Sel::Constraint(id)];
                    self.status = "Contrainte créée : cliquez les associations concernées.".into();
                }
                (Some(Sel::Assoc(a)), Some(k)) => {
                    if let Some(c) = self.mcd.constraints.iter_mut().find(|c| c.id == k) {
                        if let Some(i) = c.targets.iter().position(|t| *t == a) {
                            c.targets.remove(i);
                        } else {
                            c.targets.push(a);
                        }
                    }
                }
                (h, _) => self.sel = h.into_iter().collect(),
            },
        }
    }

    // ---------- Vue MLD ----------

    fn mld_view(&mut self, ui: &mut egui::Ui) {
        let mut model = std::mem::take(&mut self.mld_cache);
        mld::apply_positions(&mut model, &self.mcd);
        self.mld_view_with(ui, &model);
        self.mld_cache = model;
    }

    fn mld_view_with(&mut self, ui: &mut egui::Ui, model: &mld::Mld) {
        egui::Frame::none().inner_margin(egui::Margin::symmetric(10.0, 6.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.mld_text, false, "Schéma");
                ui.selectable_value(&mut self.mld_text, true, "Texte");
                ui.separator();
                if ui.button("Copier le texte").clicked() {
                    ui.output_mut(|o| o.copied_text = model.to_text());
                    self.status = "MLD copié.".into();
                }
                if ui.button("Replacer les tables").on_hover_text("Oublie les positions déplacées à la main").clicked() {
                    self.mcd.mld_pos.clear();
                }
                ui.label(format!("{} table(s)", model.tables.len()));
                if !model.warnings.is_empty() {
                    ui.colored_label(Color32::from_rgb(180, 100, 0), format!("⚠ {} avertissement(s)", model.warnings.len()))
                        .on_hover_text(model.warnings.join("\n"));
                }
            });
        });
        if self.mld_text {
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Frame::none().inner_margin(10.0).show(ui, |ui| {
                    let t = model.to_text();
                    ui.add(egui::TextEdit::multiline(&mut t.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
                });
            });
            return;
        }
        let ctx = ui.ctx().clone();
        let m = Self::measure(&ctx);
        let sc = scene::build_mld(model, &self.theme, None, &m);
        let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = resp.rect;
        if self.fit > 0 {
            self.fit -= 1;
            self.view_mld.fit(rect, sc.bounds());
        }
        self.view_mld.navigate(ui, &resp);
        let view = self.view_mld;
        if resp.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos());
            self.drag = match origin.and_then(|p| sc.hit(view.to_world(rect.min, p), 4.0)) {
                Some(Sel::Table(i)) => Drag::Table(i),
                _ => Drag::Pan,
            };
        }
        if resp.dragged_by(PointerButton::Primary) {
            match self.drag {
                Drag::Table(i) => {
                    let t = &model.tables[i];
                    let d = resp.drag_delta() / view.zoom;
                    let p = self.mcd.mld_pos.entry(t.name.clone()).or_insert(t.pos);
                    p[0] += d.x;
                    p[1] += d.y;
                }
                _ => self.view_mld.pan += resp.drag_delta(),
            }
        }
        if resp.drag_stopped() {
            self.drag = Drag::None;
        }
        canvas::paint(&painter, rect, &self.view_mld, &sc, &self.theme, &self.skin);
    }

    // ---------- Vue SQL ----------

    fn sql_view(&mut self, ui: &mut egui::Ui) {
        let expert = self.expert();
        // En mode débutant : script simple, sans DROP ni contrôle des cardinalités minimales.
        let opts = if expert { self.sql } else { SqlOptions { drop: false, card_min: false, ..self.sql } };
        let script = match &self.sql_cache {
            Some((o, s)) if *o == opts => s.clone(),
            _ => {
                let s = sql::generate(&self.mld_cache, &opts);
                self.sql_cache = Some((opts, s.clone()));
                s
            }
        };
        egui::Frame::none().inner_margin(10.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("SGBD");
                egui::ComboBox::from_id_salt("dialecte").selected_text(self.sql.dialect.label()).show_ui(ui, |ui| {
                    for d in Dialect::ALL {
                        ui.selectable_value(&mut self.sql.dialect, d, d.label());
                    }
                });
                if expert {
                    ui.checkbox(&mut self.sql.drop, "Supprimer les tables existantes (DROP)");
                    ui.checkbox(&mut self.sql.card_min, "Cardinalités minimales").on_hover_text(
                        "Contrôle des minimums (1,n, 2,5…) : vues listant les infractions,\n\
                         et déclencheurs différés au COMMIT sous PostgreSQL.",
                    );
                }
                ui.separator();
                if ui.button("Copier").clicked() {
                    ui.output_mut(|o| o.copied_text = script.clone());
                    self.status = "Script SQL copié.".into();
                }
                if ui.button("Enregistrer…").clicked() {
                    self.save_text("Script SQL", "sql", script.clone());
                }
            });
            ui.add_space(6.0);
            egui::ScrollArea::both().show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut script.as_str())
                        .font(egui::TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .code_editor(),
                );
            });
        });
    }

    fn mcp_window(&mut self, ctx: &egui::Context) {
        if !self.show_mcp {
            return;
        }
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_else(|_| "rmerise.exe".into());
        let cli = format!("claude mcp add rmerise -- \"{exe}\" --mcp");
        let desktop = serde_json::to_string_pretty(&serde_json::json!({
            "mcpServers": {"rmerise": {"command": exe, "args": ["--mcp"]}}
        }))
        .unwrap_or_default();
        let mut open = true;
        egui::Window::new("Connecter Claude (MCP)").open(&mut open).collapsible(false).default_width(520.0).show(ctx, |ui| {
            ui.label(
                "Rmerise peut être piloté par Claude (ou tout client MCP) : lire et modifier vos modèles, \
                 les vérifier, générer le MLD et le SQL.",
            );
            ui.add_space(6.0);
            ui.strong("Claude Code — dans un terminal :");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut cli.as_str()).font(egui::TextStyle::Monospace).desired_width(430.0));
                if ui.button("Copier").clicked() {
                    ui.output_mut(|o| o.copied_text = cli.clone());
                }
            });
            ui.add_space(6.0);
            ui.strong("Claude Desktop — dans claude_desktop_config.json :");
            ui.add(egui::TextEdit::multiline(&mut desktop.as_str()).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY));
            if ui.button("Copier").clicked() {
                ui.output_mut(|o| o.copied_text = desktop.clone());
            }
            ui.add_space(6.0);
            ui.weak(
                "Claude travaille sur le fichier .rmerise : enregistrez votre modèle et donnez-lui son chemin. \
                 Cette fenêtre recharge le fichier dès qu'il est modifié (si vous n'avez pas de modifications \
                 en cours). Gardez l'exécutable au même endroit, sinon refaites la commande.",
            );
        });
        self.show_mcp = open;
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let file = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let t = format!(
            "{}{} — Rmerise",
            file.unwrap_or_else(|| self.model_name().to_string()),
            if self.dirty() { " •" } else { "" }
        );
        if t != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone()));
            self.title = t;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.dirty() {
            if confirm("Quitter", "Des modifications ne sont pas enregistrées. Quitter quand même ?") {
                self.allow_close = true;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        self.shortcuts(ctx);
        self.refresh_derived();

        egui::TopBottomPanel::top("menu").show(ctx, |ui| self.menu(ui));
        egui::TopBottomPanel::top("outils").show(ctx, |ui| {
            ui.add_space(3.0);
            self.toolbar(ui);
            ui.add_space(1.0);
        });
        egui::TopBottomPanel::bottom("etat").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let z = if self.tab == Tab::Mld { self.view_mld.zoom } else { self.view_mcd.zoom };
                    ui.weak(format!("{:.0} %", z * 100.0));
                });
            });
        });
        if self.show_check {
            egui::TopBottomPanel::bottom("verification").resizable(true).default_height(150.0).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Vérification du modèle");
                    ui.weak("— cliquez une ligne pour sélectionner l'objet");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✖").on_hover_text("Fermer").clicked() {
                            self.show_check = false;
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if self.issues.is_empty() {
                        ui.label("✔ Aucun problème détecté.");
                    }
                    let mut pick = None;
                    for i in &self.issues {
                        ui.horizontal(|ui| {
                            let (ic, c) = match i.level {
                                Level::Erreur => ("❌", ui.visuals().error_fg_color),
                                Level::Avertissement => ("⚠", ui.visuals().warn_fg_color),
                            };
                            ui.label(egui::RichText::new(ic).color(c));
                            let r = ui.add(egui::Label::new(&i.msg).sense(egui::Sense::click()));
                            if i.target.is_some() && r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                pick = i.target;
                            }
                        });
                    }
                    if let Some(t) = pick {
                        self.tab = Tab::Mcd;
                        self.sel = vec![t];
                    }
                });
            });
        }
        if self.tab == Tab::Mcd {
            let mut frame = egui::Frame::side_top_panel(&ctx.style());
            if let Some(c) = crate::skin::panel_color(&self.theme.skin) {
                frame = frame.fill(c);
            }
            egui::SidePanel::right("inspecteur")
                .resizable(true)
                .default_width(self.theme.interface.largeur_panneau)
                .frame(frame)
                .show(ctx, |ui| {
                    if let Some(t) = &self.skin.panneau {
                        crate::skin::draw_image(ui.painter(), ui.clip_rect(), t, "couvrir", self.theme.skin.panneau_opacite);
                    }
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.add_space(6.0);
                        self.inspector(ui);
                    });
                });
        }
        egui::CentralPanel::default().frame(egui::Frame::none().fill(self.theme.c().panneau.0)).show(ctx, |ui| {
            // MCD / MLD : le canevas dessine lui-même le skin sous la grille.
            let flat = matches!(self.tab, Tab::Sql | Tab::Dict);
            let area = ui.max_rect();
            if flat {
                crate::skin::draw_back(ui.painter(), area, &self.theme.skin, &self.skin);
            }
            match self.tab {
                Tab::Mcd => self.mcd_canvas(ui),
                Tab::Mld => self.mld_view(ui),
                Tab::Sql => self.sql_view(ui),
                Tab::Dict => self.dictionary_view(ui),
            }
            if flat && self.theme.skin.sticker_devant {
                crate::skin::draw_sticker(ui.painter(), area, &self.theme.skin, &self.skin);
            }
        });

        self.tutorial_window(ctx);
        self.mcp_window(ctx);
        if self.last_poll.elapsed() >= Duration::from_secs(1) {
            self.last_poll = Instant::now();
            self.poll_file();
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        self.commit(ctx);
        self.update_title(ctx);
    }
}
