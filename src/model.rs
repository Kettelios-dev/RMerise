//! Modèle conceptuel de données (MCD) : entités, associations, liens, héritages, contraintes.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Types proposés dans l'éditeur (la saisie reste libre dans le fichier).
pub const TYPES: &[&str] = &[
    "INT", "BIGINT", "SMALLINT", "TINYINT", "DECIMAL", "FLOAT", "DOUBLE", "VARCHAR", "CHAR",
    "TEXT", "DATE", "TIME", "DATETIME", "TIMESTAMP", "BOOLEAN", "BLOB",
];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Attribute {
    pub name: String,
    pub typ: String,
    pub size: String,
    pub identifier: bool,
    pub unique: bool,
    pub not_null: bool,
    pub unsigned: bool,
    pub auto_increment: bool,
    pub historized: bool,
    pub default: String,
    pub comment: String,
}

impl Default for Attribute {
    fn default() -> Self {
        Self {
            name: "attribut".into(),
            typ: "VARCHAR".into(),
            size: "50".into(),
            identifier: false,
            unique: false,
            not_null: false,
            unsigned: false,
            auto_increment: false,
            historized: false,
            default: String::new(),
            comment: String::new(),
        }
    }
}

impl Attribute {
    pub fn new(name: &str, typ: &str, size: &str) -> Self {
        Self { name: name.into(), typ: typ.into(), size: size.into(), ..Default::default() }
    }
    pub fn id(name: &str) -> Self {
        Self { identifier: true, auto_increment: true, ..Self::new(name, "INT", "") }
    }
    pub fn type_label(&self) -> String {
        if self.size.trim().is_empty() {
            self.typ.clone()
        } else {
            format!("{}({})", self.typ, self.size.trim())
        }
    }
}

/// Cardinalité min,max ; `max == None` signifie « n ».
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Card {
    pub min: u32,
    pub max: Option<u32>,
}

impl Default for Card {
    fn default() -> Self {
        Card { min: 0, max: None }
    }
}

