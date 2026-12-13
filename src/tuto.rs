//! Tutoriel intégré : construit pas à pas un petit modèle de bibliothèque.
//! Chaque étape peut vérifier elle-même que l'action demandée a été faite.

use crate::app::{App, Tab};
use crate::check::Level;
use crate::model::*;
use eframe::egui;

fn key(s: &str) -> String {
    crate::mld::sanitize(s).to_lowercase()
}

fn entity<'a>(m: &'a Mcd, name: &str) -> Option<&'a Entity> {
    m.entities.iter().find(|e| key(&e.name) == name)
}

fn has_attrs(m: &Mcd, ent: &str, attrs: &[&str]) -> bool {
    entity(m, ent).map_or(false, |e| attrs.iter().all(|a| e.attrs.iter().any(|x| key(&x.name) == *a)))
}

fn emprunter(m: &Mcd) -> Option<&Association> {
    let (a, l) = (entity(m, "adherent")?.id, entity(m, "livre")?.id);
    m.associations.iter().find(|x| {
        key(&x.name) == "emprunter" && x.links.iter().any(|k| k.entity == a) && x.links.iter().any(|k| k.entity == l)
    })
}

pub struct Step {
    pub title: &'static str,
    pub body: &'static str,
    /// Action attendue ; None = étape d'explication.
    pub done: Option<fn(&App) -> bool>,
}

pub const STEPS: &[Step] = &[
    Step {
        title: "Bienvenue",
        body: "Merise se fait en trois temps :\n\
               1. le MCD (modèle conceptuel) décrit le monde réel avec des entités et des associations ;\n\
               2. le MLD (modèle logique) le traduit en tables ;\n\
               3. le script SQL crée ces tables dans une base.\n\n\
               Vous allez modéliser une petite bibliothèque : des adhérents empruntent des livres.",
        done: None,
    },
    Step {
        title: "Créer une entité",
        body: "Une entité représente un objet du monde réel : un livre, un client, une commande…\n\n\
               Cliquez sur l'outil « Entité » dans la barre du haut, puis cliquez sur le fond du MCD.\n\
               Dans le panneau de droite, renommez-la « Livre ».",
        done: Some(|a| entity(&a.mcd, "livre").is_some()),
    },
    Step {
        title: "Ajouter des attributs",
        body: "Les attributs sont les informations que l'on garde sur chaque livre.\n\n\
               Sélectionnez Livre puis, dans « Attributs », cliquez « + Ajouter un attribut » \
               et créez « titre » puis « auteur ».",
        done: Some(|a| has_attrs(&a.mcd, "livre", &["titre", "auteur"])),
    },
    Step {
        title: "L'identifiant",
        body: "Chaque livre doit pouvoir être distingué des autres : c'est l'identifiant (la future clé primaire). \
               Il est souligné dans le MCD.\n\n\
               Rmerise a déjà créé « id_livre », marqué « 🔑 Clé ». Un titre ne convient pas : deux livres \
               peuvent avoir le même. Gardez au moins un attribut marqué « 🔑 Clé ».",
        done: Some(|a| entity(&a.mcd, "livre").map_or(false, |e| e.attrs.iter().any(|x| x.identifier))),
    },
    Step {
        title: "Une deuxième entité",
        body: "Créez de la même façon l'entité « Adhérent » avec les attributs « nom » et « email ».",
        done: Some(|a| has_attrs(&a.mcd, "adherent", &["nom", "email"])),
    },
    Step {
        title: "Relier par une association",
        body: "Une association relie des entités ; on la nomme avec un verbe : un adhérent EMPRUNTE un livre.\n\n\
               Choisissez l'outil « Lien », cliquez sur Adhérent puis sur Livre : l'association est créée \
               entre les deux. Renommez-la « Emprunter ».",
        done: Some(|a| emprunter(&a.mcd).is_some()),
    },
    Step {
        title: "Les cardinalités",
        body: "Sur chaque patte, « min,max » dit combien de fois UNE occurrence de l'entité participe à l'association.\n\n\
               • Un adhérent peut emprunter aucun ou plusieurs livres : 0,n côté Adhérent.\n\
               • Un livre peut être emprunté aucune ou plusieurs fois : 0,n côté Livre.\n\n\
               Cliquez sur Emprunter et réglez ses deux liens sur 0,n.",
        done: Some(|a| emprunter(&a.mcd).map_or(false, |x| x.links.iter().all(|l| l.card == Card::new(0, None)))),
    },
    Step {
        title: "Un attribut sur l'association",
        body: "La date d'emprunt ne dépend ni du livre seul, ni de l'adhérent seul, mais du couple \
               (cet adhérent, ce livre) : elle se place donc sur l'association.\n\n\
               Ajoutez « date_emprunt » à Emprunter, avec le type DATE.",
        done: Some(|a| emprunter(&a.mcd).map_or(false, |x| x.attrs.iter().any(|t| key(&t.name) == "date_emprunt"))),
    },
    Step {
        title: "Vérifier le modèle",
        body: "Le bouton en haut à droite vérifie le modèle en permanence. Cliquez dessus pour ouvrir la liste : \
               il ne doit rester aucune erreur (❌). Un clic sur une ligne sélectionne l'objet en cause.",
        done: Some(|a| a.show_check && !a.issues.iter().any(|i| i.level == Level::Erreur)),
    },
    Step {
        title: "Le MLD",
        body: "Ouvrez l'onglet « MLD » : le MCD y est traduit en tables.\n\n\
               Règle : une association « plusieurs à plusieurs » (n des deux côtés) devient une table. \
               Sa clé primaire réunit les identifiants des deux entités : ce sont aussi des clés étrangères \
               (marquées #) qui pointent vers Livre et Adhérent.",
        done: Some(|a| a.tab == Tab::Mld),
    },
    Step {
        title: "L'autre règle : la clé étrangère",
        body: "Essayez : dans le MCD, passez le lien Livre de Emprunter en 1,1 (« un livre est emprunté par \
               exactement un adhérent »), puis revenez au MLD.\n\n\
               Plus de table Emprunter : quand un côté est 1,1 (ou 0,1), on place simplement une clé étrangère \
               id_adherent dans la table Livre. Remettez ensuite 0,n si vous voulez garder l'historique des emprunts.",
        done: None,
    },
    Step {
        title: "Le script SQL",
        body: "Ouvrez l'onglet « SQL », choisissez votre SGBD (MySQL, PostgreSQL…) puis « Copier » ou « Enregistrer… ». \
               Ce script crée les tables, avec leurs clés primaires et étrangères.",
        done: Some(|a| a.tab == Tab::Sql),
    },
    Step {
        title: "Bravo !",
        body: "Vous savez construire un MCD, lire ses cardinalités et obtenir le MLD puis le SQL.\n\n\
               Pour aller plus loin :\n\
               • l'onglet « Dictionnaire » saisit tout dans un tableau (et importe depuis Excel) ;\n\
               • Fichier > Exporter en PNG pour vos rendus ;\n\
               • le mode « Expert » (en haut à droite) affiche les options avancées.\n\n\
               Ce tutoriel reste disponible dans le menu Aide.",
        done: None,
    },
];

