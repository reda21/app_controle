use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook};
use std::fs;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{AppError, AppResult};
use crate::validator::{format_centimes, ParsedLine, ValidationResult};

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub titre: String,
    pub direction_regionale: String,
    pub poste_comptable: String,
    pub ordonnateur: String,
    pub include_totals: bool,
    pub include_observations: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            titre: "Liste Globale".to_string(),
            direction_regionale: String::new(),
            poste_comptable: String::new(),
            ordonnateur: String::new(),
            include_totals: true,
            include_observations: false,
        }
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn observation_for_line(line: &ParsedLine, include_observations: bool) -> String {
    if !include_observations || line.issues.is_empty() {
        return String::new();
    }
    line.issues
        .iter()
        .map(|i| format!("{}: {}", i.field, i.message))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn display_or_dots(value: &str, dots: &str) -> String {
    let t = value.trim();
    if t.is_empty() {
        dots.to_string()
    } else {
        html_escape(t)
    }
}

/// Génère un document HTML A4 Paysage fidèle au modèle officiel (Français + Arabe RTL + pagination Page X / Y).
pub fn build_printable_html(result: &ValidationResult, opts: &ExportOptions) -> String {
    const FIRST_PAGE_ROWS: usize = 19;
    const NEXT_PAGE_ROWS: usize = 24;

    let lines = &result.lines;
    let mut pages: Vec<&[ParsedLine]> = Vec::new();
    if lines.is_empty() {
        pages.push(&[]);
    } else {
        let first_end = lines.len().min(FIRST_PAGE_ROWS);
        pages.push(&lines[..first_end]);
        let mut start = first_end;
        while start < lines.len() {
            let end = (start + NEXT_PAGE_ROWS).min(lines.len());
            pages.push(&lines[start..end]);
            start = end;
        }

        // Réserver 1 ligne pour le TOTAL sur la dernière page afin d'éviter le débordement sur le pied de page
        if opts.include_totals {
            let last_capacity = if pages.len() == 1 {
                FIRST_PAGE_ROWS
            } else {
                NEXT_PAGE_ROWS
            };
            if let Some(last_page) = pages.last_mut() {
                if last_page.len() == last_capacity && last_page.len() > 1 {
                    let split_at = last_page.len() - 1;
                    let overflow = &last_page[split_at..];
                    *last_page = &last_page[..split_at];
                    pages.push(overflow);
                }
            }
        }
    }

    let total_pages = pages.len();
    let titre = if opts.titre.trim().is_empty() {
        "Liste Globale".to_string()
    } else {
        html_escape(opts.titre.trim())
    };
    let drt = display_or_dots(
        &opts.direction_regionale,
        "...................................",
    );
    let poste = display_or_dots(
        &opts.poste_comptable,
        "........................................................",
    );
    let ord = display_or_dots(
        &opts.ordonnateur,
        "................................................................",
    );

    let mut body = String::new();

    for (page_idx, chunk) in pages.iter().enumerate() {
        let page_num = page_idx + 1;
        let is_first = page_idx == 0;
        let is_last = page_num == total_pages;

        body.push_str(&format!(
            r#"<div class="page{}">"#,
            if is_last { " last-page" } else { "" }
        ));

        if is_first {
            body.push_str(&format!(
                r#"
  <div class="rep-title">REPUBLIQUE ALGERIENNE DEMOCRATIQUE ET POPULAIRE</div>
  <div class="header-grid">
    <div class="header-fr">
      <div>Ministère des Finances</div>
      <div>Direction Générale du Trésor et de la Comptabilité</div>
      <div>Direction Régionale du Trésor à {drt}</div>
      <div>Poste Comptable : {poste}</div>
      <div>Ordonnateur : {ord}</div>
    </div>
    <div class="header-ar" dir="rtl">
      <div>وزارة المالية</div>
      <div>المديرية العامة للخزينة و المحاسبة</div>
      <div>المديرية الجهوية للخزينة</div>
    </div>
  </div>
  <div class="doc-title">{titre}</div>
"#
            ));
        }

        body.push_str(
            r#"
  <table class="data-table">
    <thead>
      <tr>
        <th class="col-ligne">Ligne</th>
        <th class="col-nss">N° SS</th>
        <th class="col-rip">N° Compte</th>
        <th class="col-nom">Nom et prénom</th>
        <th class="col-net">Net</th>
        <th class="col-rend">Rendement</th>
        <th class="col-obs">Observation</th>
      </tr>
    </thead>
    <tbody>
"#,
        );

        for line in *chunk {
            let net = line
                .montant1_centimes
                .map(format_centimes)
                .unwrap_or_else(|| line.montant1_raw.clone());
            let rend = line
                .montant2_centimes
                .map(format_centimes)
                .unwrap_or_else(|| line.montant2_raw.clone());
            let nom = html_escape(line.nom_raw.trim());
            let obs = html_escape(&observation_for_line(line, opts.include_observations));

            body.push_str(&format!(
                r#"      <tr>
        <td class="c-center">{}</td>
        <td class="c-center mono">{}</td>
        <td class="c-center mono">{}</td>
        <td class="c-left">{}</td>
        <td class="c-right mono">{}</td>
        <td class="c-right mono">{}</td>
        <td class="c-left obs">{}</td>
      </tr>
"#,
                line.line_number,
                html_escape(&line.nss),
                html_escape(&line.rip),
                nom,
                html_escape(&net),
                html_escape(&rend),
                obs
            ));
        }

        if is_last && opts.include_totals {
            let sum_net = format_centimes(result.summary.total_montant1_centimes);
            let sum_rend = format_centimes(result.summary.total_montant2_centimes);
            body.push_str(&format!(
                r#"      <tr class="total-row">
        <td colspan="4" class="c-right">TOTAL ({} lignes)</td>
        <td class="c-right mono">{}</td>
        <td class="c-right mono">{}</td>
        <td></td>
      </tr>
"#,
                result.summary.total_lines, sum_net, sum_rend
            ));
        }

        body.push_str(
            r#"    </tbody>
  </table>
"#,
        );

        body.push_str(&format!(
            r#"  <div class="page-footer">Page {page_num} / {total_pages}</div>
</div>
"#
        ));
    }

    format!(
        r#"<!DOCTYPE html>
<html lang="fr">
<head>
<meta charset="UTF-8">
<title>{titre}</title>
<style>
  @page {{
    size: A4 landscape;
    margin: 0;
  }}
  * {{
    box-sizing: border-box;
  }}
  body {{
    margin: 0;
    padding: 0;
    font-family: "Arial", "Segoe UI", sans-serif;
    color: #000000;
    background: #ffffff;
  }}
  .page {{
    position: relative;
    width: 297mm;
    height: 210mm;
    padding: 9mm 10mm 14mm 10mm;
    page-break-after: always;
    break-after: page;
  }}
  .page.last-page {{
    page-break-after: auto;
    break-after: auto;
  }}
  .rep-title {{
    text-align: center;
    font-size: 11.5pt;
    font-weight: 500;
    letter-spacing: 0.3px;
    margin-bottom: 3mm;
  }}
  .header-grid {{
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    margin-bottom: 4mm;
  }}
  .header-fr {{
    font-family: "Times New Roman", Georgia, serif;
    font-size: 11pt;
    line-height: 1.38;
  }}
  .header-ar {{
    font-family: "Traditional Arabic", "Segoe UI", "Tahoma", sans-serif;
    font-size: 12pt;
    line-height: 1.5;
    text-align: center;
    min-width: 72mm;
  }}
  .doc-title {{
    text-align: center;
    font-size: 13pt;
    font-weight: 700;
    font-style: italic;
    margin-top: 1mm;
    margin-bottom: 4.5mm;
  }}
  .data-table {{
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
    font-size: 9pt;
  }}
  .data-table th, .data-table td {{
    border: 0.8pt solid #000000;
    padding: 2.2pt 4pt;
    height: 6.4mm;
    vertical-align: middle;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }}
  .data-table th {{
    font-weight: 700;
    text-align: center;
    background: #ffffff;
  }}
  .col-ligne {{ width: 5%; }}
  .col-nss   {{ width: 11.5%; }}
  .col-rip   {{ width: 16.5%; }}
  .col-nom   {{ width: 20.5%; }}
  .col-net   {{ width: 10.5%; }}
  .col-rend  {{ width: 10.5%; }}
  .col-obs   {{ width: 25.5%; }}
  .c-center {{ text-align: center; }}
  .c-left   {{ text-align: left; }}
  .c-right  {{ text-align: right; }}
  .mono     {{ font-variant-numeric: tabular-nums; }}
  .obs      {{ font-size: 7.8pt; }}
  .total-row td {{
    font-weight: 700;
    background: #f3f4f6;
  }}
  .page-footer {{
    position: absolute;
    right: 22mm;
    bottom: 7mm;
    font-size: 9pt;
  }}
</style>
</head>
<body>
{body}
</body>
</html>
"#
    )
}

fn find_headless_browser() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

/// Exporte la liste au format PDF A4 Paysage (avec rendu Arabe RTL parfait via Edge/Chrome headless).
pub fn export_pdf(
    output_pdf: &Path,
    result: &ValidationResult,
    opts: &ExportOptions,
) -> AppResult<()> {
    let browser = find_headless_browser().ok_or(AppError::BrowserNotFound)?;

    let html = build_printable_html(result, opts);
    let temp_html = std::env::temp_dir().join(format!(
        "app_controle_export_{}_{}.html",
        std::process::id(),
        chrono::Local::now().format("%Y%m%d_%H%M%S_%3f")
    ));
    fs::write(&temp_html, html.as_bytes())
        .map_err(|e| AppError::io("Impossible de créer le fichier temporaire HTML", e))?;

    let pdf_arg = format!("--print-to-pdf={}", output_pdf.display());
    let file_url = format!("file:///{}", temp_html.to_string_lossy().replace('\\', "/"));

    let mut cmd = Command::new(&browser);
    cmd.args([
        "--headless=new",
        "--disable-gpu",
        "--no-pdf-header-footer",
        "--print-to-pdf-no-header",
        &pdf_arg,
        &file_url,
    ]);

    #[cfg(target_os = "windows")]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let status = cmd
        .status()
        .map_err(|e| AppError::io("Échec lancement générateur PDF", e))?;

    let _ = fs::remove_file(&temp_html);

    if status.success() && output_pdf.exists() {
        Ok(())
    } else {
        Err(AppError::PdfGenerationFailed)
    }
}

/// Exporte la liste au format Excel natif (.xlsx) fidèle au modèle officiel A4 Paysage.
pub fn export_excel(
    output_xlsx: &Path,
    result: &ValidationResult,
    opts: &ExportOptions,
) -> AppResult<()> {
    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet.set_name("Liste Globale")?;

    // Mise en page A4 Paysage
    sheet.set_landscape();
    sheet.set_paper_size(9); // A4
    sheet.set_print_fit_to_pages(1, 0);
    sheet.set_margins(0.35, 0.35, 0.4, 0.4, 0.2, 0.2);

    // Largeurs de colonnes
    let widths = [7.0, 16.0, 24.0, 30.0, 15.0, 15.0, 32.0];
    for (col, w) in widths.iter().enumerate() {
        sheet.set_column_width(col as u16, *w)?;
    }

    let fmt_rep = Format::new()
        .set_font_name("Arial")
        .set_font_size(11)
        .set_align(FormatAlign::Center);
    let fmt_fr = Format::new()
        .set_font_name("Times New Roman")
        .set_font_size(11);
    let fmt_ar = Format::new()
        .set_font_name("Arial")
        .set_font_size(11)
        .set_align(FormatAlign::Center);
    let fmt_title = Format::new()
        .set_font_name("Arial")
        .set_font_size(13)
        .set_bold()
        .set_italic()
        .set_align(FormatAlign::Center);

    let fmt_th = Format::new()
        .set_font_name("Arial")
        .set_font_size(9.5)
        .set_bold()
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);
    let fmt_center = Format::new()
        .set_font_name("Arial")
        .set_font_size(9.5)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);
    let fmt_left = Format::new()
        .set_font_name("Arial")
        .set_font_size(9.5)
        .set_align(FormatAlign::Left)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);
    let fmt_num = Format::new()
        .set_font_name("Arial")
        .set_font_size(9.5)
        .set_align(FormatAlign::Right)
        .set_align(FormatAlign::VerticalCenter)
        .set_num_format("#,##0.00")
        .set_border(FormatBorder::Thin);
    let fmt_total_lbl = Format::new()
        .set_font_name("Arial")
        .set_font_size(9.5)
        .set_bold()
        .set_align(FormatAlign::Right)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);
    let fmt_total_num = Format::new()
        .set_font_name("Arial")
        .set_font_size(9.5)
        .set_bold()
        .set_align(FormatAlign::Right)
        .set_align(FormatAlign::VerticalCenter)
        .set_num_format("#,##0.00")
        .set_border(FormatBorder::Thin);

    // En-tête officiel
    sheet.merge_range(
        0,
        0,
        0,
        6,
        "REPUBLIQUE ALGERIENNE DEMOCRATIQUE ET POPULAIRE",
        &fmt_rep,
    )?;

    let drt = if opts.direction_regionale.trim().is_empty() {
        "Direction Régionale du Trésor à ...................................".to_string()
    } else {
        format!(
            "Direction Régionale du Trésor à {}",
            opts.direction_regionale.trim()
        )
    };
    let poste = if opts.poste_comptable.trim().is_empty() {
        "Poste Comptable : ........................................................".to_string()
    } else {
        format!("Poste Comptable : {}", opts.poste_comptable.trim())
    };
    let ord = if opts.ordonnateur.trim().is_empty() {
        "Ordonnateur : ................................................................".to_string()
    } else {
        format!("Ordonnateur : {}", opts.ordonnateur.trim())
    };

    sheet.write_string_with_format(1, 0, "Ministère des Finances", &fmt_fr)?;
    sheet.write_string_with_format(
        2,
        0,
        "Direction Générale du Trésor et de la Comptabilité",
        &fmt_fr,
    )?;
    sheet.write_string_with_format(3, 0, &drt, &fmt_fr)?;
    sheet.write_string_with_format(4, 0, &poste, &fmt_fr)?;
    sheet.write_string_with_format(5, 0, &ord, &fmt_fr)?;

    sheet.merge_range(1, 5, 1, 6, "وزارة المالية", &fmt_ar)?;
    sheet.merge_range(2, 5, 2, 6, "المديرية العامة للخزينة و المحاسبة", &fmt_ar)?;
    sheet.merge_range(3, 5, 3, 6, "المديرية الجهوية للخزينة", &fmt_ar)?;

    let titre = if opts.titre.trim().is_empty() {
        "Liste Globale"
    } else {
        opts.titre.trim()
    };
    sheet.merge_range(6, 0, 6, 6, titre, &fmt_title)?;

    // En-tête du tableau (ligne 8 -> index 8)
    let header_row: u32 = 8;
    let headers = [
        "Ligne",
        "N° SS",
        "N° Compte",
        "Nom et prénom",
        "Net",
        "Rendement",
        "Observation",
    ];
    sheet.set_row_height(header_row, 20)?;
    for (col, title) in headers.iter().enumerate() {
        sheet.write_string_with_format(header_row, col as u16, *title, &fmt_th)?;
    }
    sheet.set_repeat_rows(header_row, header_row)?;

    // Données
    let first_data_row = header_row + 1;
    for (i, line) in result.lines.iter().enumerate() {
        let r = first_data_row + i as u32;
        sheet.set_row_height(r, 18)?;
        sheet.write_number_with_format(r, 0, line.line_number as f64, &fmt_center)?;
        sheet.write_string_with_format(r, 1, &line.nss, &fmt_center)?;
        sheet.write_string_with_format(r, 2, &line.rip, &fmt_center)?;
        sheet.write_string_with_format(r, 3, line.nom_raw.trim(), &fmt_left)?;

        if let Some(m1) = line.montant1_centimes {
            sheet.write_number_with_format(r, 4, (m1 as f64) / 100.0, &fmt_num)?;
        } else {
            sheet.write_string_with_format(r, 4, &line.montant1_raw, &fmt_left)?;
        }

        if let Some(m2) = line.montant2_centimes {
            sheet.write_number_with_format(r, 5, (m2 as f64) / 100.0, &fmt_num)?;
        } else {
            sheet.write_string_with_format(r, 5, &line.montant2_raw, &fmt_left)?;
        }

        let obs = observation_for_line(line, opts.include_observations);
        sheet.write_string_with_format(r, 6, &obs, &fmt_left)?;
    }

    // Ligne Total avec formules Excel SUM
    if opts.include_totals && !result.lines.is_empty() {
        let total_row = first_data_row + result.lines.len() as u32;
        let excel_first = first_data_row + 1;
        let excel_last = first_data_row + result.lines.len() as u32;
        sheet.set_row_height(total_row, 20)?;
        sheet.merge_range(
            total_row,
            0,
            total_row,
            3,
            &format!("TOTAL ({} lignes)", result.lines.len()),
            &fmt_total_lbl,
        )?;
        sheet.write_formula_with_format(
            total_row,
            4,
            format!("=SUM(E{excel_first}:E{excel_last})").as_str(),
            &fmt_total_num,
        )?;
        sheet.write_formula_with_format(
            total_row,
            5,
            format!("=SUM(F{excel_first}:F{excel_last})").as_str(),
            &fmt_total_num,
        )?;
        sheet.write_string_with_format(total_row, 6, "", &fmt_left)?;
    }

    sheet.set_footer("&RPage &P / &N");

    workbook.save(output_xlsx)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::validator::parse_and_validate;

    #[test]
    fn test_html_and_xlsx_generation() {
        let lines = vec![
            "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P".to_string(),
            "*0079999900185806983500000099946670000005262894943364000844BACHIRI SABIHA             P".to_string(),
        ];
        let res = parse_and_validate(&lines);
        let opts = ExportOptions::default();

        let html = build_printable_html(&res, &opts);
        assert!(html.contains("REPUBLIQUE ALGERIENNE DEMOCRATIQUE ET POPULAIRE"));
        assert!(html.contains("وزارة المالية"));
        assert!(html.contains("SOUADEK SARRA"));
        assert!(html.contains("Page 1 / 1"));

        let tmp_xlsx = std::env::temp_dir().join("app_controle_unit_test.xlsx");
        export_excel(&tmp_xlsx, &res, &opts).expect("export_excel should succeed");
        assert!(tmp_xlsx.exists());
        let _ = fs::remove_file(tmp_xlsx);
    }

    #[test]
    fn test_pdf_pagination_reserves_space_for_total_row() {
        let sample = "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P".to_string();
        let lines = vec![sample; 19];
        let res = parse_and_validate(&lines);

        let html_with_totals = build_printable_html(&res, &ExportOptions::default());
        assert!(html_with_totals.contains("Page 2 / 2"));

        let opts_no_totals = ExportOptions {
            include_totals: false,
            ..Default::default()
        };
        let html_no_totals = build_printable_html(&res, &opts_no_totals);
        assert!(html_no_totals.contains("Page 1 / 1"));
    }
}
