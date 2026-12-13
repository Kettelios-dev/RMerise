//! Habillage : image de fond, « sticker » et image / couleur du panneau de droite.
//! Tout se règle dans la section [skin] de theme.toml (chemins relatifs au dossier de l'exécutable).

use crate::theme::data_dir;
use eframe::egui::{self, pos2, vec2, Color32, Painter, Rect, TextureHandle, TextureOptions};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Skin {
    /// Skin tout prêt à charger (ex. « skins/skyrim/skin.toml ») ; il remplace les clés ci-dessous.
    pub fichier: String,
    /// Image derrière le MCD / MLD (png, jpg, webp, gif). Vide = aucune.
    pub fond_image: String,
    /// 0 = invisible, 1 = opaque.
    pub fond_opacite: f32,
    /// « couvrir », « contenir », « centre » ou « mosaique ».
    pub fond_ajustement: String,
    /// Petite image posée dans un coin (personnage, logo…). Vide = aucune.
    pub sticker_image: String,
    /// Hauteur affichée en pixels.
    pub sticker_hauteur: f32,
    /// « bas-droite », « bas-gauche », « haut-droite » ou « haut-gauche ».
    pub sticker_position: String,
    pub sticker_opacite: f32,
    pub sticker_marge: f32,
    /// true : le sticker passe devant le schéma ; false : derrière.
    pub sticker_devant: bool,
    /// Image du panneau de droite (inspecteur). Vide = aucune.
    pub panneau_image: String,
    pub panneau_opacite: f32,
    /// Couleur du panneau de droite, ex. « #20242c ». Vide = couleur du thème.
    pub panneau_couleur: String,
}

impl Default for Skin {
    fn default() -> Self {
        Skin {
            fichier: String::new(),
            fond_image: String::new(),
            fond_opacite: 0.25,
            fond_ajustement: "couvrir".into(),
            sticker_image: String::new(),
            sticker_hauteur: 260.0,
            sticker_position: "bas-droite".into(),
            sticker_opacite: 1.0,
            sticker_marge: 12.0,
            sticker_devant: false,
            panneau_image: String::new(),
            panneau_opacite: 0.25,
            panneau_couleur: String::new(),
        }
    }
}

/// Images chargées en textures.
#[derive(Default)]
pub struct Loaded {
    pub fond: Option<TextureHandle>,
    pub sticker: Option<TextureHandle>,
    pub panneau: Option<TextureHandle>,
}

fn resolve(p: &str) -> PathBuf {
    let p = PathBuf::from(p.trim().trim_matches('"'));
    if p.is_absolute() {
        p
    } else {
        data_dir().join(p)
    }
}

fn texture(ctx: &egui::Context, name: &str, path: &str, errors: &mut Vec<String>) -> Option<TextureHandle> {
    if path.trim().is_empty() {
        return None;
    }
    let full = resolve(path);
    let img = match image::open(&full) {
        Ok(i) => i,
        Err(e) => {
            errors.push(format!("{name} : {} ({e})", full.display()));
            return None;
        }
    };
    // Limite des cartes graphiques : on réduit les très grandes images.
    let img = if img.width().max(img.height()) > 4096 { img.thumbnail(4096, 4096) } else { img };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(name, ci, TextureOptions::LINEAR))
}

impl Skin {
    /// Remplace ce skin par celui du fichier `fichier` ; ses images sont relatives à son dossier.
    fn load_file(&mut self) -> Result<(), String> {
        if self.fichier.trim().is_empty() {
            return Ok(());
        }
        let path = resolve(&self.fichier);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{} ({e})", path.display()))?;
        let mut s: Skin = toml::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("{} : {e}", path.display()))?;
        let dir = path.parent().unwrap_or(&path);
        for p in [&mut s.fond_image, &mut s.sticker_image, &mut s.panneau_image] {
            if !p.trim().is_empty() && PathBuf::from(p.trim()).is_relative() {
                *p = dir.join(p.trim()).to_string_lossy().into_owned();
            }
        }
        s.fichier = std::mem::take(&mut self.fichier);
        *self = s;
        Ok(())
    }
}

impl Loaded {
    /// Charge le fichier de skin éventuel puis ses images ; renvoie un message en cas de problème.
    pub fn load(ctx: &egui::Context, s: &mut Skin) -> (Loaded, Option<String>) {
        let mut errors = vec![];
        if let Err(e) = s.load_file() {
            errors.push(format!("fichier {e}"));
        }
        let l = Loaded {
            fond: texture(ctx, "skin_fond", &s.fond_image, &mut errors),
            sticker: texture(ctx, "skin_sticker", &s.sticker_image, &mut errors),
            panneau: texture(ctx, "skin_panneau", &s.panneau_image, &mut errors),
        };
        let msg = (!errors.is_empty()).then(|| format!("Skin : image illisible — {}", errors.join(" ; ")));
        (l, msg)
    }
}

fn tint(opacity: f32) -> Color32 {
    // Prémultiplié en espace sRGB : from_white_alpha passerait par le linéaire (0,14 s'afficherait ≈ 0,4).
    let a = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_premultiplied(a, a, a, a)
}

const UV: Rect = Rect { min: egui::Pos2::ZERO, max: pos2(1.0, 1.0) };