impl App {
    /// Lance le tutoriel sur un modèle vide.
    pub(crate) fn start_tutorial(&mut self) {
        if !self.mcd.entities.is_empty() || !self.mcd.associations.is_empty() {
            if !self.new_file_confirmed() {
                return;
            }
        }
        self.tab = Tab::Mcd;
        self.tuto = Some(0);
        self.mark_tutorial_seen();
    }

    pub(crate) fn tutorial_window(&mut self, ctx: &egui::Context) {
        if self.welcome {
            egui::Window::new("Bienvenue dans Rmerise")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.label("Première fois ? Un tutoriel de 5 minutes vous guide pas à pas\npour construire votre premier MCD, puis le MLD et le SQL.");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Commencer le tutoriel").clicked() {
                            self.welcome = false;
                            self.start_tutorial();
                        }
                        if ui.button("Non merci").clicked() {
                            self.welcome = false;
                            self.mark_tutorial_seen();
                        }
                    });
                    ui.weak("Toujours disponible dans le menu Aide.");
                });
        }
        let Some(i) = self.tuto else { return };
        let Some(step) = STEPS.get(i) else {
            self.tuto = None;
            return;
        };
        let done = step.done.map(|f| f(self));
        let mut next = None;
        egui::Window::new("Tutoriel")
            .anchor(egui::Align2::LEFT_BOTTOM, [12.0, -40.0])
            .default_width(360.0)
            .resizable(false)
            .collapsible(true)
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.add(egui::ProgressBar::new((i + 1) as f32 / STEPS.len() as f32).text(format!("Étape {} / {}", i + 1, STEPS.len())));
                ui.add_space(4.0);
                ui.heading(step.title);
                ui.label(step.body);
                ui.add_space(6.0);
                match done {
                    Some(true) => {
                        ui.colored_label(egui::Color32::from_rgb(34, 160, 80), "✔ C'est fait !");
                    }
                    Some(false) => {
                        ui.weak("En attente : faites l'action ci-dessus…");
                    }
                    None => {}
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(i > 0, egui::Button::new("Précédent")).clicked() {
                        next = Some(Some(i - 1));
                    }
                    let last = i + 1 == STEPS.len();
                    let label = if last {
                        "Terminer"
                    } else if done == Some(false) {
                        "Passer"
                    } else {
                        "Suivant"
                    };
                    let mut b = egui::Button::new(label);
                    if done != Some(false) {
                        b = b.fill(ui.visuals().selection.bg_fill);
                    }
                    if ui.add(b).clicked() {
                        next = Some(if last { None } else { Some(i + 1) });
                    }
                    if !last && ui.button("Quitter").clicked() {
                        next = Some(None);
                    }
                });
            });
        if let Some(n) = next {
            self.tuto = n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le modèle « corrigé » du tutoriel valide toutes les étapes de modélisation.
    #[test]
    fn modele_du_tutoriel() {
        let mut m = Mcd::default();
        let l = m.add_entity("Livre", [0.0, 0.0]);
        m.entity_mut(l).unwrap().attrs.extend([Attribute::new("titre", "VARCHAR", "100"), Attribute::new("auteur", "VARCHAR", "100")]);
        let ad = m.add_entity("Adhérent", [0.0, 0.0]);
        m.entity_mut(ad).unwrap().attrs.extend([Attribute::new("nom", "VARCHAR", "50"), Attribute::new("email", "VARCHAR", "100")]);
        let e = m.add_assoc("Emprunter", [0.0, 0.0]);
        let x = m.assoc_mut(e).unwrap();
        x.links = vec![Link { entity: ad, ..Default::default() }, Link { entity: l, ..Default::default() }];
        x.attrs.push(Attribute::new("date_emprunt", "DATE", ""));
        assert!(has_attrs(&m, "livre", &["titre", "auteur"]));
        assert!(has_attrs(&m, "adherent", &["nom", "email"]));
        let x = emprunter(&m).unwrap();
        assert!(x.links.iter().all(|l| l.card == Card::new(0, None)));
        assert!(!crate::check::check(&m).iter().any(|i| i.level == Level::Erreur));
        let mld = crate::mld::convert(&m);
        assert_eq!(mld.tables.iter().find(|t| t.name == "Emprunter").unwrap().pk, vec!["id_adherent", "id_livre"]);
    }
}
