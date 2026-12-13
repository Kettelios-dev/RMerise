//! Conversion MCD → MLD (modèle logique relationnel).

use crate::model::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Column {
    pub name: String,
    pub typ: String,
    pub size: String,
    pub not_null: bool,
    pub unique: bool,
    pub unsigned: bool,
    pub auto_increment: bool,
    pub default: String,
    pub comment: String,
}

impl Column {
    pub fn from_attr(a: &Attribute) -> Self {
        Column {
            name: sanitize(&a.name),
            typ: a.typ.trim().to_uppercase(),
            size: a.size.trim().into(),
            not_null: a.not_null || a.identifier,
            unique: a.unique,
            unsigned: a.unsigned,
            auto_increment: a.auto_increment,
            default: a.default.clone(),
            comment: a.comment.clone(),
        }
    }
    /// Copie utilisée comme clé étrangère.
    fn as_fk(&self) -> Self {
        Column { auto_increment: false, unique: false, default: String::new(), comment: String::new(), ..self.clone() }
    }
    pub fn type_label(&self) -> String {
        if self.size.is_empty() {
            self.typ.clone()
        } else {
            format!("{}({})", self.typ, self.size)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ForeignKey {
    pub columns: Vec<String>,
    pub ref_table: String,
    pub ref_columns: Vec<String>,
}

/// Cardinalité maximale chiffrée (ex. 2,5) : colonne de rang 1..=max, unique avec la clé étrangère.
#[derive(Clone, Debug, PartialEq)]
pub struct Rank {
    pub col: String,
    pub max: u32,
    pub fk: Vec<String>,
    /// Clé étrangère facultative : rang et clé sont nuls ensemble.
    pub nullable: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub name: String,
    pub columns: Vec<Column>,
    pub pk: Vec<String>,
    pub fks: Vec<ForeignKey>,
    pub uniques: Vec<Vec<String>>,
    pub ranks: Vec<Rank>,
    pub pos: [f32; 2],
}

impl Table {
    fn new(name: &str, pos: [f32; 2]) -> Self {
        Table { name: name.into(), pos, ..Default::default() }
    }
    pub fn col(&self, n: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == n)
    }
    pub fn is_fk(&self, n: &str) -> bool {
        self.fks.iter().any(|f| f.columns.iter().any(|c| c == n))
    }
    /// Ajoute une colonne en évitant les doublons de nom ; renvoie le nom final.
    fn add(&mut self, mut col: Column, suffix: &str) -> String {
        if self.col(&col.name).is_some() {
            let base = if suffix.is_empty() { col.name.clone() } else { format!("{}_{}", col.name, suffix) };
            let mut n = base.clone();
            let mut i = 2;
            while self.col(&n).is_some() {
                n = format!("{base}{i}");
                i += 1;
            }
            col.name = n;
        }
        let name = col.name.clone();
        self.columns.push(col);
        name
    }
    /// Limite à `max` le nombre de lignes par valeur de `fk` (CHECK sur le rang + UNIQUE).
    fn add_rank(&mut self, fk: &[String], max: u32, nullable: bool) -> String {
        let col = Column {
            name: format!("rang_{}", fk.first().map_or("lien", |s| s.as_str())),
            typ: "SMALLINT".into(),
            not_null: !nullable,
            comment: format!("Rang de 1 à {max} (cardinalité maximale)"),
            ..Default::default()
        };
        let name = self.add(col, "");
        let mut u = fk.to_vec();
        u.push(name.clone());
        self.uniques.push(u);
        self.ranks.push(Rank { col: name.clone(), max, fk: fk.to_vec(), nullable });
        name
    }
    /// Ajoute une clé étrangère vers `key` ; renvoie les noms des colonnes créées.
    fn add_fk(&mut self, key: &Key, not_null: bool, suffix: &str) -> Vec<String> {
        let names: Vec<String> = key
            .cols
            .iter()
            .map(|c| {
                let mut c = c.as_fk();
                c.not_null = not_null;
                self.add(c, suffix)
            })
            .collect();
        self.fks.push(ForeignKey {
            columns: names.clone(),
            ref_table: key.table.clone(),
            ref_columns: key.cols.iter().map(|c| c.name.clone()).collect(),
        });
        names
    }
}

/// Cardinalité minimale ≥ 1 non garantie par une clé : chaque ligne de `parent`
/// doit être référencée au moins `min` fois par `child`.
#[derive(Clone, Debug, PartialEq)]
pub struct MinRule {
    pub parent: String,
    pub parent_cols: Vec<String>,
    pub child: String,
    pub child_cols: Vec<String>,
    pub min: u32,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct Mld {
    pub tables: Vec<Table>,
    pub warnings: Vec<String>,
    pub notes: Vec<String>,
    pub min_rules: Vec<MinRule>,
}

impl Mld {
    /// Notation textuelle : `Table (cle*, attribut, #cle_etrangere)`.
    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for t in &self.tables {
            let cols: Vec<String> = t
                .columns
                .iter()
                .map(|c| {
                    let fk = if t.is_fk(&c.name) { "#" } else { "" };
                    let pk = if t.pk.contains(&c.name) { "*" } else { "" };
                    format!("{fk}{}{pk}", c.name)
                })
                .collect();
            s += &format!("{} ({})\n", t.name, cols.join(", "));
        }
        s += "\n* clé primaire   # clé étrangère\n";
        for n in &self.notes {
            s += &format!("\n{n}");
        }
        for r in &self.min_rules {
            s += &format!("\n{}", r.text);
        }
        for w in &self.warnings {
            s += &format!("\n⚠ {w}");
        }
        s
    }
}

/// Nom utilisable en SQL : sans accents ni espaces.
pub fn sanitize(s: &str) -> String {
    let mut out = String::new();
    for ch in s.trim().chars() {
        let r = match ch {
            'à' | 'â' | 'ä' | 'á' | 'ã' => "a",
            'À' | 'Â' | 'Ä' | 'Á' | 'Ã' => "A",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'É' | 'È' | 'Ê' | 'Ë' => "E",
            'î' | 'ï' | 'í' | 'ì' => "i",
            'Î' | 'Ï' | 'Í' => "I",
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
            'Ô' | 'Ö' | 'Ó' => "O",
            'ù' | 'û' | 'ü' | 'ú' => "u",
            'Ù' | 'Û' | 'Ü' | 'Ú' => "U",
            'ç' => "c",
            'Ç' => "C",
            'ñ' => "n",
            'œ' => "oe",
            'Œ' => "OE",
            'æ' => "ae",
            'Æ' => "AE",
            c if c.is_ascii_alphanumeric() || c == '_' => {
                out.push(c);
                continue;
            }
            _ => "_",
        };
        out.push_str(r);
    }
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        "sans_nom".into()
    } else if out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("_{out}")
    } else {
        out
    }
}

