//! Serveur MCP (Model Context Protocol) sur l'entrée/sortie standard : `rmerise --mcp`.
//! Un assistant (Claude…) lit et modifie des fichiers .rmerise ; la fenêtre de Rmerise
//! qui a le fichier ouvert le recharge automatiquement.

use crate::check::{self, Level};
use crate::dict::{norm, parse_card};
use crate::model::*;
use crate::sql::{Dialect, SqlOptions};
use crate::{mld, reverse, sql};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;

const INSTRUCTIONS: &str = "Rmerise : modélisation Merise (MCD → MLD → SQL). Chaque outil prend « chemin », \
le fichier .rmerise (absolu). Commencez par lire_modele (ou creer_modele). Les cardinalités s'écrivent \
« 0,1 », « 1,1 », « 0,n », « 1,n » ou « 2,5 » : nombre de fois qu'UNE occurrence de l'entité participe à \
l'association. Après une modification, appelez verifier. Si le fichier est ouvert dans Rmerise, la fenêtre \
se met à jour toute seule.";

pub fn serve() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}})),
        };
        if let Some(r) = reply {
            let _ = writeln!(out, "{r}");
            let _ = out.flush();
        }
    }
}

/// Traite un message JSON-RPC ; None pour une notification (pas de réponse).
fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    let method = msg["method"].as_str().unwrap_or("");
    let p = &msg["params"];
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": p["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "rmerise", "version": env!("CARGO_PKG_VERSION")},
            "instructions": INSTRUCTIONS,
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools() })),
        "tools/call" => {
            let args = p.get("arguments").cloned().unwrap_or(json!({}));
            let r = call(p["name"].as_str().unwrap_or(""), &args);
            let (text, err) = match r {
                Ok(t) => (t, false),
                Err(e) => (e, true),
            };
            Ok(json!({"content": [{"type": "text", "text": text}], "isError": err}))
        }
        _ => Err(json!({"code": -32601, "message": format!("méthode inconnue : {method}")})),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
    })
}

// ---------- Description des outils ----------

fn tools() -> Value {
    let chemin = json!({"type": "string", "description": "Chemin absolu du fichier .rmerise"});
    let attr = json!({
        "type": "object",
        "properties": {
            "nom": {"type": "string"},
            "type": {"type": "string", "description": "INT, VARCHAR, DATE, DECIMAL, BOOLEAN, TEXT… (défaut VARCHAR)"},
            "taille": {"type": "string", "description": "ex. « 50 » ou « 10,2 »"},
            "cle": {"type": "boolean", "description": "Fait partie de l'identifiant (clé primaire)"},
            "obligatoire": {"type": "boolean"},
            "unique": {"type": "boolean"},
            "auto_increment": {"type": "boolean"},
            "defaut": {"type": "string"},
            "commentaire": {"type": "string"}
        },
        "required": ["nom"]
    });
    let lien = json!({
        "type": "object",
        "properties": {
            "entite": {"type": "string"},
            "cardinalite": {"type": "string", "description": "« 0,1 », « 1,1 », « 0,n », « 1,n », « 2,5 »…"},
            "role": {"type": "string", "description": "Utile si l'association relie deux fois la même entité"},
            "identifiant_relatif": {"type": "boolean"}
        },
        "required": ["entite", "cardinalite"]
    });
    let tool = |name: &str, desc: &str, props: Value, req: &[&str]| {
        json!({"name": name, "description": desc, "inputSchema": {"type": "object", "properties": props, "required": req}})
    };
    json!([
        tool("lire_modele", "Résumé lisible du MCD : entités, attributs, associations, cardinalités, héritages.",
            json!({"chemin": chemin}), &["chemin"]),
        tool("creer_modele", "Crée un fichier .rmerise vide (refuse d'écraser un fichier existant).",
            json!({"chemin": chemin, "nom": {"type": "string"}}), &["chemin"]),
        tool("definir_entite", "Crée ou modifie une entité. « attributs », s'il est donné, remplace toute la liste. Une nouvelle entité sans attributs reçoit un identifiant id_<nom>.",
            json!({"chemin": chemin, "nom": {"type": "string"}, "nouveau_nom": {"type": "string"},
                   "attributs": {"type": "array", "items": attr}, "commentaire": {"type": "string"}}), &["chemin", "nom"]),
        tool("definir_association", "Crée ou modifie une association. « liens », s'il est donné, remplace toutes les pattes ; les entités doivent exister. « attributs » remplace les attributs portés.",
            json!({"chemin": chemin, "nom": {"type": "string"}, "nouveau_nom": {"type": "string"},
                   "liens": {"type": "array", "items": lien}, "attributs": {"type": "array", "items": attr}}), &["chemin", "nom"]),
        tool("definir_heritage", "Déclare un héritage : entités filles d'une entité mère (créées si absentes).",
            json!({"chemin": chemin, "mere": {"type": "string"}, "filles": {"type": "array", "items": {"type": "string"}},
                   "contrainte": {"type": "string", "enum": ["aucune", "X", "T", "XT"]}}), &["chemin", "mere", "filles"]),
        tool("supprimer", "Supprime une entité (et ses liens) ou une association, par son nom.",
            json!({"chemin": chemin, "nom": {"type": "string"}}), &["chemin", "nom"]),
        tool("verifier", "Vérifie le modèle (cardinalités, identifiants, noms, règles de Merise, MLD).",
            json!({"chemin": chemin}), &["chemin"]),
        tool("generer_mld", "Modèle logique en notation textuelle : Table (cle*, attribut, #cle_etrangere).",
            json!({"chemin": chemin}), &["chemin"]),
        tool("generer_sql", "Script SQL de création des tables.",
            json!({"chemin": chemin,
                   "sgbd": {"type": "string", "enum": ["mysql", "postgresql", "sqlite", "sqlserver", "oracle"]},
                   "drop": {"type": "boolean", "description": "Commencer par supprimer les tables existantes"},
                   "cardinalites_minimales": {"type": "boolean", "description": "Vues de contrôle (+ déclencheurs sous PostgreSQL)"}}),
            &["chemin"]),
        tool("importer_sql", "Rétro-conception : crée un MCD à partir d'un script SQL (CREATE TABLE…).",
            json!({"chemin": chemin, "script": {"type": "string"}, "ecraser": {"type": "boolean"}}), &["chemin", "script"]),
    ])
}

