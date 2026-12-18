use crate::{
    actions::maybe_auto_save, state::AppState, storage::read_text_lines, ui_sync::refresh_ui,
    validator::*, AppWindow, ReviewRow,
};
use slint::{ComponentHandle, Model, ModelRc};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, sync::Arc};

fn show(
    ui: &AppWindow,
    title: &str,
    summary: String,
    rows: Vec<ReviewRow>,
    action: &str,
    report: bool,
) {
    ui.set_review_notice("".into());
    ui.set_review_title(title.into());
    ui.set_review_summary(summary.into());
    ui.set_review_rows(ModelRc::from(rows.as_slice()));
    ui.set_review_action(action.into());
    ui.set_final_report(report);
    ui.set_reviewing(true);
}

fn download(ui: &AppWindow, path: &std::path::Path) -> Result<(), rust_xlsxwriter::XlsxError> {
    let mut book = rust_xlsxwriter::Workbook::new();
    let sheet = book.add_worksheet();
    let bold = rust_xlsxwriter::Format::new().set_bold();
    sheet
        .set_column_width(0, 40)?
        .set_column_width(1, 42)?
        .set_column_width(2, 42)?;
    sheet.write_string_with_format(0, 0, ui.get_review_title().as_str(), &bold)?;
    sheet.merge_range(
        1,
        0,
        1,
        2,
        ui.get_review_summary().as_str(),
        &rust_xlsxwriter::Format::new().set_text_wrap(),
    )?;
    sheet.set_row_height(1, 75)?;
    let headings = if ui.get_final_report() {
        ["Contrôle", "Résultat", "Observation"]
    } else {
        ["Détail", "Avant", "Après"]
    };
    for (i, h) in headings.iter().enumerate() {
        sheet.write_string_with_format(3, i as u16, *h, &bold)?;
    }
    sheet.set_freeze_panes(4, 0)?;
    for (i, r) in ui.get_review_rows().iter().enumerate() {
        for (j, v) in [r.label, r.before, r.after].iter().enumerate() {
            sheet.write_string(i as u32 + 4, j as u16, v.as_str())?;
        }
    }
    book.save(path)
}