fn unique_name(used: &mut HashSet<String>, base: String) -> String {
    let mut n = base.clone();
    let mut i = 2;
    while used.contains(&n.to_lowercase()) {
        n = format!("{base}_{i}");
        i += 1;
    }
    used.insert(n.to_lowercase());
    n
}

#[derive(Clone)]
struct Key {
    table: String,
    cols: Vec<Column>,
}

struct Conv<'a> {
    mcd: &'a Mcd,
    absorbed: HashMap<u32, u32>,
    parent_of: HashMap<u32, u32>,
    table_name: HashMap<u32, String>,
    keys: HashMap<u32, Key>,
    key_fks: HashMap<u32, Vec<ForeignKey>>,
    visiting: HashSet<u32>,
    warnings: Vec<String>,
    /// Entité -> (association, lien) où elle est identifiée relativement ; évite de parcourir
    /// toutes les associations pour chaque entité (quadratique sur les gros modèles).
    relative: HashMap<u32, Vec<(usize, usize)>>,
}

impl Conv<'_> {
    /// Entité qui porte réellement la table (suit les absorptions d'héritage).
    fn resolve(&self, mut id: u32) -> u32 {
        for _ in 0..64 {
            match self.absorbed.get(&id) {
                Some(&p) => id = p,
                None => break,
            }
        }
        id
    }

    /// Clé primaire de la table d'une entité (héritage et identification relative compris).
    fn key(&mut self, eid: u32) -> Key {
        let eid = self.resolve(eid);
        if let Some(k) = self.keys.get(&eid) {
            return k.clone();
        }
        let mcd = self.mcd;
        let table = self.table_name.get(&eid).cloned().unwrap_or_else(|| "inconnue".into());
        let Some(e) = mcd.entity(eid) else {
            return Key { table, cols: vec![] };
        };
        if !self.visiting.insert(eid) {
            self.warnings.push(format!("Identification circulaire autour de « {} ».", e.name));
            return Key { table, cols: vec![] };
        }
        let mut t = Table::new(&table, [0.0; 2]);
        if let Some(&p) = self.parent_of.get(&eid) {
            let pk = self.key(p);
            t.add_fk(&pk, true, "");
        }
        for (ai, i) in self.relative.get(&eid).cloned().unwrap_or_default() {
            let a = &mcd.associations[ai];
            for (j, o) in a.links.iter().enumerate() {
                if j != i {
                    let ok = self.key(o.entity);
                    t.add_fk(&ok, true, &sanitize_opt(&o.role));
                }
            }
        }
        for at in e.attrs.iter().filter(|a| a.identifier) {
            t.add(Column::from_attr(at), "");
        }
        if t.columns.is_empty() {
            self.warnings.push(format!(
                "L'entité « {} » n'a pas d'identifiant : clé « id_{} » ajoutée.",
                e.name,
                table.to_lowercase()
            ));
            t.add(
                Column {
                    name: format!("id_{}", table.to_lowercase()),
                    typ: "INT".into(),
                    not_null: true,
                    auto_increment: true,
                    ..Default::default()
                },
                "",
            );
        }
        self.visiting.remove(&eid);
        let k = Key { table, cols: t.columns };
        self.key_fks.insert(eid, t.fks);
        self.keys.insert(eid, k.clone());
        k
    }
}