impl Card {
    pub const PRESETS: [Card; 4] = [
        Card { min: 0, max: Some(1) },
        Card { min: 1, max: Some(1) },
        Card { min: 0, max: None },
        Card { min: 1, max: None },
    ];
    pub const fn new(min: u32, max: Option<u32>) -> Self {
        Card { min, max }
    }
    pub fn is_many(&self) -> bool {
        self.max.map_or(true, |m| m > 1)
    }
    pub fn label(&self) -> String {
        format!("{},{}", self.min, self.max.map_or("n".to_string(), |m| m.to_string()))
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stability {
    #[default]
    Aucune,
    Verrouillee,
    Definitive,
}

impl Stability {
    pub const ALL: [Stability; 3] = [Stability::Aucune, Stability::Verrouillee, Stability::Definitive];
    pub fn label(self) -> &'static str {
        match self {
            Stability::Aucune => "Aucune",
            Stability::Verrouillee => "Verrouillée",
            Stability::Definitive => "Définitive",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Link {
    pub entity: u32,
    pub card: Card,
    pub role: String,
    /// Identification relative : l'entité est identifiée à travers ce lien (1,1).
    pub relative: bool,
    pub stability: Stability,
    /// Points de cassure, dans l'ordre association → entité.
    pub bends: Vec<[f32; 2]>,
}

/// Choix de conversion d'une association vers le MLD.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Conversion {
    #[default]
    Auto,
    Table,
    /// Clé étrangère placée dans l'entité du lien n°i (lien de cardinalité max 1).
    FkIn(usize),
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Entity {
    pub id: u32,
    pub name: String,
    pub attrs: Vec<Attribute>,
    pub pos: [f32; 2],
    pub historized: bool,
    pub color: Option<[u8; 3]>,
    pub comment: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Association {
    pub id: u32,
    pub name: String,
    pub attrs: Vec<Attribute>,
    pub links: Vec<Link>,
    pub pos: [f32; 2],
    pub historized: bool,
    pub color: Option<[u8; 3]>,
    pub comment: String,
    pub conversion: Conversion,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum InhKind {
    #[default]
    Aucune,
    X,
    T,
    XT,
}

impl InhKind {
    pub const ALL: [InhKind; 4] = [InhKind::Aucune, InhKind::X, InhKind::T, InhKind::XT];
    pub fn label(self) -> &'static str {
        match self {
            InhKind::Aucune => "",
            InhKind::X => "X",
            InhKind::T => "T",
            InhKind::XT => "XT",
        }
    }
    pub fn long(self) -> &'static str {
        match self {
            InhKind::Aucune => "Aucune contrainte",
            InhKind::X => "X : exclusion",
            InhKind::T => "T : totalité",
            InhKind::XT => "XT : partition",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum InhStrategy {
    /// Une table par entité, la fille reprend la clé de la mère.
    #[default]
    Tables,
    /// Les filles sont absorbées dans la table mère (colonne de type).
    Absorber,
}

impl InhStrategy {
    pub const ALL: [InhStrategy; 2] = [InhStrategy::Tables, InhStrategy::Absorber];
    pub fn label(self) -> &'static str {
        match self {
            InhStrategy::Tables => "Une table par entité",
            InhStrategy::Absorber => "Filles absorbées dans la mère",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Inheritance {
    pub id: u32,
    pub parent: u32,
    pub children: Vec<u32>,
    pub kind: InhKind,
    pub strategy: InhStrategy,
    pub pos: [f32; 2],
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ConstraintKind {
    #[default]
    X,
    T,
    XT,
    S,
    I,
    Egal,
}

impl ConstraintKind {
    pub const ALL: [ConstraintKind; 6] = [
        ConstraintKind::X,
        ConstraintKind::T,
        ConstraintKind::XT,
        ConstraintKind::S,
        ConstraintKind::I,
        ConstraintKind::Egal,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ConstraintKind::X => "X",
            ConstraintKind::T => "T",
            ConstraintKind::XT => "XT",
            ConstraintKind::S => "S",
            ConstraintKind::I => "I",
            ConstraintKind::Egal => "=",
        }
    }
    pub fn long(self) -> &'static str {
        match self {
            ConstraintKind::X => "X : exclusion",
            ConstraintKind::T => "T : totalité",
            ConstraintKind::XT => "XT : partition",
            ConstraintKind::S => "S : simultanéité",
            ConstraintKind::I => "I : inclusion",
            ConstraintKind::Egal => "= : égalité",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Constraint {
    pub id: u32,
    pub kind: ConstraintKind,
    pub targets: Vec<u32>,
    pub pos: [f32; 2],
    pub comment: String,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Mcd {
    pub name: String,
    pub entities: Vec<Entity>,
    pub associations: Vec<Association>,
    pub inheritances: Vec<Inheritance>,
    pub constraints: Vec<Constraint>,
    /// Positions des tables déplacées à la main dans la vue MLD.
    pub mld_pos: BTreeMap<String, [f32; 2]>,
    pub next_id: u32,
}

impl Mcd {
    pub fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }
    // Les objets sont rangés par id croissant (création) : recherche dichotomique,
    // puis linéaire si un fichier retouché à la main les a mélangés.
    pub fn entity(&self, id: u32) -> Option<&Entity> {
        let i = self.entities.binary_search_by_key(&id, |e| e.id).ok().or_else(|| self.entities.iter().position(|e| e.id == id))?;
        self.entities.get(i)
    }
    pub fn entity_mut(&mut self, id: u32) -> Option<&mut Entity> {
        let i = self.entities.binary_search_by_key(&id, |e| e.id).ok().or_else(|| self.entities.iter().position(|e| e.id == id))?;
        self.entities.get_mut(i)
    }
    pub fn assoc(&self, id: u32) -> Option<&Association> {
        let i = self.associations.binary_search_by_key(&id, |a| a.id).ok().or_else(|| self.associations.iter().position(|a| a.id == id))?;
        self.associations.get(i)
    }
    pub fn assoc_mut(&mut self, id: u32) -> Option<&mut Association> {
        let i = self.associations.binary_search_by_key(&id, |a| a.id).ok().or_else(|| self.associations.iter().position(|a| a.id == id))?;
        self.associations.get_mut(i)
    }
    pub fn entity_name(&self, id: u32) -> &str {
        self.entity(id).map_or("?", |e| e.name.as_str())
    }


    /// Emplacement libre pour un nouvel objet : à droite du dernier, puis à la ligne (4 par ligne).
    pub fn free_pos(&self) -> [f32; 2] {
        let n = self.entities.len() + self.associations.len();
        let all = self.entities.iter().map(|e| e.pos).chain(self.associations.iter().map(|a| a.pos));
        let (mut x0, mut y1) = (f32::MAX, f32::MIN);
        for p in all {
            x0 = x0.min(p[0]);
            y1 = y1.max(p[1]);
        }
        if n == 0 {
            return [0.0, 0.0];
        }
        // Ligne en cours : objets ajoutés depuis la dernière « remise à la ligne ».
        let row: Vec<[f32; 2]> = self
            .entities
            .iter()
            .map(|e| e.pos)
            .chain(self.associations.iter().map(|a| a.pos))
            .filter(|p| (p[1] - y1).abs() < 1.0)
            .collect();
        let right = row.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        if row.len() < 4 {
            [right + 260.0, y1]
        } else {
            [x0, y1 + 240.0]
        }
    }

    pub fn add_entity(&mut self, name: &str, pos: [f32; 2]) -> u32 {
        let id = self.new_id();
        let key = format!("id_{}", crate::mld::sanitize(name).to_lowercase());
        self.entities.push(Entity {
            id,
            name: name.into(),
            attrs: vec![Attribute::id(&key)],
            pos,
            ..Default::default()
        });
        id
    }

    pub fn add_assoc(&mut self, name: &str, pos: [f32; 2]) -> u32 {
        let id = self.new_id();
        self.associations.push(Association { id, name: name.into(), pos, ..Default::default() });
        id
    }

    pub fn remove_entity(&mut self, id: u32) {
        self.entities.retain(|e| e.id != id);
        for a in &mut self.associations {
            let n = a.links.len();
            a.links.retain(|l| l.entity != id);
            if a.links.len() != n {
                a.conversion = Conversion::Auto;
            }
        }
        self.inheritances.retain(|h| h.parent != id);
        for h in &mut self.inheritances {
            h.children.retain(|c| *c != id);
        }
        self.inheritances.retain(|h| !h.children.is_empty());
    }

    pub fn remove_assoc(&mut self, id: u32) {
        self.associations.retain(|a| a.id != id);
        for c in &mut self.constraints {
            c.targets.retain(|t| *t != id);
        }
    }

    pub fn remove_link(&mut self, assoc: u32, idx: usize) {
        if let Some(a) = self.assoc_mut(assoc) {
            if idx < a.links.len() {
                a.links.remove(idx);
                a.conversion = Conversion::Auto;
            }
        }
    }

    /// Ajoute `child` comme fille de `parent` (crée l'héritage si besoin).
    pub fn add_inheritance(&mut self, parent: u32, child: u32) -> u32 {
        if let Some(h) = self.inheritances.iter_mut().find(|h| h.parent == parent) {
            if !h.children.contains(&child) {
                h.children.push(child);
            }
            return h.id;
        }
        let (p, c) = (self.entity(parent).map(|e| e.pos), self.entity(child).map(|e| e.pos));
        let pos = match (p, c) {
            (Some(p), Some(c)) => [(p[0] + c[0]) / 2.0, (p[1] + c[1]) / 2.0],
            _ => [0.0, 0.0],
        };
        let id = self.new_id();
        self.inheritances.push(Inheritance { id, parent, children: vec![child], pos, ..Default::default() });
        id
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        // Fichier retouché à la main : le Bloc-notes ou PowerShell peuvent ajouter un BOM UTF-8.
        let s = s.trim_start_matches('\u{feff}');
        let mut m: Mcd = serde_json::from_str(s).map_err(|e| format!("fichier invalide : {e}"))?;
        m.fix_ids();
        Ok(m)
    }

    /// Écrit d'abord un fichier temporaire puis le renomme : une coupure ou un disque plein
    /// laisse l'ancien fichier intact, et un lecteur (fenêtre, MCP) ne voit jamais un fichier à moitié écrit.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = std::path::PathBuf::from(tmp);
        std::fs::write(&tmp, s).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })
    }

    /// Garantit que `next_id` dépasse tous les identifiants présents (fichier édité à la main).
    pub fn fix_ids(&mut self) {
        let max = self
            .entities
            .iter()
            .map(|e| e.id)
            .chain(self.associations.iter().map(|a| a.id))
            .chain(self.inheritances.iter().map(|h| h.id))
            .chain(self.constraints.iter().map(|c| c.id))
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(max);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sauvegarde_et_relecture() {
        let m = super::example();
        let p = std::env::temp_dir().join("exemple.rmerise");
        m.save(&p).unwrap();
        assert_eq!(super::Mcd::load(&p).unwrap(), m);
        // Réenregistrement par-dessus un fichier existant : remplacé en entier, sans fichier temporaire restant.
        let mut m2 = m.clone();
        m2.name = "Autre".into();
        m2.save(&p).unwrap();
        assert_eq!(super::Mcd::load(&p).unwrap(), m2);
        assert!(!std::env::temp_dir().join("exemple.rmerise.tmp").exists());
        // Fichier coupé en plein milieu : erreur, pas de modèle à moitié lu.
        let full = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, &full[..full.len() / 2]).unwrap();
        assert!(super::Mcd::load(&p).is_err());
    }

    #[test]
    fn recherche_par_id() {
        let mut m = super::example();
        let ids: Vec<u32> = m.entities.iter().map(|e| e.id).collect();
        // Ordre mélangé (fichier retouché à la main) : la recherche doit toujours trouver.
        m.entities.reverse();
        for id in ids {
            assert_eq!(m.entity(id).map(|e| e.id), Some(id));
        }
        assert!(m.entity(9999).is_none());
        assert!(m.assoc(m.associations[0].id).is_some());
    }
}

/// MCD d'exemple (menu Fichier et tests).
pub fn example() -> Mcd {
    let mut m = Mcd { name: "Boutique".into(), ..Default::default() };
    let client = m.add_entity("Client", [80.0, 80.0]);
    m.entity_mut(client).unwrap().attrs.extend([
        Attribute { not_null: true, ..Attribute::new("nom", "VARCHAR", "50") },
        Attribute { unique: true, ..Attribute::new("email", "VARCHAR", "100") },
    ]);
    let cmd = m.add_entity("Commande", [480.0, 80.0]);
    m.entity_mut(cmd).unwrap().attrs.push(Attribute { not_null: true, ..Attribute::new("date_commande", "DATE", "") });
    let prod = m.add_entity("Produit", [880.0, 80.0]);
    {
        let p = m.entity_mut(prod).unwrap();
        p.attrs = vec![
            Attribute { identifier: true, ..Attribute::new("ref_produit", "VARCHAR", "20") },
            Attribute::new("libelle", "VARCHAR", "80"),
            Attribute::new("prix", "DECIMAL", "10,2"),
        ];
    }
    let cat = m.add_entity("Catégorie", [880.0, 380.0]);
    m.entity_mut(cat).unwrap().attrs.push(Attribute::new("nom", "VARCHAR", "50"));
    let part = m.add_entity("Particulier", [-20.0, 420.0]);
    m.entity_mut(part).unwrap().attrs = vec![Attribute::new("prenom", "VARCHAR", "50")];
    let ent = m.add_entity("Entreprise", [200.0, 420.0]);
    m.entity_mut(ent).unwrap().attrs = vec![Attribute::new("siret", "CHAR", "14")];
    let emp = m.add_entity("Employé", [480.0, 420.0]);
    m.entity_mut(emp).unwrap().attrs.push(Attribute::new("nom", "VARCHAR", "50"));

    let passer = m.add_assoc("Passer", [280.0, 80.0]);
    m.assoc_mut(passer).unwrap().links = vec![
        Link { entity: client, card: Card::new(0, None), ..Default::default() },
        Link { entity: cmd, card: Card::new(1, Some(1)), ..Default::default() },
    ];
    let contenir = m.add_assoc("Contenir", [680.0, 80.0]);
    {
        let a = m.assoc_mut(contenir).unwrap();
        a.attrs = vec![Attribute { not_null: true, ..Attribute::new("quantite", "INT", "") }];
        a.links = vec![
            Link { entity: cmd, card: Card::new(1, None), ..Default::default() },
            Link { entity: prod, card: Card::new(0, None), ..Default::default() },
        ];
    }
    let appart = m.add_assoc("Appartenir", [880.0, 230.0]);
    m.assoc_mut(appart).unwrap().links = vec![
        Link { entity: prod, card: Card::new(1, Some(1)), ..Default::default() },
        Link { entity: cat, card: Card::new(0, None), ..Default::default() },
    ];
    let encadrer = m.add_assoc("Encadrer", [480.0, 580.0]);
    m.assoc_mut(encadrer).unwrap().links = vec![
        Link { entity: emp, card: Card::new(0, Some(1)), role: "encadré".into(), ..Default::default() },
        Link { entity: emp, card: Card::new(0, None), role: "chef".into(), ..Default::default() },
    ];
    let h = m.add_inheritance(client, part);
    m.add_inheritance(client, ent);
    if let Some(h) = m.inheritances.iter_mut().find(|x| x.id == h) {
        h.kind = InhKind::XT;
        h.pos = [90.0, 280.0];
    }
    m
}

/// Renomme l'identifiant par défaut « id_<ancien> » en « id_<nouveau> ».
pub fn sync_id(old: &str, new: &str, attrs: &mut [Attribute]) {
    if old == new {
        return;
    }
    let id = |n: &str| format!("id_{}", crate::mld::sanitize(n).to_lowercase());
    let old_id = id(old);
    if let Some(a) = attrs.iter_mut().find(|a| a.name == old_id) {
        a.name = id(new);
    }
}