// ---------- Exécution ----------

fn s<'a>(a: &'a Value, k: &str) -> Option<&'a str> {
    a.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|v| !v.is_empty())
}

fn b(a: &Value, k: &str) -> bool {
    a.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn load(a: &Value) -> Result<(Mcd, &Path), String> {
    let p = Path::new(s(a, "chemin").ok_or("paramètre « chemin » manquant")?);
    Ok((Mcd::load(p)?, p))
}

fn attrs_of(v: &Value) -> Result<Vec<Attribute>, String> {
    let list = v.as_array().ok_or("« attributs » doit être une liste")?;
    list.iter()
        .map(|x| {
            let nom = s(x, "nom").ok_or("attribut sans « nom »")?;
            let typ = s(x, "type").unwrap_or("VARCHAR").to_uppercase();
            let taille = match s(x, "taille") {
                Some(t) => t.to_string(),
                None if typ == "VARCHAR" => "50".into(),
                None => String::new(),
            };
            Ok(Attribute {
                name: nom.into(),
                typ,
                size: taille,
                identifier: b(x, "cle"),
                not_null: b(x, "obligatoire"),
                unique: b(x, "unique"),
                auto_increment: b(x, "auto_increment"),
                default: s(x, "defaut").unwrap_or("").into(),
                comment: s(x, "commentaire").unwrap_or("").into(),
                ..Default::default()
            })
        })
        .collect()
}

fn entity_id(m: &Mcd, name: &str) -> Result<u32, String> {
    m.entities.iter().find(|e| norm(&e.name) == norm(name)).map(|e| e.id).ok_or_else(|| {
        let names: Vec<&str> = m.entities.iter().map(|e| e.name.as_str()).collect();
        format!("entité « {name} » inconnue (entités : {})", names.join(", "))
    })
}

fn call(name: &str, a: &Value) -> Result<String, String> {
    match name {
        "lire_modele" => Ok(summary(&load(a)?.0)),
        "creer_modele" => {
            let p = Path::new(s(a, "chemin").ok_or("paramètre « chemin » manquant")?);
            if p.exists() {
                return Err(format!("{} existe déjà : utilisez lire_modele.", p.display()));
            }
            let m = Mcd { name: s(a, "nom").unwrap_or("Modèle").into(), ..Default::default() };
            m.save(p)?;
            Ok(format!("Modèle créé : {}", p.display()))
        }
        "definir_entite" => {
            let (mut m, p) = load(a)?;
            let nom = s(a, "nom").ok_or("« nom » manquant")?;
            let id = match entity_id(&m, nom) {
                Ok(id) => id,
                Err(_) => {
                    let pos = m.free_pos();
                    m.add_entity(nom, pos)
                }
            };
            let attrs = a.get("attributs").map(attrs_of).transpose()?;
            let e = m.entity_mut(id).unwrap();
            if let Some(n) = s(a, "nouveau_nom") {
                sync_id(&e.name.clone(), n, &mut e.attrs);
                e.name = n.into();
            }
            if let Some(at) = attrs {
                e.attrs = at;
            }
            if let Some(c) = s(a, "commentaire") {
                e.comment = c.into();
            }
            let line = entity_line(e);
            m.save(p)?;
            Ok(format!("Entité enregistrée : {line}"))
        }
        "definir_association" => {
            let (mut m, p) = load(a)?;
            let nom = s(a, "nom").ok_or("« nom » manquant")?;
            let links = match a.get("liens") {
                Some(v) => {
                    let list = v.as_array().ok_or("« liens » doit être une liste")?;
                    let mut out = vec![];
                    for l in list {
                        let ent = entity_id(&m, s(l, "entite").ok_or("lien sans « entite »")?)?;
                        let txt = s(l, "cardinalite").ok_or("lien sans « cardinalite »")?;
                        let card = parse_card(txt).ok_or_else(|| format!("cardinalité « {txt} » illisible (ex. 0,n)"))?;
                        let relative = b(l, "identifiant_relatif");
                        if relative && card != Card::new(1, Some(1)) {
                            return Err("un identifiant relatif exige la cardinalité 1,1".into());
                        }
                        out.push(Link { entity: ent, card, role: s(l, "role").unwrap_or("").into(), relative, ..Default::default() });
                    }
                    Some(out)
                }
                None => None,
            };
            let attrs = a.get("attributs").map(attrs_of).transpose()?;
            let existing = m.associations.iter().find(|x| norm(&x.name) == norm(nom)).map(|x| x.id);
            let id = match existing {
                Some(id) => id,
                None => {
                    let pos = links.as_deref().and_then(|l| between(&m, l)).unwrap_or_else(|| m.free_pos());
                    m.add_assoc(nom, pos)
                }
            };
            let x = m.assoc_mut(id).unwrap();
            if let Some(n) = s(a, "nouveau_nom") {
                x.name = n.into();
            }
            if let Some(l) = links {
                x.links = l;
                x.conversion = Conversion::Auto;
            }
            if let Some(at) = attrs {
                x.attrs = at;
            }
            let x = x.clone();
            let line = assoc_line(&m, &x);
            m.save(p)?;
            Ok(format!("Association enregistrée : {line}"))
        }
        "definir_heritage" => {
            let (mut m, p) = load(a)?;
            let mere = entity_id(&m, s(a, "mere").ok_or("« mere » manquante")?)?;
            let filles = a.get("filles").and_then(|v| v.as_array()).ok_or("« filles » doit être une liste")?;
            let mut hid = None;
            for f in filles {
                let f = f.as_str().ok_or("nom de fille invalide")?;
                let c = match entity_id(&m, f) {
                    Ok(c) => c,
                    Err(_) => {
                        let pos = m.free_pos();
                        let c = m.add_entity(f, pos);
                        m.entity_mut(c).unwrap().attrs.clear(); // une fille hérite de l'identifiant
                        c
                    }
                };
                hid = Some(m.add_inheritance(mere, c));
            }
            if let (Some(h), Some(k)) = (hid, s(a, "contrainte")) {
                let kind = InhKind::ALL.into_iter().find(|x| x.label().eq_ignore_ascii_case(k)).unwrap_or_default();
                m.inheritances.iter_mut().find(|x| x.id == h).unwrap().kind = kind;
            }
            m.save(p)?;
            Ok("Héritage enregistré.".into())
        }
        "supprimer" => {
            let (mut m, p) = load(a)?;
            let nom = s(a, "nom").ok_or("« nom » manquant")?;
            if let Ok(id) = entity_id(&m, nom) {
                m.remove_entity(id);
            } else if let Some(id) = m.associations.iter().find(|x| norm(&x.name) == norm(nom)).map(|x| x.id) {
                m.remove_assoc(id);
            } else {
                return Err(format!("aucun objet nommé « {nom} »"));
            }
            m.save(p)?;
            Ok(format!("« {nom} » supprimé."))
        }
        "verifier" => {
            let m = load(a)?.0;
            let issues = check::check(&m);
            if issues.is_empty() {
                return Ok("✔ Aucun problème détecté.".into());
            }
            Ok(issues
                .iter()
                .map(|i| format!("{} {}", if i.level == Level::Erreur { "ERREUR" } else { "Avertissement" }, i.msg))
                .collect::<Vec<_>>()
                .join("\n"))
        }
        "generer_mld" => Ok(mld::convert(&load(a)?.0).to_text()),
        "generer_sql" => {
            let m = load(a)?.0;
            let dialect = match s(a, "sgbd").unwrap_or("mysql").to_lowercase().replace([' ', '_', '-'], "").as_str() {
                "mysql" | "mariadb" => Dialect::MySql,
                "postgresql" | "postgres" | "pg" => Dialect::PostgreSql,
                "sqlite" => Dialect::Sqlite,
                "sqlserver" | "mssql" => Dialect::SqlServer,
                "oracle" => Dialect::Oracle,
                o => return Err(format!("SGBD « {o} » inconnu")),
            };
            let o = SqlOptions { dialect, drop: b(a, "drop"), card_min: b(a, "cardinalites_minimales") };
            Ok(sql::generate(&mld::convert(&m), &o))
        }
        "importer_sql" => {
            let p = Path::new(s(a, "chemin").ok_or("paramètre « chemin » manquant")?);
            if p.exists() && !b(a, "ecraser") {
                return Err(format!("{} existe déjà (passez ecraser=true pour le remplacer).", p.display()));
            }
            let r = reverse::reverse(s(a, "script").ok_or("« script » manquant")?)?;
            r.mcd.save(p)?;
            Ok(format!("{} table(s) importée(s) dans {}.\n\n{}", r.tables, p.display(), summary(&r.mcd)))
        }
        _ => Err(format!("outil inconnu : {name}")),
    }
}

/// Position d'une nouvelle association : au milieu de ses entités, décalée si la place est prise.
fn between(m: &Mcd, links: &[Link]) -> Option<[f32; 2]> {
    let pts: Vec<[f32; 2]> = links.iter().filter_map(|l| m.entity(l.entity)).map(|e| e.pos).collect();
    if pts.is_empty() {
        return None;
    }
    let n = pts.len() as f32;
    let mut p = [pts.iter().map(|q| q[0]).sum::<f32>() / n, pts.iter().map(|q| q[1]).sum::<f32>() / n];
    if pts.len() == 1 || pts.windows(2).all(|w| w[0] == w[1]) {
        p[0] += 220.0; // réflexive : à côté de l'entité
    }
    let busy = |p: [f32; 2]| {
        m.entities.iter().map(|e| e.pos).chain(m.associations.iter().map(|a| a.pos))
            .any(|q| (q[0] - p[0]).abs() < 150.0 && (q[1] - p[1]).abs() < 70.0)
    };
    for _ in 0..20 {
        if !busy(p) {
            break;
        }
        p[1] += 90.0;
    }
    Some(p)
}

// ---------- Résumés ----------

fn attr_text(a: &Attribute) -> String {
    let mut t = a.name.clone();
    if a.identifier {
        t += "*";
    }
    t += &format!(" {}", a.typ);
    if !a.size.is_empty() {
        t += &format!("({})", a.size);
    }
    for (on, w) in [(a.not_null && !a.identifier, "obligatoire"), (a.unique, "unique"), (a.auto_increment, "auto")] {
        if on {
            t += &format!(" {w}");
        }
    }
    t
}

fn entity_line(e: &Entity) -> String {
    format!("{} ({})", e.name, e.attrs.iter().map(attr_text).collect::<Vec<_>>().join(", "))
}

fn assoc_line(m: &Mcd, x: &Association) -> String {
    let links: Vec<String> = x
        .links
        .iter()
        .map(|l| {
            let mut t = format!("{} {}", m.entity_name(l.entity), l.card.label());
            if !l.role.is_empty() {
                t += &format!(" [rôle {}]", l.role);
            }
            if l.relative {
                t += " [identifiant relatif]";
            }
            t
        })
        .collect();
    let mut t = format!("{} : {}", x.name, links.join(" — "));
    if !x.attrs.is_empty() {
        t += &format!(" ; attributs : {}", x.attrs.iter().map(attr_text).collect::<Vec<_>>().join(", "));
    }
    t
}

fn summary(m: &Mcd) -> String {
    let mut t = format!(
        "Modèle « {} » : {} entité(s), {} association(s). (* = identifiant)\n\nEntités :\n",
        m.name,
        m.entities.len(),
        m.associations.len()
    );
    for e in &m.entities {
        t += &format!("- {}\n", entity_line(e));
    }
    t += "\nAssociations (cardinalité = participations d'UNE occurrence de l'entité) :\n";
    for x in &m.associations {
        t += &format!("- {}\n", assoc_line(m, x));
    }
    for h in &m.inheritances {
        let kids: Vec<&str> = h.children.iter().map(|c| m.entity_name(*c)).collect();
        t += &format!("\nHéritage {} : {} ← {}", h.kind.label(), m.entity_name(h.parent), kids.join(", "));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rpc(method: &str, params: Value) -> Value {
        handle(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})).unwrap()
    }

    fn tool(name: &str, args: Value) -> (String, bool) {
        let r = rpc("tools/call", json!({"name": name, "arguments": args}));
        (r["result"]["content"][0]["text"].as_str().unwrap().to_string(), r["result"]["isError"].as_bool().unwrap())
    }

    #[test]
    fn protocole_et_outils() {
        let init = rpc("initialize", json!({"protocolVersion": "2025-06-18"}));
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert!(handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
        assert_eq!(rpc("tools/list", json!({}))["result"]["tools"].as_array().unwrap().len(), 10);

        let f = std::env::temp_dir().join("rmerise_mcp_test.rmerise");
        let _ = std::fs::remove_file(&f);
        let c = f.to_string_lossy().to_string();
        assert!(!tool("creer_modele", json!({"chemin": c, "nom": "Biblio"})).1);
        assert!(tool("creer_modele", json!({"chemin": c})).1, "pas d'écrasement");
        let (t, e) = tool("definir_entite", json!({"chemin": c, "nom": "Livre",
            "attributs": [{"nom": "isbn", "type": "char", "taille": "13", "cle": true}, {"nom": "titre"}]}));
        assert!(!e && t.contains("isbn* CHAR(13)"), "{t}");
        tool("definir_entite", json!({"chemin": c, "nom": "Adhérent"}));
        let (t, e) = tool("definir_association", json!({"chemin": c, "nom": "Emprunter",
            "liens": [{"entite": "adherent", "cardinalite": "0,n"}, {"entite": "Livre", "cardinalite": "0..N"}],
            "attributs": [{"nom": "date_emprunt", "type": "DATE"}]}));
        assert!(!e && t.contains("Adhérent 0,n — Livre 0,n"), "{t}");
        let (t, e) = tool("definir_association", json!({"chemin": c, "nom": "X", "liens": [{"entite": "Auteur", "cardinalite": "1,1"}]}));
        assert!(e && t.contains("inconnue"), "{t}");
        assert_eq!(tool("verifier", json!({"chemin": c})).0, "✔ Aucun problème détecté.");
        assert!(tool("generer_mld", json!({"chemin": c})).0.contains("Emprunter (#id_adherent*, #isbn*, date_emprunt)"));
        let (sq, _) = tool("generer_sql", json!({"chemin": c, "sgbd": "postgresql"}));
        assert!(sq.contains("CREATE TABLE \"Emprunter\""), "{sq}");
        let (t, _) = tool("lire_modele", json!({"chemin": c}));
        assert!(t.contains("Emprunter : Adhérent 0,n — Livre 0,n ; attributs : date_emprunt DATE"), "{t}");
        let (t, _) = tool("definir_entite", json!({"chemin": c, "nom": "Adhérent", "nouveau_nom": "Membre"}));
        assert!(t.contains("Membre (id_membre*"), "{t}");
        assert!(!tool("supprimer", json!({"chemin": c, "nom": "Emprunter"})).1);
        let _ = std::fs::remove_file(&f);
    }
}