pub fn register(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    let pending = Rc::new(RefCell::new(None::<Plan>));
    let start = {
        let weak = ui.as_weak();
        let state = state.clone();
        let pending = pending.clone();
        move |fix: Fix| {
            let Some(ui) = weak.upgrade() else { return };
            let (plan, rows) = preview(state.borrow().validation.clone(), fix);
            let count = plan.changes.len();
            let note = if ui.get_auto_save_enabled() {
                "L’application enregistrera les changements automatiquement."
            } else {
                "Les modifications resteront à enregistrer."
            };
            let scope = match fix {
                Fix::Names => "Noms · lignes de 87 caractères",
                Fix::Rip => "Clés RIP · lignes de 87 caractères",
                Fix::Selected(_) => "Correction de la ligne",
            };
            let action = if count == 0 {
                ""
            } else {
                "Appliquer les corrections"
            };
            show(&ui,"Aperçu des corrections",format!("{scope} · {count} ligne(s) à modifier dans {}.\nLes points médians représentent les espaces. {note}",ui.get_current_file_name()),rows,action,false);
            *pending.borrow_mut() = Some(plan);
        }
    };
    let names = start.clone();
    ui.on_normalize_all_names(move || names(Fix::Names));
    let rip = start.clone();
    ui.on_fix_all_rip_keys(move || rip(Fix::Rip));
    let st = state.clone();
    ui.on_auto_fix_selected(move || {
        if let Some(i) = st.borrow().selected_index {
            start(Fix::Selected(i))
        }
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_show_report(move ||{
        let Some(ui)=weak.upgrade() else{return};
        let st=st.borrow();
        let (verdict,rows)=report(&st.validation);
        let note=if st.is_dirty{"Modifications non enregistrées incluses."}else{""};
        show(&ui,"Rapport de contrôle final",format!("{} · {verdict}. {note}\nLe bilan porte sur toutes les lignes, indépendamment des filtres.",ui.get_current_file_name()),rows,"Options d’export",true);
    });

    let weak = ui.as_weak();
    let st = state.clone();
    ui.on_compare_month(move || {
        let Some(ui) = weak.upgrade() else { return };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choisir le fichier du mois précédent")
            .add_filter("Fichier texte", &["txt"])
            .pick_file()
        else {
            return;
        };
        let lines = match read_text_lines(&path) {
            Ok(lines) if !lines.is_empty() => lines,
            Ok(_) => {
                ui.set_status_message("Le fichier précédent est vide.".into());
                return;
            }
            Err(e) => {
                ui.set_status_message(format!("Lecture impossible : {e}").into());
                return;
            }
        };
        let (summary, rows) = compare(&parse_and_validate(&lines), &st.borrow().validation);
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        show(
            &ui,
            "Comparaison mensuelle",
            format!(
                "Avant : {name}   →   Après : {} (en mémoire)\n{summary}",
                ui.get_current_file_name()
            ),
            rows,
            "",
            false,
        );
    });

    let weak = ui.as_weak();
    let st = state.clone();
    let cancelled = pending.clone();
    let window = ui.as_weak();
    ui.on_cancel_review(move || {
        cancelled.borrow_mut().take();
        if let Some(ui) = window.upgrade() {
            ui.set_reviewing(false);
            ui.set_review_rows(ModelRc::default());
        }
    });
    ui.on_confirm_review(move || {
        let Some(ui) = weak.upgrade() else { return };
        ui.set_reviewing(false);
        if ui.get_final_report() {
            ui.set_export_modal_open(true);
            return;
        }
        if ui.get_review_action().is_empty() {
            return;
        }
        let Some(plan) = pending.borrow_mut().take() else {
            return;
        };
        let mut st = st.borrow_mut();
        if !Arc::ptr_eq(&plan.source, &st.validation) {
            ui.set_status_message("Le fichier a changé. Relancez l’aperçu.".into());
            return;
        }
        st.push_undo();
        for (i, line) in plan.changes {
            st.raw_lines[i] = line;
            st.modified_indices.insert(i);
        }
        st.is_dirty = true;
        st.revalidate();
        refresh_ui(&ui, &mut st);
        maybe_auto_save(&ui, &mut st);
    });

    let weak = ui.as_weak();
    ui.on_download_review(move || {
        let Some(ui) = weak.upgrade() else { return };
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Excel", &["xlsx"])
            .set_file_name("bilan.xlsx")
            .save_file()
        else {
            return;
        };
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
        {
            ui.set_review_notice("Choisissez un nom de fichier avec l’extension .xlsx.".into());
            return;
        }
        let msg = match download(&ui, &path) {
            Ok(()) => format!("Bilan enregistré dans {}", path.display()),
            Err(e) => format!("Échec de l’export du bilan : {e}"),
        };
        ui.set_review_notice(msg.into());
    });
}
fn row(a: impl ToString, b: impl ToString, c: impl ToString) -> ReviewRow {
    ReviewRow {
        label: a.to_string().into(),
        before: b.to_string().into(),
        after: c.to_string().into(),
    }
}
#[derive(Clone, Copy)]
enum Fix {
    Names,
    Rip,
    Selected(usize),
}
struct Plan {
    source: Arc<ValidationResult>,
    changes: Vec<(usize, String)>,
}

fn preview(source: Arc<ValidationResult>, fix: Fix) -> (Plan, Vec<ReviewRow>) {
    let mut changes = vec![];
    let mut rows = vec![];
    for (i, l) in source.lines.iter().enumerate() {
        if matches!(fix,Fix::Selected(j) if i!=j) {
            continue;
        }
        let mut next = auto_fix_line(
            l,
            !matches!(fix, Fix::Names),
            matches!(fix, Fix::Selected(_)),
            !matches!(fix, Fix::Rip),
        );
        let part = |s: &str, a: usize, b: usize| s.chars().skip(a).take(b - a).collect::<String>();
        if !matches!(fix, Fix::Selected(_)) {
            if l.char_len != EXPECTED_LINE_LEN {
                continue;
            }
            let (a, b) = if matches!(fix, Fix::Names) {
                (NOM_START, NOM_END)
            } else {
                if !l.rip.starts_with("00799999")
                    || l.rip.len() != 20
                    || !l.rip.bytes().all(|b| b.is_ascii_digit())
                {
                    continue;
                }
                (RIP_START, RIP_END)
            };
            next = format!(
                "{}{}{}",
                part(&l.raw, 0, a),
                part(&next, a, b),
                part(&l.raw, b, 87)
            );
        }
        if next == l.raw {
            continue;
        }
        for (a, b, name) in [
            (0, 1, "Préfixe"),
            (1, 21, "RIP"),
            (21, 34, "Net"),
            (34, 47, "Prime"),
            (47, 59, "NSS"),
            (59, 86, "Nom"),
            (86, 87, "Statut"),
            (87, usize::MAX, "Excédent"),
        ] {
            let old = part(&l.raw, a, b);
            let new = part(&next, a, b);
            let visible = |s: String| {
                if s.is_empty() {
                    "∅".to_owned()
                } else {
                    s.replace(' ', "·")
                }
            };
            if old != new {
                rows.push(row(
                    format!("Ligne {} · {name}", i + 1),
                    visible(old),
                    visible(new),
                ))
            }
        }
        changes.push((i, next));
    }
    (Plan { source, changes }, rows)
}
fn money(n: u64) -> String {
    format!("{} DA", format_centimes(n))
}
fn report(v: &ValidationResult) -> (String, Vec<ReviewRow>) {
    let s = &v.summary;
    let verdict = if s.total_lines == 0 {
        "Fichier vide"
    } else if s.error_count > 0 {
        "Erreurs à corriger"
    } else if s.warning_count > 0 {
        "Avertissements à vérifier"
    } else {
        "Conforme aux contrôles configurés"
    };
    let mut rows = vec![
        row(
            "Lignes contrôlées",
            s.total_lines,
            format!("{} valides", s.ok_count),
        ),
        row("Lignes en erreur", s.error_count, ""),
        row("Lignes en avertissement", s.warning_count, ""),
        row("Doublons RIP", s.duplicate_rip_count, ""),
        row("Doublons NSS", s.duplicate_nss_count, ""),
    ];
    for (label, total, missing) in [
        (
            "Net",
            s.total_montant1_centimes,
            v.lines
                .iter()
                .filter(|l| l.montant1_centimes.is_none())
                .count(),
        ),
        (
            "Primes",
            s.total_montant2_centimes,
            v.lines
                .iter()
                .filter(|l| l.montant2_centimes.is_none())
                .count(),
        ),
    ] {
        rows.push(row(
            label,
            money(total),
            if missing == 0 {
                "Total".into()
            } else {
                format!("Partiel · {missing} montant(s) exclu(s)")
            },
        ));
    }
    let mut issues = BTreeMap::new();
    for issue in v.lines.iter().flat_map(|l| &l.issues) {
        *issues.entry(issue.field).or_insert(0usize) += 1;
    }
    for (label, n) in issues {
        rows.push(row(label, n, "Anomalies détectées"))
    }
    (verdict.into(), rows)
}

fn compare(old: &ValidationResult, new: &ValidationResult) -> (String, Vec<ReviewRow>) {
    let mut pairs = BTreeMap::<&str, [Vec<&ParsedLine>; 2]>::new();
    let mut skipped = [0, 0];
    for (side, v) in [old, new].iter().enumerate() {
        for line in &v.lines {
            let n = &line.nss;
            if line.char_len != 87
                || n.len() != 12
                || !n.bytes().all(|b| b.is_ascii_digit())
                || n == "000000000000"
                || compute_cnas_nss_key(&n[..10]).as_deref() != Some(&n[10..])
            {
                skipped[side] += 1;
                continue;
            }
            pairs.entry(n).or_default()[side].push(line);
        }
    }
    let a = &old.summary;
    let b = &new.summary;
    let mut rows = vec![
        row("Lignes du fichier", a.total_lines, b.total_lines),
        row("NSS ou format inexploitables", skipped[0], skipped[1]),
        row(
            "Net · montants lisibles",
            money(a.total_montant1_centimes),
            money(b.total_montant1_centimes),
        ),
        row(
            "Primes · montants lisibles",
            money(a.total_montant2_centimes),
            money(b.total_montant2_centimes),
        ),
    ];
    let (mut added, mut removed, mut changed, mut duplicates) = (0, 0, 0, 0);
    for (n, [left, right]) in pairs {
        match (left.as_slice(), right.as_slice()) {
            ([], [y]) => {
                added += 1;
                rows.push(row(format!("Nouveau · {n}"), "—", y.nom_raw.trim()))
            }
            ([x], []) => {
                removed += 1;
                rows.push(row(format!("Absent · {n}"), x.nom_raw.trim(), "—"))
            }
            ([x], [y]) => {
                let count = rows.len();
                for (label, from, to) in [
                    ("RIP", &x.rip, &y.rip),
                    ("Nom", &x.nom_raw, &y.nom_raw),
                    ("Statut", &x.statut, &y.statut),
                    ("Net", &x.montant1_raw, &y.montant1_raw),
                    ("Prime", &x.montant2_raw, &y.montant2_raw),
                ] {
                    if from != to {
                        let display = |s: &String| {
                            if matches!(label, "Net" | "Prime") {
                                s.parse()
                                    .map(money)
                                    .unwrap_or_else(|_| format!("Invalide · {s}"))
                            } else {
                                s.clone()
                            }
                        };
                        rows.push(row(format!("{label} · {n}"), display(from), display(to)));
                    }
                }
                if rows.len() > count {
                    changed += 1
                }
            }
            _ => {
                duplicates += 1;
                rows.push(row(format!("NSS ambigu · {n}"), left.len(), right.len()))
            }
        }
    }
    (format!("NSS uniques · {added} nouveaux, {removed} absents, {changed} modifiés. {duplicates} NSS ambigus exclus. Un changement de NSS peut apparaître comme une absence et une arrivée."),rows)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> String {
        build_fixed_line(
            "00799999001971792344",
            "8754448",
            "3768645",
            "951728004839",
            "SARRA",
            "P",
        )
    }
    #[test]
    fn batch_preserves_unrelated_errors() {
        let raw = sample()
            .replace("SARRA", "sarra")
            .replace('*', "!")
            .replace("8754448", "87544X8");
        let (plan, rows) = preview(
            Arc::new(parse_and_validate(std::slice::from_ref(&raw))),
            Fix::Names,
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(plan.changes[0].1, raw.replace("sarra", "SARRA"));
        assert_eq!(plan.source.lines[0].raw, raw);
    }
    #[test]
    fn partial_report() {
        let (title, rows) = report(&parse_and_validate(&[
            sample().replace("8754448", "X754448")
        ]));
        assert!(title.contains("Erreurs"));
        assert!(rows.iter().any(|r| r.after.contains("Partiel")));
        assert_eq!(report(&parse_and_validate(&[])).0, "Fichier vide");
    }
    #[test]
    fn monthly_changes() {
        let old = parse_and_validate(&[sample()]);
        let new = parse_and_validate(&[
            sample()
                .replace("8754448", "8754499")
                .replace("SARRA", "SARAH"),
            sample().replace("951728004839", "943364000844"),
        ]);
        let (summary, rows) = compare(&old, &new);
        assert!(summary.contains("1 nouveaux, 0 absents, 1 modifiés"));
        assert!(rows.iter().any(|r| r.after == "87 544,99 DA"));
        assert!(compare(&new, &old).0.contains("1 absents"));
    }
    #[test]
    fn ambiguous_matches_are_excluded() {
        let old = parse_and_validate(&[
            sample(),
            sample(),
            sample().replace("951728004839", "000000000000"),
        ]);
        let (s, rows) = compare(&old, &parse_and_validate(&[sample()]));
        assert!(s.contains("0 absents, 0 modifiés. 1 NSS ambigus"));
        assert_eq!(rows[1].before, "1");
    }
}
