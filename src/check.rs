//! Vérification du modèle : erreurs de construction du MCD, règles de Merise et problèmes du MLD.

use crate::mld::{self, sanitize, Mld};
use crate::model::*;
use crate::scene::Sel;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Erreur,
    Avertissement,
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub level: Level,
    pub msg: String,
    /// Objet à sélectionner dans le MCD.
    pub target: Option<Sel>,
}

fn key(s: &str) -> String {
    sanitize(s).to_lowercase()
}

pub fn check(m: &Mcd) -> Vec<Issue> {
    check_with(m, &mld::convert(m))
}

/// Comme `check`, avec le MLD déjà converti (la fenêtre le garde en cache).
pub fn check_with(m: &Mcd, mld: &mld::Mld) -> Vec<Issue> {
    let mut out = vec![];
    let mut err = |msg: String, target: Option<Sel>| out.push(Issue { level: Level::Erreur, msg, target });
    let mut issues_w: Vec<Issue> = vec![];
    let mut warn = |msg: String, target: Option<Sel>| issues_w.push(Issue { level: Level::Avertissement, msg, target });

    // --- Noms ---
    let mut names: HashMap<String, &str> = HashMap::new();
    let objs = m
        .entities
        .iter()
        .map(|e| (e.name.as_str(), Sel::Entity(e.id), &e.attrs))
        .chain(m.associations.iter().map(|a| (a.name.as_str(), Sel::Assoc(a.id), &a.attrs)));
    for (name, sel, attrs) in objs {
        if name.trim().is_empty() {
            err("Un objet n'a pas de nom.".into(), Some(sel));
        } else if let Some(prev) = names.insert(key(name), name) {
            err(format!("« {name} » et « {prev} » donneraient la même table : renommez l'un des deux."), Some(sel));
        }
        let mut seen = HashSet::new();
        for a in attrs.iter() {
            if a.name.trim().is_empty() {
                err(format!("« {name} » a un attribut sans nom."), Some(sel));
            } else if !seen.insert(key(&a.name)) {
                err(format!("« {name} » a deux attributs « {} ».", a.name), Some(sel));
            }
            let t = a.typ.trim().to_uppercase();
            if a.auto_increment && !["INT", "INTEGER", "BIGINT", "SMALLINT", "TINYINT", "MEDIUMINT"].contains(&t.as_str()) {
                err(format!("« {name}.{} » : l'auto-incrément exige un type entier (pas {t}).", a.name), Some(sel));
            }
            if (t == "VARCHAR" || t == "CHAR") && a.size.trim().is_empty() {
                warn(format!("« {name}.{} » : {t} sans taille (refusé par MySQL et Oracle).", a.name), Some(sel));
            }
        }
    }

    // --- Entités ---
    let children: HashSet<u32> = m.inheritances.iter().flat_map(|h| h.children.iter().copied()).collect();
    // Calculés une fois (et non par entité) pour rester linéaire sur les gros modèles.
    let all_links = || m.associations.iter().flat_map(|a| a.links.iter());
    let linked: HashSet<u32> = all_links().map(|l| l.entity).chain(m.inheritances.iter().map(|h| h.parent)).chain(children.iter().copied()).collect();
    let relatives: HashSet<u32> = all_links().filter(|l| l.relative).map(|l| l.entity).collect();
    for e in &m.entities {
        let sel = Some(Sel::Entity(e.id));
        let used = linked.contains(&e.id);
        let has_id = e.attrs.iter().any(|a| a.identifier);
        let relative = relatives.contains(&e.id);
        if children.contains(&e.id) {
            if has_id {
                warn(format!("« {} » hérite de l'identifiant de sa mère : son propre identifiant est en trop.", e.name), sel);
            }
        } else if !has_id && !relative {
            warn(format!("L'entité « {} » n'a pas d'identifiant (clé primaire) : une clé id_… sera ajoutée.", e.name), sel);
        }
        if e.attrs.is_empty() && !children.contains(&e.id) {
            warn(format!("L'entité « {} » n'a aucun attribut.", e.name), sel);
        }
        if !used && m.entities.len() > 1 {
            warn(format!("L'entité « {} » n'est reliée à rien.", e.name), sel);
        }
    }

    // --- Associations et cardinalités ---
    for a in &m.associations {
        let sel = Some(Sel::Assoc(a.id));
        let valid: Vec<(usize, &Link)> = a.links.iter().enumerate().filter(|(_, l)| m.entity(l.entity).is_some()).collect();
        if valid.len() < a.links.len() {
            err(format!("« {} » a un lien vers une entité supprimée.", a.name), sel);
        }
        if valid.len() < 2 {
            err(format!("L'association « {} » doit relier au moins deux entités (elle en relie {}).", a.name, valid.len()), sel);
            continue;
        }
        for &(i, l) in &valid {
            let ls = Some(Sel::Link(a.id, i));
            let en = m.entity_name(l.entity);
            match l.card.max {
                Some(0) => err(format!("« {en} » — « {} » : cardinalité maximale 0, le lien ne sert à rien.", a.name), ls),
                Some(mx) if l.card.min > mx => err(
                    format!("« {en} » — « {} » : cardinalité {} impossible (minimum > maximum).", a.name, l.card.label()),
                    ls,
                ),
                _ => {}
            }
            if l.relative && l.card != Card::new(1, Some(1)) {
                err(format!("« {en} » — « {} » : une identification relative exige la cardinalité 1,1.", a.name), ls);
            }
        }
        let rel = valid.iter().filter(|(_, l)| l.relative).count();
        if rel > 1 {
            err(format!("« {} » : une seule patte peut porter l'identification relative.", a.name), sel);
        }
        // Association réflexive : les pattes vers la même entité doivent avoir des rôles distincts.
        let mut roles: HashMap<u32, HashSet<String>> = HashMap::new();
        for (_, l) in &valid {
            if !roles.entry(l.entity).or_default().insert(key(&l.role)) {
                warn(
                    format!(
                        "« {} » relie deux fois « {} » : donnez un rôle différent à chaque patte (ex. chef / encadré).",
                        a.name,
                        m.entity_name(l.entity)
                    ),
                    sel,
                );
                break;
            }
        }
        let functional = valid.iter().filter(|(_, l)| !l.card.is_many()).count();
        if valid.len() == 2 {
            let both_11 = valid.iter().all(|(_, l)| l.card == Card::new(1, Some(1)));
            if both_11 {
                warn(
                    format!("« {} » est en 1,1 des deux côtés : les deux entités n'en font peut-être qu'une.", a.name),
                    sel,
                );
            }
            if functional > 0 && !a.attrs.is_empty() && a.conversion != Conversion::Table && rel == 0 {
                warn(
                    format!(
                        "« {} » a une patte x,1 mais porte des attributs : en Merise, ils appartiennent plutôt à l'entité côté x,1.",
                        a.name
                    ),
                    sel,
                );
            }
        } else if functional > 0 {
            warn(
                format!(
                    "L'association {}-aire « {} » a une patte x,1 : elle devrait être décomposée en associations binaires.",
                    valid.len(),
                    a.name
                ),
                sel,
            );
        }
    }

    // --- Héritages ---
    for h in &m.inheritances {
        let sel = Some(Sel::Inh(h.id));
        if h.children.contains(&h.parent) {
            err(format!("« {} » ne peut pas hériter d'elle-même.", m.entity_name(h.parent)), sel);
        }
        // Remonte les mères depuis le parent : retomber sur une fille = cycle.
        let mut cur = h.parent;
        for _ in 0..m.inheritances.len() + 1 {
            match m.inheritances.iter().find(|x| x.children.contains(&cur)) {
                Some(up) if h.children.contains(&up.parent) => {
                    err(format!("Héritage circulaire autour de « {} ».", m.entity_name(h.parent)), sel);
                    break;
                }
                Some(up) => cur = up.parent,
                None => break,
            }
        }
    }
    let mut parents: HashMap<u32, usize> = HashMap::new();
    for h in &m.inheritances {
        for c in &h.children {
            *parents.entry(*c).or_default() += 1;
        }
    }
    for (c, n) in parents {
        if n > 1 {
            err(format!("« {} » a {n} entités mères : l'héritage multiple n'est pas pris en charge.", m.entity_name(c)), Some(Sel::Entity(c)));
        }
    }

    // --- Contraintes ---
    for c in &m.constraints {
        if c.targets.len() < 2 {
            warn("Une contrainte inter-associations doit viser au moins deux associations.".into(), Some(Sel::Constraint(c.id)));
        }
    }

    // --- MLD ---
    for w in &mld.warnings {
        if !w.contains("n'a pas d'identifiant") && !w.contains("moins de deux liens") {
            warn(format!("MLD : {w}"), None);
        }
    }
    if let Some(cycle) = mandatory_cycle(&mld) {
        warn(
            format!(
                "MLD : clés étrangères obligatoires en boucle ({}) : impossible d'insérer la première ligne. Passez un lien en 0,1.",
                cycle.join(" → ")
            ),
            None,
        );
    }

    out.extend(issues_w);
    out
}

