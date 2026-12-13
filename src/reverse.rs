//! Rétro-conception : script SQL (CREATE TABLE / ALTER TABLE) → MLD → MCD.

use crate::mld::{Column, ForeignKey, Table};
use crate::model::*;
use sqlparser::ast::{AlterTableOperation, ColumnDef, ColumnOption, Statement, TableConstraint};
use sqlparser::dialect::{Dialect, GenericDialect, MsSqlDialect, MySqlDialect, PostgreSqlDialect, SQLiteDialect};
use sqlparser::parser::Parser;
use std::collections::{HashMap, HashSet};

pub struct Reverse {
    pub mcd: Mcd,
    pub tables: usize,
    pub skipped: usize,
}

pub fn reverse(sql: &str) -> Result<Reverse, String> {
    let (tables, skipped) = parse_tables(sql);
    if tables.is_empty() {
        return Err("Aucune instruction CREATE TABLE reconnue dans ce script.".into());
    }
    let n = tables.len();
    Ok(Reverse { mcd: tables_to_mcd(tables), tables: n, skipped })
}

/// Découpe sur `;` hors chaînes et identifiants quotés.
fn split_statements(sql: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in sql.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if matches!(ch, '\'' | '"' | '`') => quote = Some(ch),
            None if ch == ';' => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            None => {}
        }
        cur.push(ch);
    }
    out.push(cur);
    out.into_iter()
        .map(|s| {
            s.lines()
                .filter(|l| !matches!(l.trim().to_uppercase().as_str(), "/" | "GO"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|s| !s.trim().is_empty())
        .collect()
}

fn clean_name(s: &str) -> String {
    s.rsplit('.').next().unwrap_or(s).trim_matches(|c| matches!(c, '`' | '"' | '[' | ']')).to_string()
}

fn split_type(s: &str) -> (String, String, bool) {
    let up = s.to_uppercase();
    let unsigned = up.contains("UNSIGNED");
    let up = up.replace("UNSIGNED", "");
    let (base, size) = match up.find('(') {
        Some(i) => {
            let j = up.rfind(')').unwrap_or(up.len());
            (up[..i].trim().to_string(), up[i + 1..j.max(i + 1)].trim().replace(' ', ""))
        }
        None => (up.trim().to_string(), String::new()),
    };
    let base = match base.as_str() {
        "INTEGER" => "INT",
        "CHARACTER VARYING" | "NVARCHAR" | "VARCHAR2" => "VARCHAR",
        "DOUBLE PRECISION" => "DOUBLE",
        "NUMERIC" | "NUMBER" => "DECIMAL",
        "BOOL" => "BOOLEAN",
        "CHARACTER" | "NCHAR" => "CHAR",
        "SERIAL" => "INT",
        "BIGSERIAL" => "BIGINT",
        b if b.starts_with("TIMESTAMP") => "TIMESTAMP",
        b => b,
    }
    .to_string();
    let int = ["INT", "BIGINT", "SMALLINT", "TINYINT", "MEDIUMINT"].contains(&base.as_str());
    let size = if size == "MAX" || int { String::new() } else { size };
    (base, size, unsigned)
}

fn idents(v: &[sqlparser::ast::Ident]) -> Vec<String> {
    v.iter().map(|i| i.value.clone()).collect()
}

fn apply_constraint(t: &mut Table, k: &TableConstraint) {
    match k {
        TableConstraint::PrimaryKey { columns, .. } => {
            t.pk = idents(columns);
            for c in &mut t.columns {
                if t.pk.contains(&c.name) {
                    c.not_null = true;
                }
            }
        }
        TableConstraint::Unique { columns, .. } => {
            let cols = idents(columns);
            if cols.len() == 1 {
                if let Some(c) = t.columns.iter_mut().find(|c| c.name == cols[0]) {
                    c.unique = true;
                }
            } else {
                t.uniques.push(cols);
            }
        }
        TableConstraint::ForeignKey { columns, foreign_table, referred_columns, .. } => t.fks.push(ForeignKey {
            columns: idents(columns),
            ref_table: clean_name(&foreign_table.to_string()),
            ref_columns: idents(referred_columns),
        }),
        _ => {}
    }
}

fn table_from(name: &str, columns: &[ColumnDef], constraints: &[TableConstraint]) -> Table {
    let mut t = Table { name: clean_name(name), ..Default::default() };
    for cd in columns {
        let raw_type = cd.data_type.to_string();
        let (typ, size, unsigned) = split_type(&raw_type);
        let mut c = Column { name: cd.name.value.clone(), typ, size, unsigned, ..Default::default() };
        c.auto_increment = raw_type.to_uppercase().contains("SERIAL");
        for o in &cd.options {
            match &o.option {
                ColumnOption::NotNull => c.not_null = true,
                ColumnOption::Default(e) => c.default = e.to_string(),
                ColumnOption::Unique { is_primary, .. } => {
                    if *is_primary {
                        t.pk.push(c.name.clone());
                        c.not_null = true;
                    } else {
                        c.unique = true;
                    }
                }
                ColumnOption::ForeignKey { foreign_table, referred_columns, .. } => t.fks.push(ForeignKey {
                    columns: vec![c.name.clone()],
                    ref_table: clean_name(&foreign_table.to_string()),
                    ref_columns: idents(referred_columns),
                }),
                ColumnOption::Comment(s) => c.comment = s.clone(),
                other => {
                    let s = other.to_string().to_uppercase();
                    if ["AUTO_INCREMENT", "AUTOINCREMENT", "IDENTITY"].iter().any(|k| s.contains(k)) {
                        c.auto_increment = true;
                    }
                }
            }
        }
        t.columns.push(c);
    }
    for k in constraints {
        apply_constraint(&mut t, k);
    }
    t
}

pub fn parse_tables(sql: &str) -> (Vec<Table>, usize) {
    let dialects: Vec<Box<dyn Dialect>> = vec![
        Box::new(MySqlDialect {}),
        Box::new(PostgreSqlDialect {}),
        Box::new(MsSqlDialect {}),
        Box::new(SQLiteDialect {}),
        Box::new(GenericDialect {}),
    ];
    let mut tables: Vec<Table> = vec![];
    let mut skipped = 0;
    for chunk in split_statements(sql) {
        let up = chunk.to_uppercase();
        if !(up.contains("CREATE TABLE") || up.contains("ALTER TABLE")) {
            continue;
        }
        let Some(stmts) = dialects.iter().find_map(|d| Parser::parse_sql(d.as_ref(), &chunk).ok()) else {
            skipped += 1;
            continue;
        };
        for st in stmts {
            match st {
                Statement::CreateTable(ct) => {
                    tables.push(table_from(&ct.name.to_string(), &ct.columns, &ct.constraints))
                }
                Statement::AlterTable { name, operations, .. } => {
                    let n = clean_name(&name.to_string());
                    if let Some(t) = tables.iter_mut().find(|t| t.name == n) {
                        for op in &operations {
                            if let AlterTableOperation::AddConstraint(k) = op {
                                apply_constraint(t, k);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    (tables, skipped)
}

fn col_to_attr(c: &Column, identifier: bool) -> Attribute {
    Attribute {
        name: c.name.clone(),
        typ: c.typ.clone(),
        size: c.size.clone(),
        identifier,
        unique: c.unique,
        not_null: c.not_null && !identifier,
        unsigned: c.unsigned,
        auto_increment: c.auto_increment,
        historized: false,
        default: c.default.clone(),
        comment: c.comment.clone(),
    }
}

fn mid(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    if a == b {
        [a[0], a[1] + 170.0]
    } else {
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
    }
}

pub fn tables_to_mcd(mut tables: Vec<Table>) -> Mcd {
    let pks: HashMap<String, Vec<String>> = tables.iter().map(|t| (t.name.clone(), t.pk.clone())).collect();
    for t in &mut tables {
        t.fks.retain(|f| pks.contains_key(&f.ref_table));
        for f in &mut t.fks {
            if f.ref_columns.is_empty() {
                f.ref_columns = pks[&f.ref_table].clone();
            }
        }
    }
    let referenced: HashSet<String> = tables
        .iter()
        .flat_map(|t| t.fks.iter().filter(|f| f.ref_table != t.name).map(|f| f.ref_table.clone()))
        .collect();
    let is_assoc = |t: &Table| {
        t.fks.len() >= 2 && !t.pk.is_empty() && t.pk.iter().all(|c| t.is_fk(c)) && !referenced.contains(&t.name)
    };

    let mut mcd = Mcd { name: "Rétro-conception".into(), ..Default::default() };
    let mut ent: HashMap<String, u32> = HashMap::new();
    let entity_tables: Vec<&Table> = tables.iter().filter(|t| !is_assoc(t)).collect();
    let cols = (entity_tables.len() as f32).sqrt().ceil().max(1.0) as usize;
    for (i, t) in entity_tables.iter().enumerate() {
        let id = mcd.new_id();
        let attrs = t
            .columns
            .iter()
            .filter(|c| !t.is_fk(&c.name))
            .map(|c| col_to_attr(c, t.pk.contains(&c.name)))
            .collect();
        let pos = [(i % cols) as f32 * 340.0, (i / cols) as f32 * 300.0];
        mcd.entities.push(Entity { id, name: t.name.clone(), attrs, pos, ..Default::default() });
        ent.insert(t.name.clone(), id);
    }
    let pos_of = |m: &Mcd, id: u32| m.entity(id).map_or([0.0; 2], |e| e.pos);

    for t in &entity_tables {
        let me = ent[&t.name];
        for f in &t.fks {
            let Some(&other) = ent.get(&f.ref_table) else { continue };
            let in_pk = f.columns.iter().all(|c| t.pk.contains(c));
            if in_pk && t.pk.len() == f.columns.len() && other != me {
                let h = mcd.add_inheritance(other, me);
                let p = mid(pos_of(&mcd, other), pos_of(&mcd, me));
                if let Some(h) = mcd.inheritances.iter_mut().find(|x| x.id == h) {
                    if h.children.len() == 1 {
                        h.pos = p;
                    }
                }
                continue;
            }
            let not_null = f.columns.iter().all(|c| t.col(c).map_or(false, |c| c.not_null));
            let unique = (f.columns.len() == 1 && t.col(&f.columns[0]).map_or(false, |c| c.unique))
                || t.uniques.iter().any(|u| u.len() == f.columns.len() && f.columns.iter().all(|c| u.contains(c)));
            let role = if other == me { f.columns.join("_") } else { String::new() };
            let name = if other == me { role.clone() } else { format!("{}_{}", t.name, f.ref_table) };
            let pos = mid(pos_of(&mcd, me), pos_of(&mcd, other));
            let a = mcd.add_assoc(&name, pos);
            mcd.assoc_mut(a).unwrap().links = vec![
                Link {
                    entity: me,
                    card: Card::new(if not_null || in_pk { 1 } else { 0 }, Some(1)),
                    relative: in_pk,
                    role,
                    ..Default::default()
                },
                Link { entity: other, card: Card::new(0, if unique { Some(1) } else { None }), ..Default::default() },
            ];
        }
    }

    for t in tables.iter().filter(|t| is_assoc(t)) {
        let mut links = vec![];
        let mut functional = false;
        for f in &t.fks {
            let Some(&e) = ent.get(&f.ref_table) else { continue };
            let fun = t.pk.len() == f.columns.len() && f.columns.iter().all(|c| t.pk.contains(c));
            functional |= fun;
            links.push(Link { entity: e, card: Card::new(0, if fun { Some(1) } else { None }), ..Default::default() });
        }
        let ps: Vec<[f32; 2]> = links.iter().map(|l| pos_of(&mcd, l.entity)).collect();
        let n = ps.len().max(1) as f32;
        let mut pos = [ps.iter().map(|p| p[0]).sum::<f32>() / n, ps.iter().map(|p| p[1]).sum::<f32>() / n];
        if ps.windows(2).all(|w| w[0] == w[1]) {
            pos[1] += 170.0;
        }
        let attrs = t.columns.iter().filter(|c| !t.is_fk(&c.name)).map(|c| col_to_attr(c, false)).collect();
        let a = mcd.add_assoc(&t.name, pos);
        let a = mcd.assoc_mut(a).unwrap();
        a.links = links;
        a.attrs = attrs;
        if functional {
            a.conversion = Conversion::Table;
        }
    }
    mcd
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{mld::convert, model::example, sql::{generate, Dialect, SqlOptions}};

    #[test]
    fn aller_retour_tous_dialectes() {
        let base = example();
        let mld = convert(&base);
        for d in Dialect::ALL {
            let sql = generate(&mld, &SqlOptions { dialect: d, drop: false, card_min: true });
            let r = reverse(&sql).unwrap_or_else(|e| panic!("{d:?} : {e}"));
            assert_eq!(r.tables, mld.tables.len(), "{d:?}\n{sql}");
            assert_eq!(r.skipped, 0, "{d:?}");
            let m = r.mcd;
            assert_eq!(m.entities.len(), 7, "{d:?}");
            assert_eq!(m.associations.len(), 4, "{d:?}");
            assert_eq!(m.inheritances.len(), 1, "{d:?}");
            assert_eq!(m.inheritances[0].children.len(), 2);
            // La re-conversion redonne le même schéma.
            let again = convert(&m);
            assert_eq!(again.tables.len(), mld.tables.len(), "{d:?}\n{}", again.to_text());
        }
    }

    #[test]
    fn export_png_et_points_de_cassure() {
        use crate::{canvas, scene, theme::Theme};
        let mut m = example();
        m.associations[0].links[0].bends = vec![[200.0, 200.0], [260.0, 220.0]];
        let th = Theme::default();
        let measure = |t: &str, s: f32| t.chars().count() as f32 * s * 0.55;
        let v = scene::ViewOpts { show_attrs: true, show_types: false };
        let sel = [scene::Sel::Assoc(m.associations[0].id)];
        let sc = scene::build_mcd(&m, &th, &v, &sel, &measure);
        let a = m.associations[0].id;
        // 3 segments pour le lien coudé, et ses 2 poignées sélectionnables.
        assert_eq!(sc.segs.iter().filter(|s| s.0 == scene::Sel::Link(a, 0)).count(), 3);
        assert_eq!(sc.hit(eframe::egui::pos2(200.0, 200.0), 1.0), Some(scene::Sel::Bend(a, 0, 0)));
        // Clic au milieu d'un lien droit : le lien est trouvé.
        let b = m.associations[1].id;
        let (_, x, y, _) = *sc.segs.iter().find(|s| s.0 == scene::Sel::Link(b, 0)).unwrap();
        assert_eq!(sc.hit(x + (y - x) / 2.0, 6.0), Some(scene::Sel::Link(b, 0)), "{x:?} {y:?}");
        let p = std::env::temp_dir().join("rmerise_test.png");
        canvas::svg_to_png(&canvas::to_svg(&sc, eframe::egui::Color32::WHITE), 1.0, &p).unwrap();
        assert!(std::fs::metadata(&p).unwrap().len() > 1000);
    }

    #[test]
    fn dump_mysql() {
        let sql = "/*!40101 SET NAMES utf8 */;\nCREATE TABLE `ville` (`id` int(11) NOT NULL AUTO_INCREMENT, `nom` varchar(80) DEFAULT NULL, PRIMARY KEY (`id`)) ENGINE=InnoDB;\nINSERT INTO ville VALUES (1,'a;b');\nCREATE TABLE personne (id INT PRIMARY KEY, ville_id INT NOT NULL REFERENCES ville(id));";
        let r = reverse(sql).unwrap();
        assert_eq!(r.tables, 2);
        let v = &r.mcd.entities[0];
        assert!(v.attrs[0].identifier && v.attrs[0].auto_increment);
        assert_eq!(v.attrs[1].size, "80");
        let a = &r.mcd.associations[0];
        assert_eq!(a.links[0].card, Card::new(1, Some(1)));
    }
}
