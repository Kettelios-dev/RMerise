//! Thème : lu depuis `theme.toml` à côté de l'exécutable (créé au premier lancement).

use eframe::egui::{self, Color32, Rounding, TextStyle};
use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Couleur(pub Color32);

impl Serialize for Couleur {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let [r, g, b, a] = self.0.to_srgba_unmultiplied();
        let hex = if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") };
        s.serialize_str(&hex)
    }
}

impl<'de> Deserialize<'de> for Couleur {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        parse_hex(&s).map(Couleur).ok_or_else(|| D::Error::custom(format!("couleur invalide : {s}")))
    }
}

pub(crate) fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().trim_start_matches('#');
    let v = |i: usize| -> Option<u8> { u8::from_str_radix(h.get(i..i + 2)?, 16).ok() };
    match h.len() {
        6 => Some(Color32::from_rgb(v(0)?, v(2)?, v(4)?)),
        8 => Some(Color32::from_rgba_unmultiplied(v(0)?, v(2)?, v(4)?, v(6)?)),
        _ => None,
    }
}

fn c(s: &str) -> Couleur {
    Couleur(parse_hex(s).unwrap_or(Color32::RED))
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Couleurs {
    pub fond: Couleur,
    pub grille: Couleur,
    pub texte: Couleur,
    pub texte_secondaire: Couleur,
    pub entite_fond: Couleur,
    pub entite_entete: Couleur,
    pub entite_bord: Couleur,
    pub association_fond: Couleur,
    pub association_bord: Couleur,
    pub lien: Couleur,
    pub cardinalite: Couleur,
    pub heritage: Couleur,
    pub contrainte: Couleur,
    pub table_fond: Couleur,
    pub table_entete: Couleur,
    pub table_bord: Couleur,
    pub selection: Couleur,
    pub accent: Couleur,
    pub panneau: Couleur,
    pub champ: Couleur,
    pub bordure_interface: Couleur,
}

impl Default for Couleurs {
    fn default() -> Self {
        Couleurs {
            fond: c("#f6f6f4"),
            grille: c("#e8e8e4"),
            texte: c("#1d1f23"),
            texte_secondaire: c("#6a6f77"),
            entite_fond: c("#ffffff"),
            entite_entete: c("#f1f2f4"),
            entite_bord: c("#2b2f36"),
            association_fond: c("#ffffff"),
            association_bord: c("#2b2f36"),
            lien: c("#4a4f57"),
            cardinalite: c("#1d1f23"),
            heritage: c("#2b2f36"),
            contrainte: c("#7a7f87"),
            table_fond: c("#ffffff"),
            table_entete: c("#f1f2f4"),
            table_bord: c("#2b2f36"),
            selection: c("#2563eb"),
            accent: c("#2563eb"),
            panneau: c("#fbfbfa"),
            champ: c("#ffffff"),
            bordure_interface: c("#dcdcd8"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Formes {
    pub taille_police: f32,
    pub interligne: f32,
    pub marge: f32,
    pub largeur_min: f32,
    pub epaisseur_trait: f32,
    pub arrondi_entite: f32,
    pub arrondi_association: f32,
    pub arrondi_table: f32,
    pub afficher_grille: bool,
    pub pas_grille: f32,
}

impl Default for Formes {
    fn default() -> Self {
        Formes {
            taille_police: 13.0,
            interligne: 1.45,
            marge: 9.0,
            largeur_min: 120.0,
            epaisseur_trait: 1.2,
            arrondi_entite: 4.0,
            arrondi_association: 16.0,
            arrondi_table: 3.0,
            afficher_grille: true,
            pas_grille: 20.0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Interface {
    /// Mode sombre au démarrage (basculable par le bouton ☀/☾ de la barre d'outils).
    pub sombre: bool,
    /// Mode expert : affiche les options avancées (historisation, conversion MLD, stabilité…).
    pub expert: bool,
    /// Le tutoriel a été proposé (on ne le repropose plus au démarrage).
    pub tutoriel_vu: bool,
    pub taille_police: f32,
    pub arrondi: f32,
    pub largeur_panneau: f32,
}

impl Default for Interface {
    fn default() -> Self {
        Interface { sombre: false, expert: false, tutoriel_vu: false, taille_police: 14.0, arrondi: 4.0, largeur_panneau: 360.0 }
    }
}

impl Couleurs {
    pub fn sombre() -> Self {
        Couleurs {
            fond: c("#1b1d21"),
            grille: c("#25282d"),
            texte: c("#e6e8eb"),
            texte_secondaire: c("#9aa0a8"),
            entite_fond: c("#24272c"),
            entite_entete: c("#2f333a"),
            entite_bord: c("#8b929c"),
            association_fond: c("#24272c"),
            association_bord: c("#8b929c"),
            lien: c("#8b929c"),
            cardinalite: c("#e6e8eb"),
            heritage: c("#8b929c"),
            contrainte: c("#7d838c"),
            table_fond: c("#24272c"),
            table_entete: c("#2f333a"),
            table_bord: c("#8b929c"),
            selection: c("#5b9cff"),
            accent: c("#5b9cff"),
            panneau: c("#202227"),
            champ: c("#17191c"),
            bordure_interface: c("#34383e"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Theme {
    /// Palette du mode clair.
    pub couleurs: Couleurs,
    /// Palette du mode sombre (utilisée quand `interface.sombre = true`).
    pub couleurs_sombres: Couleurs,
    pub formes: Formes,
    pub interface: Interface,
    /// Image de fond, sticker, panneau de droite.
    pub skin: crate::skin::Skin,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            couleurs: Couleurs::default(),
            couleurs_sombres: Couleurs::sombre(),
            formes: Formes::default(),
            interface: Interface::default(),
            skin: crate::skin::Skin::default(),
        }
    }
}

const HEADER: &str = "\
# Thème de Rmerise.
# Modifiez ce fichier puis « Affichage > Recharger le thème » (pas besoin de redémarrer).
# Couleurs au format \"#rrggbb\" ou \"#rrggbbaa\". Supprimez le fichier pour revenir au thème par défaut.
# Une clé absente reprend sa valeur par défaut.
";

/// Mode d'emploi de la section [skin], écrit juste au-dessus d'elle.
const SKIN_HELP: &str = "\
# --- Skin -----------------------------------------------------------------
# Raccourci : fichier = \"skins/skyrim/skin.toml\" (ou miku, sylphie) charge un skin tout prêt
# et remplace les autres clés ; laisser \"\" pour régler à la main ci-dessous.
# Images png / jpg / webp / gif ; chemin absolu ou relatif au dossier de Rmerise
# (ex. \"skins/fond.jpg\"). Laisser \"\" pour désactiver.
# fond_ajustement : couvrir | contenir | centre | mosaique
# sticker_position : bas-droite | bas-gauche | haut-droite | haut-gauche
# sticker_devant = true : le sticker passe devant le schéma (sinon derrière)
# panneau_couleur : \"#rrggbb\" pour le panneau de droite (\"\" = couleur du thème)
# Les opacités vont de 0 (invisible) à 1 (opaque). Les images n'apparaissent pas dans les exports.
";

/// Remplace (ou ajoute) des clés d'une section de theme.toml sans toucher au reste ni aux commentaires.
fn set_keys(section: &str, vals: &[(&str, String)]) -> Result<(), String> {
    let p = Theme::path();
    let s = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
    std::fs::write(&p, set_keys_text(&s, section, vals)).map_err(|e| e.to_string())
}

fn set_keys_text(s: &str, section: &str, vals: &[(&str, String)]) -> String {
    let mut lines: Vec<String> = s.lines().map(String::from).collect();
    let head = format!("[{section}]");
    if !lines.iter().any(|l| l.trim() == head) {
        lines.push(head.clone());
    }
    for (key, val) in vals {
        let line = format!("{key} = {val}");
        let start = lines.iter().position(|l| l.trim() == head).unwrap() + 1;
        let end = lines[start..].iter().position(|l| l.trim_start().starts_with('[')).map_or(lines.len(), |i| start + i);
        let is_key = |l: &String| l.split('=').next().map_or(false, |k| k.trim() == *key);
        match lines[start..end].iter().position(is_key) {
            Some(i) => lines[start + i] = line,
            None => lines.insert(start, line),
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
#[test]
fn cles_par_section() {
    let s = "# c\n[interface]\nexpert = true\n[skin]\n# aide\nfond_image = \"\"\n";
    let t = set_keys_text(s, "skin", &[("fichier", format!("{:?}", "skins/miku/skin.toml"))]);
    assert!(t.contains("[skin]\nfichier = \"skins/miku/skin.toml\"\n# aide"), "{t}");
    let t2 = set_keys_text(&t, "skin", &[("fichier", "\"\"".into())]);
    assert_eq!(t2.matches("fichier").count(), 1);
    assert!(t2.contains("fichier = \"\""));
    // une clé homonyme d'une autre section n'est pas touchée
    let t3 = set_keys_text(s, "interface", &[("fond_image", "1".into())]);
    assert!(t3.contains("[interface]\nfond_image = 1\nexpert") && t3.contains("fond_image = \"\""), "{t3}");
    assert!(set_keys_text("", "skin", &[("fichier", "\"x\"".into())]).contains("[skin]\nfichier"));
    toml::from_str::<Theme>(&t2).unwrap();
}

/// Dossier de l'exécutable ; sur macOS, les ressources d'un .app sont dans Contents/Resources.
fn install_dir() -> PathBuf {
    let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_else(|| PathBuf::from("."));
    let res = exe.join("../Resources");
    if res.join("skins").is_dir() {
        res
    } else {
        exe
    }
}

/// Dossier des données (theme.toml, skins, bibliothèque).
/// Version portable (zip) : à côté de l'exécutable. Installée dans un dossier protégé
/// (Program Files, /usr, .app) : dossier de l'utilisateur, où l'on recopie les skins fournis.
pub fn data_dir() -> PathBuf {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let inst = install_dir();
        let in_bundle = inst.to_string_lossy().contains(".app/Contents");
        if !in_bundle && writable(&inst) {
            return inst;
        }
        let home = |v: &str| std::env::var_os(v).map(PathBuf::from);
        let dir = if cfg!(windows) {
            home("APPDATA").map(|d| d.join("Rmerise"))
        } else if cfg!(target_os = "macos") {
            home("HOME").map(|d| d.join("Library/Application Support/Rmerise"))
        } else {
            home("XDG_CONFIG_HOME").or_else(|| home("HOME").map(|h| h.join(".config"))).map(|d| d.join("rmerise"))
        };
        let Some(dir) = dir else { return inst };
        let _ = std::fs::create_dir_all(&dir);
        if !dir.join("skins").exists() {
            let _ = copy_dir(&inst.join("skins"), &dir.join("skins"));
        }
        dir
    })
    .clone()
}

fn writable(dir: &std::path::Path) -> bool {
    let probe = dir.join(".rmerise_ecriture");
    let ok = std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(&probe);
    ok
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()))?;
        } else {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}

impl Theme {
    pub fn path() -> PathBuf {
        data_dir().join("theme.toml")
    }

    /// Charge le thème ; renvoie aussi un message d'erreur éventuel.
    pub fn load() -> (Theme, Option<String>) {
        let p = Self::path();
        match std::fs::read_to_string(&p) {
            Ok(s) => match toml::from_str::<Theme>(s.trim_start_matches('\u{feff}')) {
                Ok(t) => {
                    // Ancien fichier sans palette sombre : on l'ajoute pour qu'elle soit modifiable.
                    // Ancien fichier : on ajoute les sections manquantes pour qu'elles soient modifiables.
                    let mut extra = String::new();
                    if !s.contains("[couleurs_sombres]") {
                        #[derive(Serialize)]
                        struct Sombre<'a> {
                            couleurs_sombres: &'a Couleurs,
                        }
                        extra += &toml::to_string_pretty(&Sombre { couleurs_sombres: &t.couleurs_sombres }).unwrap_or_default();
                    }
                    if !s.contains("[skin]") {
                        #[derive(Serialize)]
                        struct S<'a> {
                            skin: &'a crate::skin::Skin,
                        }
                        extra += &format!("\n{SKIN_HELP}{}", toml::to_string_pretty(&S { skin: &t.skin }).unwrap_or_default());
                    }
                    if !extra.is_empty() {
                        let _ = std::fs::write(&p, format!("{}\n{extra}", s.trim_end()));
                    }
                    (t, None)
                }
                Err(e) => (Theme::default(), Some(format!("theme.toml invalide, thème par défaut utilisé : {e}"))),
            },
            Err(_) => {
                let t = Theme::default();
                let body = toml::to_string_pretty(&t).unwrap_or_default().replace("[skin]", &format!("{SKIN_HELP}[skin]"));
                let _ = std::fs::write(&p, format!("{HEADER}\n{body}"));
                (t, None)
            }
        }
    }

    /// Palette active.
    pub fn c(&self) -> &Couleurs {
        if self.interface.sombre {
            &self.couleurs_sombres
        } else {
            &self.couleurs
        }
    }

    /// Enregistre les modes (sombre, expert) dans theme.toml sans toucher au reste du fichier.
    pub fn save_mode(&self) -> Result<(), String> {
        let i = &self.interface;
        let vals = [("sombre", i.sombre), ("expert", i.expert), ("tutoriel_vu", i.tutoriel_vu)].map(|(k, v)| (k, v.to_string()));
        set_keys("interface", &vals)
    }

    /// Mémorise le skin choisi (`fichier` de la section [skin]) ; "" = réglages manuels.
    pub fn save_skin(fichier: &str) -> Result<(), String> {
        set_keys("skin", &[("fichier", format!("{fichier:?}"))])
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let k = self.c();
        let i = &self.interface;
        let mut style = (*ctx.style()).clone();
        let mut v = if i.sombre { egui::Visuals::dark() } else { egui::Visuals::light() };
        v.panel_fill = k.panneau.0;
        v.window_fill = k.panneau.0;
        v.faint_bg_color = k.fond.0;
        v.extreme_bg_color = k.champ.0;
        v.override_text_color = Some(k.texte.0);
        v.hyperlink_color = k.accent.0;
        v.selection.bg_fill = k.accent.0.gamma_multiply(0.25);
        v.selection.stroke.color = k.accent.0;
        v.window_stroke.color = k.bordure_interface.0;
        v.widgets.noninteractive.bg_stroke.color = k.bordure_interface.0;
        v.window_shadow = egui::epaint::Shadow::NONE;
        v.popup_shadow = egui::epaint::Shadow::NONE;
        let r = Rounding::same(i.arrondi);
        v.window_rounding = r;
        v.menu_rounding = r;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.rounding = r;
        }
        style.visuals = v;
        let base = i.taille_police;
        for (ts, font) in style.text_styles.iter_mut() {
            font.size = match ts {
                TextStyle::Heading => base * 1.3,
                TextStyle::Small => base * 0.8,
                TextStyle::Monospace => base * 0.95,
                _ => base,
            };
        }
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        ctx.set_style(style);
    }
}