/// Dessine `tex` dans `area` selon le mode d'ajustement.
pub fn draw_image(painter: &Painter, area: Rect, tex: &TextureHandle, mode: &str, opacity: f32) {
    let img = tex.size_vec2();
    if img.x <= 0.0 || img.y <= 0.0 || opacity <= 0.0 {
        return;
    }
    let p = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    let t = tint(opacity);
    match mode.trim().to_lowercase().as_str() {
        "mosaique" | "mosaïque" => {
            let (nx, ny) = ((area.width() / img.x).ceil() as i32, (area.height() / img.y).ceil() as i32);
            if nx * ny > 2000 {
                return; // image minuscule : on évite des milliers de tuiles
            }
            for i in 0..nx {
                for j in 0..ny {
                    let r = Rect::from_min_size(area.min + vec2(i as f32 * img.x, j as f32 * img.y), img);
                    p.image(tex.id(), r, UV, t);
                }
            }
        }
        m => {
            let scale = match m {
                "contenir" => (area.width() / img.x).min(area.height() / img.y),
                "centre" | "centrer" => 1.0,
                _ => (area.width() / img.x).max(area.height() / img.y), // couvrir
            };
            p.image(tex.id(), Rect::from_center_size(area.center(), img * scale), UV, t);
        }
    }
}

/// Fond puis sticker (s'il est « derrière ») d'une zone de travail.
pub fn draw_back(painter: &Painter, area: Rect, s: &Skin, l: &Loaded) {
    if let Some(t) = &l.fond {
        draw_image(painter, area, t, &s.fond_ajustement, s.fond_opacite);
    }
    if !s.sticker_devant {
        draw_sticker(painter, area, s, l);
    }
}

pub fn draw_sticker(painter: &Painter, area: Rect, s: &Skin, l: &Loaded) {
    let Some(t) = &l.sticker else { return };
    let img = t.size_vec2();
    if img.y <= 0.0 {
        return;
    }
    let h = s.sticker_hauteur.min(area.height() - 2.0 * s.sticker_marge).max(16.0);
    let size = vec2(img.x * h / img.y, h);
    let m = s.sticker_marge;
    let pos = match s.sticker_position.trim().to_lowercase().as_str() {
        "haut-gauche" => area.left_top() + vec2(m, m),
        "haut-droite" => pos2(area.right() - m - size.x, area.top() + m),
        "bas-gauche" => pos2(area.left() + m, area.bottom() - m - size.y),
        _ => area.right_bottom() - vec2(m, m) - size,
    };
    painter.with_clip_rect(area).image(t.id(), Rect::from_min_size(pos, size), UV, tint(s.sticker_opacite));
}

/// Dossier des skins : un sous-dossier par skin, avec son `skin.toml` et ses images.
pub fn skins_dir() -> PathBuf {
    data_dir().join("skins")
}

/// Noms des skins disponibles (sous-dossiers de skins/ qui contiennent un skin.toml), triés.
pub fn list() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(skins_dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("skin.toml").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v
}

/// Valeur de `fichier` pour le skin `name`.
pub fn file_for(name: &str) -> String {
    format!("skins/{name}/skin.toml")
}

/// Crée skins/mon_skin[_N]/skin.toml, un modèle commenté à compléter ; renvoie son dossier.
pub fn create_template() -> Result<PathBuf, String> {
    let base = skins_dir();
    let dir = (1..)
        .map(|i| base.join(if i == 1 { "mon_skin".to_string() } else { format!("mon_skin_{i}") }))
        .find(|d| !d.exists())
        .unwrap();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let body: String = toml::to_string_pretty(&Skin::default())
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with("fichier"))
        .map(|l| format!("{l}\n"))
        .collect();
    let text = format!(
        "# Mon skin : déposez vos images (png, jpg, webp, gif) dans ce dossier et écrivez leurs noms ci-dessous,\n\
         # ex. fond_image = \"fond.jpg\". Renommez le dossier pour changer le nom du skin.\n\
         # Puis Affichage > Skin > (ce dossier). Voir theme.toml pour le détail des options.\n{body}"
    );
    std::fs::write(dir.join("skin.toml"), text).map_err(|e| e.to_string())?;
    Ok(dir)
}

pub fn panel_color(s: &Skin) -> Option<Color32> {
    crate::theme::parse_hex(&s.panneau_couleur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_dans_theme_toml() {
        // Section partielle : les clés absentes reprennent leur valeur par défaut.
        let t: crate::theme::Theme = toml::from_str("[skin]\nsticker_image = \"skins/perso.png\"\npanneau_couleur = \"#112233\"\n").unwrap();
        assert_eq!(t.skin.sticker_image, "skins/perso.png");
        assert_eq!(t.skin.sticker_position, "bas-droite");
        assert_eq!(panel_color(&t.skin), Some(Color32::from_rgb(0x11, 0x22, 0x33)));
        assert_eq!(panel_color(&Skin::default()), None);
        assert!(resolve("skins/a.png").starts_with(data_dir()));

        // Skin chargé depuis un fichier : images relatives au dossier du fichier.
        let dir = std::env::temp_dir().join("rmerise_skin_test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("skin.toml"), "sticker_image = \"perso.png\"\nsticker_hauteur = 99.0\n").unwrap();
        let mut s = Skin { fichier: dir.join("skin.toml").to_string_lossy().into_owned(), ..Skin::default() };
        s.load_file().unwrap();
        assert_eq!(PathBuf::from(&s.sticker_image), dir.join("perso.png"));
        assert_eq!(s.sticker_hauteur, 99.0);
        assert_eq!(s.fond_opacite, Skin::default().fond_opacite);

        // Le modèle de skin perso se relit sans erreur.
        let t: Skin = toml::from_str(&std::fs::read_to_string(dir.join("skin.toml")).unwrap()).unwrap();
        assert_eq!(t.sticker_hauteur, 99.0);
        let tpl = toml::to_string_pretty(&Skin::default()).unwrap();
        assert_eq!(toml::from_str::<Skin>(&tpl).unwrap(), Skin::default());
    }
}
