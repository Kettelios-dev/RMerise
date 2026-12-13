//! Génération du script SQL (modèle physique) pour plusieurs SGBD.

use crate::mld::{Column, Mld};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dialect {
    MySql,
    PostgreSql,
    Sqlite,
    SqlServer,
    Oracle,
}

impl Dialect {
    pub const ALL: [Dialect; 5] =
        [Dialect::MySql, Dialect::PostgreSql, Dialect::Sqlite, Dialect::SqlServer, Dialect::Oracle];
    pub fn label(self) -> &'static str {
        match self {
            Dialect::MySql => "MySQL / MariaDB",
            Dialect::PostgreSql => "PostgreSQL",
            Dialect::Sqlite => "SQLite",
            Dialect::SqlServer => "SQL Server",
            Dialect::Oracle => "Oracle",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SqlOptions {
    pub dialect: Dialect,
    pub drop: bool,
    /// Cardinalités minimales : vues de contrôle (+ déclencheurs différés sous PostgreSQL).
    pub card_min: bool,
}

impl Default for SqlOptions {
    fn default() -> Self {
        SqlOptions { dialect: Dialect::MySql, drop: false, card_min: false }
    }
}

const INTS: [&str; 6] = ["INT", "INTEGER", "BIGINT", "SMALLINT", "TINYINT", "MEDIUMINT"];
const NUMERIC: [&str; 4] = ["DECIMAL", "FLOAT", "DOUBLE", "NUMERIC"];

fn q(d: Dialect, n: &str) -> String {
    match d {
        Dialect::MySql => format!("`{n}`"),
        Dialect::SqlServer => format!("[{n}]"),
        _ => format!("\"{n}\""),
    }
}

fn map_type(d: Dialect, c: &Column) -> String {
    let t = c.typ.to_uppercase();
    let s = c.size.trim();
    let sized = |name: &str| if s.is_empty() { name.to_string() } else { format!("{name}({s})") };
    let is_int = INTS.contains(&t.as_str());
    match d {
        Dialect::MySql => {
            let mut r = if t == "BOOLEAN" { "TINYINT(1)".into() } else { sized(&t) };
            if c.unsigned && (is_int || NUMERIC.contains(&t.as_str())) {
                r += " UNSIGNED";
            }
            r
        }
        Dialect::PostgreSql => match t.as_str() {
            "TINYINT" => "SMALLINT".into(),
            "MEDIUMINT" => "INT".into(),
            "DOUBLE" => "DOUBLE PRECISION".into(),
            "FLOAT" => "REAL".into(),
            "DATETIME" => "TIMESTAMP".into(),
            "BLOB" => "BYTEA".into(),
            _ if is_int => t,
            "TEXT" | "DATE" | "BOOLEAN" | "TIMESTAMP" | "TIME" => t,
            _ => sized(&t),
        },
        Dialect::Sqlite => {
            if is_int {
                "INTEGER".into()
            } else {
                sized(&t)
            }
        }
        Dialect::SqlServer => match t.as_str() {
            "BOOLEAN" => "BIT".into(),
            "DOUBLE" => "FLOAT".into(),
            "TEXT" => "NVARCHAR(MAX)".into(),
            "BLOB" => "VARBINARY(MAX)".into(),
            "TIMESTAMP" => "DATETIME2".into(),
            "MEDIUMINT" => "INT".into(),
            "VARCHAR" => sized("NVARCHAR"),
            _ if is_int => t,
            _ => sized(&t),
        },
        Dialect::Oracle => match t.as_str() {
            "VARCHAR" => sized("VARCHAR2"),
            "TEXT" => "CLOB".into(),
            "BOOLEAN" => "NUMBER(1)".into(),
            "TINYINT" | "SMALLINT" => "NUMBER(5)".into(),
            "INT" | "INTEGER" | "MEDIUMINT" => "NUMBER(10)".into(),
            "BIGINT" => "NUMBER(19)".into(),
            "DOUBLE" => "BINARY_DOUBLE".into(),
            "FLOAT" => "BINARY_FLOAT".into(),
            "DATETIME" | "TIME" => "TIMESTAMP".into(),
            "DECIMAL" | "NUMERIC" => sized("NUMBER"),
            _ => sized(&t),
        },
    }
}

/// Chaîne SQL entre quotes. MySQL traite aussi « \ » comme caractère d'échappement :
/// sans le doubler, « C:\temp\ » fermerait mal la chaîne.
fn str_lit(d: Dialect, s: &str) -> String {
    let s = if d == Dialect::MySql { s.replace('\\', "\\\\") } else { s.to_string() };
    format!("'{}'", s.replace('\'', "''"))
}

/// Valeur par défaut : brute si nombre, mot-clé, appel de fonction (« now() ») ou déjà entre quotes, sinon quotée.
fn literal(d: Dialect, v: &str) -> String {
    let v = v.trim();
    let up = v.to_uppercase();
    let call = v.ends_with(')')
        && v.split_once('(').is_some_and(|(f, _)| !f.is_empty() && f.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let raw = v.parse::<f64>().is_ok()
        || (v.starts_with('\'') && v.ends_with('\'') && v.len() >= 2)
        || call
        || ["NULL", "TRUE", "FALSE", "CURRENT_TIMESTAMP", "CURRENT_DATE", "CURRENT_TIME"].contains(&up.as_str());
    if raw {
        v.to_string()
    } else {
        str_lit(d, v)
    }
}

/// Ordre de création : une table après celles qu'elle référence (cycles en fin).
fn topo(mld: &Mld) -> Vec<usize> {
    let idx: HashMap<&str, usize> = mld.tables.iter().enumerate().map(|(i, t)| (t.name.as_str(), i)).collect();
    let mut done = vec![false; mld.tables.len()];
    let mut order = vec![];
    loop {
        let mut progress = false;
        for (i, t) in mld.tables.iter().enumerate() {
            if done[i] {
                continue;
            }
            let ready = t.fks.iter().all(|f| f.ref_table == t.name || idx.get(f.ref_table.as_str()).map_or(true, |&j| done[j]));
            if ready {
                done[i] = true;
                order.push(i);
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    order.extend((0..mld.tables.len()).filter(|&i| !done[i]));
    order
}

pub fn generate(mld: &Mld, o: &SqlOptions) -> String {
    let d = o.dialect;
    let list = |cols: &[String]| cols.iter().map(|c| q(d, c)).collect::<Vec<_>>().join(", ");
    let mut out = format!("-- Script généré par Rmerise ({})\n\n", d.label());
    let order = topo(mld);

    if d == Dialect::Sqlite {
        out += "PRAGMA foreign_keys = ON;\n\n";
    }
    if o.drop {
        if d == Dialect::MySql {
            out += "SET FOREIGN_KEY_CHECKS = 0;\n";
        }
        for &i in order.iter().rev() {
            let n = q(d, &mld.tables[i].name);
            out += &match d {
                Dialect::PostgreSql => format!("DROP TABLE IF EXISTS {n} CASCADE;\n"),
                Dialect::Oracle => format!(
                    "BEGIN EXECUTE IMMEDIATE 'DROP TABLE {n} CASCADE CONSTRAINTS'; EXCEPTION WHEN OTHERS THEN NULL; END;\n/\n"
                ),
                _ => format!("DROP TABLE IF EXISTS {n};\n"),
            };
        }
        if d == Dialect::MySql {
            out += "SET FOREIGN_KEY_CHECKS = 1;\n";
        }
        out += "\n";
    }

    let mut fk_names = HashSet::new();
    let mut fk_name = |table: &str, reft: &str| {
        let base = format!("fk_{table}_{reft}");
        let mut n = base.clone();
        let mut i = 2;
        while !fk_names.insert(n.clone()) {
            n = format!("{base}_{i}");
            i += 1;
        }
        n
    };
    let mut alters = String::new();

    for &i in &order {
        let t = &mld.tables[i];
        let inline_pk = d == Dialect::Sqlite
            && t.pk.len() == 1
            && t.col(&t.pk[0]).map_or(false, |c| c.auto_increment);
        let mut lines = vec![];
        for c in &t.columns {
            if inline_pk && c.name == t.pk[0] {
                lines.push(format!("    {} INTEGER PRIMARY KEY AUTOINCREMENT", q(d, &c.name)));
                continue;
            }
            let mut l = format!("    {} {}", q(d, &c.name), map_type(d, c));
            if c.auto_increment {
                l += match d {
                    Dialect::MySql => " AUTO_INCREMENT",
                    Dialect::PostgreSql | Dialect::Oracle => " GENERATED BY DEFAULT AS IDENTITY",
                    Dialect::SqlServer => " IDENTITY(1,1)",
                    Dialect::Sqlite => "",
                };
            } else if !c.default.trim().is_empty() {
                l += &format!(" DEFAULT {}", literal(d, &c.default));
            }
            if c.not_null {
                l += " NOT NULL";
            }
            if d == Dialect::MySql && !c.comment.trim().is_empty() {
                l += &format!(" COMMENT {}", str_lit(d, &c.comment));
            }
            lines.push(l);
        }
        if !t.pk.is_empty() && !inline_pk {
            lines.push(format!("    CONSTRAINT {} PRIMARY KEY ({})", q(d, &format!("pk_{}", t.name)), list(&t.pk)));
        }
        let mut uniques: Vec<Vec<String>> = t.uniques.clone();
        for c in t.columns.iter().filter(|c| c.unique) {
            uniques.push(vec![c.name.clone()]);
        }
        uniques.retain(|u| *u != t.pk);
        uniques.dedup();
        for (k, u) in uniques.iter().enumerate() {
            lines.push(format!("    CONSTRAINT {} UNIQUE ({})", q(d, &format!("uq_{}_{}", t.name, k + 1)), list(u)));
        }
        let mut ck = 0;
        let mut check = |lines: &mut Vec<String>, expr: String| {
            ck += 1;
            lines.push(format!("    CONSTRAINT {} CHECK ({expr})", q(d, &format!("ck_{}_{ck}", t.name))));
        };
        for r in &t.ranks {
            let rc = q(d, &r.col);
            check(&mut lines, format!("{rc} BETWEEN 1 AND {}", r.max));
            if let (true, Some(f)) = (r.nullable, r.fk.first()) {
                let f = q(d, f);
                check(&mut lines, format!("({f} IS NULL AND {rc} IS NULL) OR ({f} IS NOT NULL AND {rc} IS NOT NULL)"));
            }
        }
        for f in &t.fks {
            let name = fk_name(&t.name, &f.ref_table);
            let body = format!(
                "CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {} ({})",
                q(d, &name),
                list(&f.columns),
                q(d, &f.ref_table),
                list(&f.ref_columns)
            );
            if d == Dialect::Sqlite {
                lines.push(format!("    {body}"));
            } else {
                alters += &format!("ALTER TABLE {} ADD {body};\n", q(d, &t.name));
            }
        }
        let suffix = if d == Dialect::MySql { " ENGINE=InnoDB DEFAULT CHARSET=utf8mb4" } else { "" };
        out += &format!("CREATE TABLE {} (\n{}\n){suffix};\n\n", q(d, &t.name), lines.join(",\n"));
    }
    out += &alters;
    out += &min_section(mld, o);
    if !mld.notes.is_empty() {
        out += "\n";
        for n in &mld.notes {
            out += &format!("-- {n}\n");
        }
    }
    out
}

/// Cardinalités minimales (1,n, 2,5…) : impossibles en CHECK, car il faut compter des lignes
/// d'une autre table, et seulement à la fin de la transaction (le parent est inséré avant ses lignes).
fn min_section(mld: &Mld, o: &SqlOptions) -> String {
    if mld.min_rules.is_empty() {
        return String::new();
    }
    let d = o.dialect;
    let mut out = String::from("\n-- ===== Cardinalités minimales =====\n");
    if !o.card_min {
        for r in &mld.min_rules {
            out += &format!("-- {} (non vérifiée : option « Cardinalités minimales »)\n", r.text);
        }
        return out;
    }
    if d == Dialect::PostgreSql {
        out += "-- Déclencheurs différés : contrôle à la validation (COMMIT) de la transaction,\n\
                -- pour pouvoir insérer le parent puis ses lignes dans la même transaction.\n";
    } else {
        out += &format!(
            "-- {} ne sait pas différer un déclencheur jusqu'au COMMIT : un déclencheur immédiat empêcherait\n\
             -- d'insérer une ligne avant ses lignes liées (ou de la supprimer). Les vues ci-dessous listent\n\
             -- les lignes en infraction : à interroger avant de valider une transaction (ou par l'application).\n",
            d.label()
        );
    }
    for (n, r) in mld.min_rules.iter().enumerate() {
        let n = n + 1;
        let cond = |cv: &str, pv: &str| {
            r.child_cols
                .iter()
                .zip(&r.parent_cols)
                .map(|(c, p)| format!("{cv}.{} = {pv}.{}", q(d, c), q(d, p)))
                .collect::<Vec<_>>()
                .join(" AND ")
        };
        let count = |pv: &str| format!("(SELECT COUNT(*) FROM {} c WHERE {})", q(d, &r.child), cond("c", pv));
        out += &format!("\n-- {}\n", r.text);
        let view = q(d, &format!("v_min_{}_{n}", r.child.to_lowercase()));
        let create = match d {
            Dialect::Sqlite => "CREATE VIEW IF NOT EXISTS",
            Dialect::SqlServer => "GO\nCREATE OR ALTER VIEW",
            _ => "CREATE OR REPLACE VIEW",
        };
        let pcols: Vec<String> = r.parent_cols.iter().map(|c| format!("p.{}", q(d, c))).collect();
        out += &format!(
            "{create} {view} AS\nSELECT {}, {} AS nb_liens\nFROM {} p\nWHERE {} < {};\n",
            pcols.join(", "),
            count("p"),
            q(d, &r.parent),
            count("p"),
            r.min
        );
        if d == Dialect::SqlServer {
            out += "GO\n";
        }
        if d == Dialect::PostgreSql {
            let msg = str_lit(d, &r.text);
            let base = format!("min_{}_{n}", r.child.to_lowercase());
            let (fp, fc) = (q(d, &format!("fn_{base}_parent")), q(d, &format!("fn_{base}_lien")));
            let exists_parent = format!(
                "EXISTS (SELECT 1 FROM {} p WHERE {})",
                q(d, &r.parent),
                r.parent_cols.iter().zip(&r.child_cols).map(|(p, c)| format!("p.{} = OLD.{}", q(d, p), q(d, c))).collect::<Vec<_>>().join(" AND ")
            );
            out += &format!(
                "CREATE OR REPLACE FUNCTION {fp}() RETURNS trigger AS $$\nBEGIN\n    IF {} < {} THEN\n        RAISE EXCEPTION {msg};\n    END IF;\n    RETURN NULL;\nEND;\n$$ LANGUAGE plpgsql;\n",
                count("NEW"),
                r.min
            );
            out += &format!(
                "CREATE CONSTRAINT TRIGGER {} AFTER INSERT OR UPDATE ON {}\n    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION {fp}();\n",
                q(d, &format!("trg_{base}_parent")),
                q(d, &r.parent)
            );
            // Côté lignes liées : après suppression / modification, le parent d'origine doit garder son minimum.
            let old_count = format!(
                "(SELECT COUNT(*) FROM {} c WHERE {})",
                q(d, &r.child),
                r.child_cols.iter().map(|c| format!("c.{0} = OLD.{0}", q(d, c))).collect::<Vec<_>>().join(" AND ")
            );
            out += &format!(
                "CREATE OR REPLACE FUNCTION {fc}() RETURNS trigger AS $$\nBEGIN\n    IF {exists_parent} AND {old_count} < {} THEN\n        RAISE EXCEPTION {msg};\n    END IF;\n    RETURN NULL;\nEND;\n$$ LANGUAGE plpgsql;\n",
                r.min
            );
            out += &format!(
                "CREATE CONSTRAINT TRIGGER {} AFTER DELETE OR UPDATE ON {}\n    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION {fc}();\n",
                q(d, &format!("trg_{base}_lien")),
                q(d, &r.child)
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mld::convert, model::example};

    #[test]
    fn tous_les_dialectes() {
        let mld = convert(&example());
        for d in Dialect::ALL {
            let s = generate(&mld, &SqlOptions { dialect: d, drop: true, card_min: true });
            assert_eq!(s.matches("CREATE TABLE").count(), mld.tables.len(), "{s}");
            assert!(s.contains("FOREIGN KEY"));
        }
        let mut m = example();
        m.associations.iter_mut().find(|a| a.name == "Contenir").unwrap().links[1].card =
            crate::model::Card::new(0, Some(5));
        let s = generate(&convert(&m), &SqlOptions { dialect: Dialect::PostgreSql, drop: false, card_min: true });
        assert!(s.contains("CHECK (\"rang_ref_produit\" BETWEEN 1 AND 5)"), "{s}");
        assert!(s.contains("UNIQUE (\"ref_produit\", \"rang_ref_produit\")"), "{s}");
        // Contenir 1,n côté Commande : vue + déclencheurs différés.
        assert!(s.contains("CREATE CONSTRAINT TRIGGER \"trg_min_contenir_1_parent\" AFTER INSERT OR UPDATE ON \"Commande\""), "{s}");
        assert!(s.contains("WHERE c.\"id_commande\" = p.\"id_commande\""), "{s}");
        assert!(s.contains("DEFERRABLE INITIALLY DEFERRED"));
        let my = generate(&convert(&m), &SqlOptions { dialect: Dialect::MySql, drop: false, card_min: true });
        assert!(my.contains("CREATE OR REPLACE VIEW `v_min_contenir_1`") && !my.contains("TRIGGER"), "{my}");
        let my = generate(&mld, &SqlOptions::default());
        // Client est créée avant Commande qui la référence.
        assert!(my.find("CREATE TABLE `Client`").unwrap() < my.find("CREATE TABLE `Commande`").unwrap());
        assert!(my.contains("AUTO_INCREMENT"));
    }

    #[test]
    fn valeurs_par_defaut() {
        let pg = Dialect::PostgreSql;
        assert_eq!(literal(pg, "12"), "12");
        assert_eq!(literal(pg, "abc"), "'abc'");
        assert_eq!(literal(pg, "now()"), "now()");
        assert_eq!(literal(pg, "l'eau"), "'l''eau'");
        // une parenthèse en fin de texte ne suffit pas à en faire une fonction
        assert_eq!(literal(pg, "Paris (France)"), "'Paris (France)'");
        assert_eq!(literal(pg, "(1)"), "'(1)'");
        // MySQL : la barre oblique inverse est doublée, sinon elle échappe la quote finale
        assert_eq!(literal(Dialect::MySql, "C:\\temp\\"), "'C:\\\\temp\\\\'");
        assert_eq!(literal(pg, "C:\\temp\\"), "'C:\\temp\\'");
    }
}