fn sanitize_opt(s: &str) -> String {
    if s.trim().is_empty() {
        String::new()
    } else {
        sanitize(s)
    }
}

/// Ajoute une table d'historique si des colonnes sont historisées.
fn history(mld: &mut Mld, used: &mut HashSet<String>, t_idx: usize, cols: Vec<String>) {
    if cols.is_empty() {
        return;
    }
    let t = &mld.tables[t_idx];
    let key = Key { table: t.name.clone(), cols: t.pk.iter().filter_map(|n| t.col(n).cloned()).collect() };
    let name = unique_name(used, format!("{}_historique", t.name));
    let mut h = Table::new(&name, [t.pos[0] + 60.0, t.pos[1] + 200.0]);
    let mut pk = h.add_fk(&key, true, "");
    pk.push(h.add(
        Column { name: "date_historique".into(), typ: "DATETIME".into(), not_null: true, ..Default::default() },
        "",
    ));
    h.pk = pk;
    for n in cols {
        if let Some(c) = t.col(&n) {
            let mut c = c.as_fk();
            c.not_null = false;
            h.add(c, "");
        }
    }
    mld.tables.push(h);
}

pub fn convert(mcd: &Mcd) -> Mld {
    let mut cv = Conv {
        mcd,
        absorbed: HashMap::new(),
        parent_of: HashMap::new(),
        table_name: HashMap::new(),
        keys: HashMap::new(),
        key_fks: HashMap::new(),
        visiting: HashSet::new(),
        warnings: vec![],
        relative: HashMap::new(),
    };
    for (ai, a) in mcd.associations.iter().enumerate() {
        for (i, l) in a.links.iter().enumerate().filter(|(_, l)| l.relative) {
            cv.relative.entry(l.entity).or_default().push((ai, i));
        }
    }
    for h in &mcd.inheritances {
        for &c in &h.children {
            match h.strategy {
                InhStrategy::Absorber => cv.absorbed.insert(c, h.parent),
                InhStrategy::Tables => cv.parent_of.insert(c, h.parent),
            };
        }
    }
    let mut used = HashSet::new();
    for e in &mcd.entities {
        if !cv.absorbed.contains_key(&e.id) {
            let n = unique_name(&mut used, sanitize(&e.name));
            cv.table_name.insert(e.id, n);
        }
    }

    let mut mld = Mld::default();

    // Filles absorbées, regroupées par table porteuse (une passe au lieu d'une par entité).
    let mut kids_of: HashMap<u32, Vec<&Entity>> = HashMap::new();
    for k in mcd.entities.iter().filter(|k| cv.absorbed.contains_key(&k.id)) {
        kids_of.entry(cv.resolve(k.id)).or_default().push(k);
    }
    // Tables des entités.
    for e in &mcd.entities {
        if cv.absorbed.contains_key(&e.id) {
            continue;
        }
        let key = cv.key(e.id);
        let mut t = Table::new(&key.table, e.pos);
        t.columns = key.cols.clone();
        t.pk = key.cols.iter().map(|c| c.name.clone()).collect();
        t.fks = cv.key_fks.get(&e.id).cloned().unwrap_or_default();
        let mut hist: Vec<String> = vec![];
        for a in e.attrs.iter().filter(|a| !a.identifier) {
            let n = t.add(Column::from_attr(a), "");
            if a.historized || e.historized {
                hist.push(n);
            }
        }
        let kids = kids_of.remove(&e.id).unwrap_or_default();
        if !kids.is_empty() {
            let typ = format!("type_{}", key.table.to_lowercase());
            t.add(Column { name: typ, typ: "VARCHAR".into(), size: "50".into(), not_null: true, ..Default::default() }, "");
            for k in kids {
                for a in &k.attrs {
                    let mut c = Column::from_attr(a);
                    c.not_null = false;
                    c.auto_increment = false;
                    t.add(c, &sanitize(&k.name).to_lowercase());
                }
            }
        }
        mld.tables.push(t);
        let idx = mld.tables.len() - 1;
        history(&mut mld, &mut used, idx, hist);
    }

    // Associations.
    let mut rules: Vec<String> = vec![];
    let mut min_rules: Vec<MinRule> = vec![];
    let min_rule = |l: &Link, a: &Association, parent: &Key, child: &str, child_cols: &[String]| MinRule {
        parent: parent.table.clone(),
        parent_cols: parent.cols.iter().map(|c| c.name.clone()).collect(),
        child: child.to_string(),
        child_cols: child_cols.to_vec(),
        min: l.card.min,
        text: format!(
            "Cardinalité {} : chaque « {} » doit participer à « {} » au moins {} fois.",
            l.card.label(),
            mcd.entity_name(l.entity),
            a.name,
            l.card.min
        ),
    };
    let max_rule = |l: &Link, a: &Association, m: u32, t: &str, col: &str| {
        format!(
            "Cardinalité {} : chaque « {} » participe au plus {m} fois à « {} » — garanti par {t}.{col} (CHECK 1 à {m}) + UNIQUE.",
            l.card.label(),
            mcd.entity_name(l.entity),
            a.name
        )
    };
    // Index des tables d'entités par nom (les associations y ajoutent leurs clés étrangères).
    let by_name: HashMap<String, usize> = mld.tables.iter().enumerate().map(|(i, t)| (t.name.clone(), i)).collect();
    for a in &mcd.associations {
        let links: Vec<&Link> = a.links.iter().filter(|l| mcd.entity(l.entity).is_some()).collect();
        if let Some(l) = links.iter().find(|l| l.relative) {
            // Déjà traduite dans la clé de l'entité faible : ses attributs y vont aussi.
            let tn = cv.key(l.entity).table;
            if let Some(t) = by_name.get(&tn).map(|&i| &mut mld.tables[i]) {
                for at in &a.attrs {
                    t.add(Column::from_attr(at), &sanitize(&a.name).to_lowercase());
                }
            }
            continue;
        }
        if links.len() < 2 {
            mld.warnings.push(format!("L'association « {} » a moins de deux liens : ignorée.", a.name));
            continue;
        }
        let functional: Vec<usize> = (0..links.len()).filter(|&i| !links[i].card.is_many()).collect();
        let fk_side = match a.conversion {
            Conversion::Table => None,
            Conversion::FkIn(i) if links.len() == 2 && functional.contains(&i) => Some(i),
            _ if links.len() == 2 && !functional.is_empty() => {
                Some(*functional.iter().find(|&&i| links[i].card.min >= 1).unwrap_or(&functional[0]))
            }
            _ => None,
        };
        match fk_side {
            Some(i) => {
                let host = cv.key(links[i].entity).table;
                let other = cv.key(links[1 - i].entity);
                let suffix = match sanitize_opt(&links[1 - i].role) {
                    r if r.is_empty() => sanitize(&a.name).to_lowercase(),
                    r => r,
                };
                let Some(t) = by_name.get(&host).map(|&i| &mut mld.tables[i]) else { continue };
                let names = t.add_fk(&other, links[i].card.min >= 1, &suffix);
                let oc = links[1 - i].card;
                match oc.max {
                    Some(1) => t.uniques.push(names.clone()),
                    Some(m) if m > 1 => {
                        let col = t.add_rank(&names, m, links[i].card.min == 0);
                        rules.push(max_rule(links[1 - i], a, m, &t.name, &col));
                    }
                    _ => {}
                }
                if oc.min >= 1 {
                    min_rules.push(min_rule(links[1 - i], a, &other, &t.name, &names));
                }
                for at in &a.attrs {
                    let mut c = Column::from_attr(at);
                    c.auto_increment = false;
                    if links[i].card.min == 0 {
                        c.not_null = false;
                    }
                    t.add(c, &sanitize(&a.name).to_lowercase());
                }
            }
            None => {
                let name = unique_name(&mut used, sanitize(&a.name));
                let mut t = Table::new(&name, a.pos);
                let fk_names: Vec<Vec<String>> = links
                    .iter()
                    .map(|l| {
                        let k = cv.key(l.entity);
                        t.add_fk(&k, true, &sanitize_opt(&l.role))
                    })
                    .collect();
                let ids: Vec<String> =
                    a.attrs.iter().filter(|x| x.identifier).map(|x| t.add(Column::from_attr(x), "")).collect();
                if links.len() == 2 && !functional.is_empty() {
                    t.pk = fk_names[functional[0]].clone();
                    for &g in &functional[1..] {
                        t.uniques.push(fk_names[g].clone());
                    }
                } else {
                    t.pk = fk_names.concat();
                }
                t.pk.extend(ids);
                for (j, l) in links.iter().enumerate() {
                    match l.card.max {
                        Some(1) if t.pk != fk_names[j] && !t.uniques.contains(&fk_names[j]) => {
                            t.uniques.push(fk_names[j].clone())
                        }
                        Some(m) if m > 1 => {
                            let col = t.add_rank(&fk_names[j], m, false);
                            rules.push(max_rule(l, a, m, &t.name, &col));
                        }
                        _ => {}
                    }
                    if l.card.min >= 1 {
                        let k = cv.key(l.entity);
                        min_rules.push(min_rule(l, a, &k, &t.name, &fk_names[j]));
                    }
                }
                let mut hist = vec![];
                for at in a.attrs.iter().filter(|x| !x.identifier) {
                    let n = t.add(Column::from_attr(at), "");
                    if at.historized || a.historized {
                        hist.push(n);
                    }
                }
                mld.tables.push(t);
                let idx = mld.tables.len() - 1;
                history(&mut mld, &mut used, idx, hist);
            }
        }
    }

    mld.notes.extend(rules);
    mld.min_rules = min_rules;
    for h in &mcd.inheritances {
        let kids: Vec<&str> = h.children.iter().map(|c| mcd.entity_name(*c)).collect();
        let k = if h.kind == InhKind::Aucune { String::new() } else { format!(" ({})", h.kind.long()) };
        mld.notes.push(format!("Héritage{k} : {} ← {}", mcd.entity_name(h.parent), kids.join(", ")));
    }
    for c in &mcd.constraints {
        let names: Vec<&str> =
            c.targets.iter().filter_map(|t| mcd.assoc(*t)).map(|a| a.name.as_str()).collect();
        mld.notes.push(format!("Contrainte {} entre : {}", c.kind.long(), names.join(", ")));
    }
    mld.warnings.extend(cv.warnings);
    apply_positions(&mut mld, mcd);
    mld
}