/// Cycle de clés étrangères NOT NULL entre tables distinctes (insertion impossible).
fn mandatory_cycle(mld: &Mld) -> Option<Vec<String>> {
    let edges: HashMap<&str, Vec<&str>> = mld
        .tables
        .iter()
        .map(|t| {
            let to = t
                .fks
                .iter()
                .filter(|f| f.ref_table != t.name && f.columns.iter().all(|c| t.col(c).map_or(false, |c| c.not_null)))
                .map(|f| f.ref_table.as_str())
                .collect();
            (t.name.as_str(), to)
        })
        .collect();
    fn dfs<'a>(n: &'a str, e: &HashMap<&'a str, Vec<&'a str>>, path: &mut Vec<&'a str>, done: &mut HashSet<&'a str>) -> Option<Vec<String>> {
        if let Some(i) = path.iter().position(|p| *p == n) {
            let mut c: Vec<String> = path[i..].iter().map(|s| s.to_string()).collect();
            c.push(n.to_string());
            return Some(c);
        }
        if !done.insert(n) {
            return None;
        }
        path.push(n);
        for &next in e.get(n).into_iter().flatten() {
            if let Some(c) = dfs(next, e, path, done) {
                return Some(c);
            }
        }
        path.pop();
        None
    }
    let mut done = HashSet::new();
    for t in &mld.tables {
        if let Some(c) = dfs(&t.name, &edges, &mut vec![], &mut done) {
            return Some(c);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msgs(m: &Mcd) -> Vec<String> {
        check(m).into_iter().map(|i| format!("{:?}: {}", i.level, i.msg)).collect()
    }

    #[test]
    fn exemple_sans_erreur() {
        let v = msgs(&example());
        assert!(v.is_empty(), "{v:#?}");
    }

    #[test]
    fn erreurs_detectees() {
        let mut m = example();
        let a = &mut m.associations[0];
        a.links[0].card = Card::new(3, Some(2));
        let solo = m.add_assoc("Seule", [0.0, 0.0]);
        let c = m.entities[0].id;
        m.assoc_mut(solo).unwrap().links.push(Link { entity: c, ..Default::default() });
        m.add_entity("client", [0.0, 0.0]);
        let v = msgs(&m);
        let has = |s: &str| v.iter().any(|x| x.contains(s));
        assert!(has("minimum > maximum"), "{v:#?}");
        assert!(has("au moins deux entités"), "{v:#?}");
        assert!(has("même table"), "{v:#?}");
    }

    #[test]
    fn boucle_obligatoire() {
        let mut m = Mcd::default();
        let x = m.add_entity("A", [0.0, 0.0]);
        let y = m.add_entity("B", [0.0, 0.0]);
        for (n, from, to) in [("R1", x, y), ("R2", y, x)] {
            let a = m.add_assoc(n, [0.0, 0.0]);
            m.assoc_mut(a).unwrap().links = vec![
                Link { entity: from, card: Card::new(1, Some(1)), ..Default::default() },
                Link { entity: to, card: Card::new(0, None), ..Default::default() },
            ];
        }
        let v = msgs(&m);
        assert!(v.iter().any(|x| x.contains("en boucle")), "{v:#?}");
    }
}

#[cfg(test)]
mod bench {
    #[test]
    #[ignore]
    fn mesure_gros_modele() {
        use crate::model::*;
        let mut m = Mcd::default();
        let n: usize = std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(400);
        let ids: Vec<u32> = (0..n).map(|i| {
            let id = m.add_entity(&format!("Entite{i}"), [i as f32 * 10.0, 0.0]);
            let e = m.entity_mut(id).unwrap();
            for k in 0..6 { e.attrs.push(Attribute { name: format!("champ{k}"), ..Default::default() }); }
            id
        }).collect();
        for i in 0..n {
            let a = m.add_assoc(&format!("Assoc{i}"), [0.0, 0.0]);
            m.assoc_mut(a).unwrap().links = vec![
                Link { entity: ids[i], card: Card::new(1, Some(1)), ..Default::default() },
                Link { entity: ids[(i * 7 + 3) % n], card: Card::new(0, None), ..Default::default() },
            ];
        }
        let t = std::time::Instant::now(); let _ = super::check(&m); eprintln!("check   : {:?}", t.elapsed());
        let t = std::time::Instant::now(); let mld = crate::mld::convert(&m); eprintln!("convert : {:?}", t.elapsed());
        let t = std::time::Instant::now(); let _ = crate::sql::generate(&mld, &Default::default()); eprintln!("sql     : {:?}", t.elapsed());
        let th = crate::theme::Theme::default();
        let measure = |t: &str, s: f32| t.chars().count() as f32 * s * 0.55;
        let v = crate::scene::ViewOpts { show_attrs: true, show_types: false };
        let t = std::time::Instant::now(); let _ = crate::scene::build_mcd(&m, &th, &v, &[], &measure); eprintln!("scene mcd: {:?}", t.elapsed());
        let t = std::time::Instant::now(); let _ = crate::scene::build_mld(&mld, &th, None, &measure); eprintln!("scene mld: {:?}", t.elapsed());
        let t = std::time::Instant::now(); let c = m.clone(); eprintln!("clone   : {:?}", t.elapsed());
        let t = std::time::Instant::now(); let _ = c == m; eprintln!("egalite : {:?}", t.elapsed());
    }
}