/// Positions des tables déplacées à la main (rejouées à chaque image pendant un déplacement).
pub fn apply_positions(mld: &mut Mld, mcd: &Mcd) {
    for t in &mut mld.tables {
        if let Some(p) = mcd.mld_pos.get(&t.name) {
            t.pos = *p;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t<'a>(m: &'a Mld, n: &str) -> &'a Table {
        m.tables.iter().find(|x| x.name == n).unwrap_or_else(|| panic!("table {n} absente : {}", m.to_text()))
    }

    #[test]
    fn exemple_boutique() {
        let m = convert(&example());
        // 1,1 — 0,n : clé étrangère non nulle dans Commande.
        let cmd = t(&m, "Commande");
        assert!(cmd.fks.iter().any(|f| f.ref_table == "Client"));
        assert!(cmd.col("id_client").unwrap().not_null);
        // n — n : table Contenir avec clé composée et attribut porté.
        let c = t(&m, "Contenir");
        assert_eq!(c.pk, vec!["id_commande", "ref_produit"]);
        assert!(c.col("quantite").is_some());
        // Réflexive 0,1 — 0,n : clé étrangère nullable suffixée par le rôle.
        let e = t(&m, "Employe");
        assert!(e.col("id_employe_chef").map_or(false, |c| !c.not_null), "{}", m.to_text());
        // Héritage : la fille reprend la clé de la mère.
        let p = t(&m, "Particulier");
        assert_eq!(p.pk, vec!["id_client"]);
        assert_eq!(p.fks[0].ref_table, "Client");
        assert!(m.warnings.is_empty(), "{:?}", m.warnings);
    }

    #[test]
    fn identification_relative_et_absorption() {
        let mut m = Mcd::default();
        let hotel = m.add_entity("Hôtel", [0.0, 0.0]);
        let ch = m.add_entity("Chambre", [0.0, 0.0]);
        m.entity_mut(ch).unwrap().attrs = vec![Attribute { identifier: true, ..Attribute::new("numero", "INT", "") }];
        let a = m.add_assoc("Situer", [0.0, 0.0]);
        m.assoc_mut(a).unwrap().links = vec![
            Link { entity: ch, card: Card::new(1, Some(1)), relative: true, ..Default::default() },
            Link { entity: hotel, card: Card::new(1, None), ..Default::default() },
        ];
        let suite = m.add_entity("Suite", [0.0, 0.0]);
        m.entity_mut(suite).unwrap().attrs = vec![Attribute::new("jacuzzi", "BOOLEAN", "")];
        let h = m.add_inheritance(ch, suite);
        m.inheritances.iter_mut().find(|x| x.id == h).unwrap().strategy = InhStrategy::Absorber;
        let mld = convert(&m);
        let c = t(&mld, "Chambre");
        assert_eq!(c.pk, vec!["id_hotel", "numero"]);
        assert!(c.col("type_chambre").is_some() && c.col("jacuzzi").is_some());
        assert!(!mld.tables.iter().any(|x| x.name == "Suite"));
        assert_eq!(mld.tables.len(), 2);
    }

    #[test]
    fn un_un_et_table_forcee_et_historique() {
        let mut m = Mcd::default();
        let p = m.add_entity("Personne", [0.0, 0.0]);
        let v = m.add_entity("Voiture", [0.0, 0.0]);
        m.entity_mut(v).unwrap().historized = true;
        m.entity_mut(v).unwrap().attrs.push(Attribute::new("couleur", "VARCHAR", "20"));
        let a = m.add_assoc("Posséder", [0.0, 0.0]);
        m.assoc_mut(a).unwrap().links = vec![
            Link { entity: p, card: Card::new(0, Some(1)), ..Default::default() },
            Link { entity: v, card: Card::new(1, Some(1)), ..Default::default() },
        ];
        let mld = convert(&m);
        let voit = t(&mld, "Voiture");
        assert!(voit.col("id_personne").unwrap().not_null);
        assert_eq!(voit.uniques, vec![vec!["id_personne".to_string()]]);
        assert_eq!(t(&mld, "Voiture_historique").pk, vec!["id_voiture", "date_historique"]);

        m.assoc_mut(a).unwrap().conversion = Conversion::Table;
        let mld = convert(&m);
        assert_eq!(t(&mld, "Posseder").pk, vec!["id_personne"]);
    }

    #[test]
    fn cardinalites_chiffrees() {
        let mut m = example();
        // Contenir (table) : Produit 2,5 ; Appartenir (clé étrangère dans Produit) : Catégorie 0,3.
        let set = |m: &mut Mcd, assoc: &str, ent: &str, c: Card| {
            let eid = m.entities.iter().find(|e| e.name == ent).unwrap().id;
            let a = m.associations.iter_mut().find(|a| a.name == assoc).unwrap();
            a.links.iter_mut().find(|l| l.entity == eid).unwrap().card = c;
        };
        set(&mut m, "Contenir", "Produit", Card::new(2, Some(5)));
        set(&mut m, "Appartenir", "Catégorie", Card::new(0, Some(3)));
        let mld = convert(&m);
        let c = t(&mld, "Contenir");
        assert_eq!(c.ranks, vec![Rank { col: "rang_ref_produit".into(), max: 5, fk: vec!["ref_produit".into()], nullable: false }]);
        assert!(c.uniques.contains(&vec!["ref_produit".to_string(), "rang_ref_produit".to_string()]));
        let p = t(&mld, "Produit");
        assert_eq!(p.ranks[0].max, 3);
        assert!(!p.ranks[0].nullable, "Produit 1,1 : clé étrangère obligatoire");
        // Minimum 2 côté Produit : signalé comme non vérifiable.
        let r = mld.min_rules.iter().find(|r| r.text.contains("2,5")).expect("règle 2,5");
        assert_eq!((r.parent.as_str(), r.child.as_str(), r.min), ("Produit", "Contenir", 2));
        assert_eq!(r.child_cols, vec!["ref_produit"]);
    }
}
