use std::collections::HashMap;

pub const EXPECTED_LINE_LEN: usize = 87;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Ok,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct Issue {
    pub severity: Severity,
    pub field: &'static str,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct ParsedLine {
    pub line_number: usize,
    pub raw: String,
    pub char_len: usize,
    #[allow(dead_code)]
    pub prefix: String,
    pub rip: String,
    pub montant1_raw: String,
    pub montant2_raw: String,
    pub montant1_centimes: Option<u64>,
    pub montant2_centimes: Option<u64>,
    pub nss: String,
    pub nom_raw: String,
    pub statut: String,
    pub issues: Vec<Issue>,
    pub severity: Severity,
}

#[derive(Debug, Clone)]
pub struct ValidationSummary {
    pub total_lines: usize,
    pub ok_count: usize,
    pub warning_count: usize,
    pub error_count: usize,
    pub total_montant1_centimes: u64,
    pub total_montant2_centimes: u64,
    pub duplicate_rip_count: usize,
    pub duplicate_nss_count: usize,
}

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub lines: Vec<ParsedLine>,
    pub summary: ValidationSummary,
}

fn slice_chars(chars: &[char], start: usize, end: usize) -> String {
    if start >= chars.len() {
        return String::new();
    }
    let clamped_end = end.min(chars.len());
    chars[start..clamped_end].iter().collect()
}

/// Calcule la clé RIP Algérie Poste (2 chiffres) à partir des 10 chiffres du compte CCP.
/// Formule officielle : 97 - ((compte * 100 + 85) % 97)
pub fn compute_algerie_poste_rip_key(ccp_account: u64) -> u64 {
    let rem = ((ccp_account as u128) * 100 + 85) % 97;
    (97 - rem) as u64
}

/// Calcule la clé NSS / CNAS (2 chiffres) à partir des 10 premiers chiffres (corps).
/// Formule officielle (App_controle / CNAS) :
/// positions impaires (1,3,5,7,9) × 2 + positions paires (2,4,6,8,10) × 1, puis 99 - somme.
pub fn compute_cnas_nss_key(corps_10: &str) -> Option<String> {
    if corps_10.len() != 10 || !corps_10.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let mut somme: i32 = 0;
    for (i, ch) in corps_10.chars().enumerate() {
        let d = (ch as u8 - b'0') as i32;
        if (i + 1) % 2 == 1 {
            somme += d * 2;
        } else {
            somme += d;
        }
    }
    let cle = 99 - somme;
    if !(0..=99).contains(&cle) {
        return None;
    }
    Some(format!("{cle:02}"))
}

/// Formate un montant en centimes en chaîne lisible (ex: 8754448 -> "87 544,48").
pub fn format_centimes(centimes: u64) -> String {
    let dinars = centimes / 100;
    let cents = centimes % 100;
    let s = dinars.to_string();
    let mut grouped = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(' ');
        }
        grouped.push(ch);
    }
    let int_part: String = grouped.chars().rev().collect();
    format!("{int_part},{cents:02}")
}

/// Normalise un nom/prénom en MAJUSCULES ASCII sans accents ni espaces superflus.
pub fn normalize_name_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;

    for ch in input.trim().chars() {
        let mapped = match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'A',
            'ç' | 'Ç' => 'C',
            'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'E',
            'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'I',
            'ñ' | 'Ñ' => 'N',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'O',
            'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'U',
            'ý' | 'ÿ' | 'Ý' | 'Ÿ' => 'Y',
            '-' | '\'' | '.' | '/' => ' ',
            c if c.is_ascii_alphanumeric() => c.to_ascii_uppercase(),
            c if c.is_whitespace() => ' ',
            _ => continue,
        };

        if mapped == ' ' {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }

    out.trim().to_string()
}

/// Construit une ligne exacte de 87 caractères à partir des champs saisis.
pub fn build_fixed_line(
    rip: &str,
    montant1: &str,
    montant2: &str,
    nss: &str,
    nom: &str,
    statut: &str,
) -> String {
    let rip_clean = pad_or_trim_digits(rip, 20);
    let m1_clean = pad_or_trim_digits(montant1, 13);
    let m2_clean = pad_or_trim_digits(montant2, 13);
    let nss_clean = pad_or_trim_digits(nss, 12);

    let mut nom_chars: Vec<char> = nom.chars().take(27).collect();
    while nom_chars.len() < 27 {
        nom_chars.push(' ');
    }
    let nom_padded: String = nom_chars.into_iter().collect();

    let st_char = statut
        .trim()
        .chars()
        .next()
        .unwrap_or('P')
        .to_ascii_uppercase();

    format!("*{rip_clean}{m1_clean}{m2_clean}{nss_clean}{nom_padded}{st_char}")
}

fn pad_or_trim_digits(input: &str, width: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().all(|c| c.is_ascii_digit()) && trimmed.len() <= width {
        format!("{trimmed:0>width$}")
    } else {
        let mut chars: Vec<char> = trimmed.chars().take(width).collect();
        while chars.len() < width {
            chars.push(' ');
        }
        chars.into_iter().collect()
    }
}

/// Tente une correction automatique sûre d'une ligne (clé RIP, clé NSS, nom ASCII MAJ, padding 87 car.).
pub fn auto_fix_line(
    line: &ParsedLine,
    fix_rip_key: bool,
    fix_nss_key: bool,
    normalize_names: bool,
) -> String {
    let mut rip = line.rip.trim().to_string();
    if fix_rip_key
        && rip.len() == 20
        && rip.starts_with("00799999")
        && rip.chars().all(|c| c.is_ascii_digit())
    {
        if let Ok(ccp) = rip[8..18].parse::<u64>() {
            let expected = compute_algerie_poste_rip_key(ccp);
            rip = format!("{}{expected:02}", &rip[0..18]);
        }
    }

    let mut nss = line.nss.trim().to_string();
    if fix_nss_key && nss.len() == 12 && nss.chars().all(|c| c.is_ascii_digit()) && nss != "000000000000" {
        if let Some(expected) = compute_cnas_nss_key(&nss[0..10]) {
            nss = format!("{}{expected}", &nss[0..10]);
        }
    }

    let nom = if normalize_names {
        normalize_name_ascii(&line.nom_raw)
    } else {
        line.nom_raw.trim_end().to_string()
    };

    let statut = if line.statut.trim().is_empty() {
        "P".to_string()
    } else {
        line.statut.trim().to_ascii_uppercase()
    };

    build_fixed_line(
        &rip,
        &line.montant1_raw,
        &line.montant2_raw,
        &nss,
        &nom,
        &statut,
    )
}

/// Corrige une ligne brute pour la ramener exactement à 87 caractères
/// (supprime d'abord les espaces vides en fin de ligne, sinon reconstruit proprement).
pub fn fix_raw_line_length(raw: &str) -> String {
    let cleaned: String = raw.chars().filter(|&c| c != '\r' && c != '\n').collect();
    let trimmed_end = cleaned.trim_end_matches(' ');
    if trimmed_end.chars().count() == EXPECTED_LINE_LEN {
        return trimmed_end.to_string();
    }
    let res = parse_and_validate(&[cleaned]);
    if let Some(line) = res.lines.first() {
        auto_fix_line(line, false, false, false)
    } else {
        build_fixed_line("00799999000000000000", "0", "0", "000000000000", "", "P")
    }
}

pub fn parse_and_validate(raw_lines: &[String]) -> ValidationResult {
    let mut parsed_lines = Vec::with_capacity(raw_lines.len());
    let mut rip_occurrences: HashMap<String, Vec<usize>> = HashMap::new();
    let mut nss_occurrences: HashMap<String, Vec<usize>> = HashMap::new();

    for (idx, raw) in raw_lines.iter().enumerate() {
        let line_number = idx + 1;
        let clean_raw = raw.trim_end_matches(['\r', '\n']).to_string();
        let chars: Vec<char> = clean_raw.chars().collect();
        let char_len = chars.len();

        let prefix = slice_chars(&chars, 0, 1);
        let rip = slice_chars(&chars, 1, 21);
        let montant1_raw = slice_chars(&chars, 21, 34);
        let montant2_raw = slice_chars(&chars, 34, 47);
        let nss = slice_chars(&chars, 47, 59);
        let nom_raw = slice_chars(&chars, 59, 86);
        let statut = slice_chars(&chars, 86, 87);

        let mut issues = Vec::new();

        // 1. Longueur de ligne (y compris espaces vides en fin de ligne)
        if char_len == 0 {
            issues.push(Issue {
                severity: Severity::Error,
                field: "Ligne",
                message: "Ligne vide".to_string(),
            });
        } else if char_len != EXPECTED_LINE_LEN {
            let trailing_spaces = clean_raw.len() - clean_raw.trim_end_matches(' ').len();
            let msg = if char_len > EXPECTED_LINE_LEN && trailing_spaces > 0 {
                format!(
                    "Longueur incorrecte : {char_len} caractères (attendu : {EXPECTED_LINE_LEN}) — {trailing_spaces} espace(s) vide(s) en trop en fin de ligne"
                )
            } else {
                format!(
                    "Longueur incorrecte : {char_len} caractères (attendu : {EXPECTED_LINE_LEN})"
                )
            };
            issues.push(Issue {
                severity: Severity::Error,
                field: "Longueur",
                message: msg,
            });
        }

        // 2. Préfixe '*'
        if prefix != "*" {
            issues.push(Issue {
                severity: Severity::Error,
                field: "Préfixe",
                message: format!("Doit commencer par '*' (trouvé : '{}')", prefix),
            });
        }

        // 3. RIP (20 chiffres + clé Algérie Poste)
        if rip.len() != 20 || !rip.chars().all(|c| c.is_ascii_digit()) {
            issues.push(Issue {
                severity: Severity::Error,
                field: "RIP",
                message: format!("RIP invalide (doit contenir exactement 20 chiffres) : '{rip}'"),
            });
        } else {
            rip_occurrences
                .entry(rip.clone())
                .or_default()
                .push(line_number);

            if rip.starts_with("00799999") {
                let ccp_res = rip[8..18].parse::<u64>();
                let key_res = rip[18..20].parse::<u64>();
                if let (Ok(ccp), Ok(key)) = (ccp_res, key_res) {
                    if ccp == 0 {
                        issues.push(Issue {
                            severity: Severity::Error,
                            field: "RIP",
                            message: "Numéro de compte CCP nul (0000000000)".to_string(),
                        });
                    } else {
                        let expected_key = compute_algerie_poste_rip_key(ccp);
                        if key != expected_key {
                            issues.push(Issue {
                                severity: Severity::Error,
                                field: "RIP",
                                message: format!(
                                    "Clé RIP Algérie Poste invalide : trouvé {key:02}, attendu {expected_key:02}"
                                ),
                            });
                        }
                    }
                }
            } else {
                issues.push(Issue {
                    severity: Severity::Warning,
                    field: "RIP",
                    message: format!(
                        "Préfixe hors Algérie Poste ({}) : vérifiez qu'il s'agit bien d'un RIB bancaire",
                        &rip[0..8]
                    ),
                });
            }
        }

        // 4. Net à payer (Montant 1 - 13 chiffres)
        let montant1_centimes = if montant1_raw.len() == 13
            && montant1_raw.chars().all(|c| c.is_ascii_digit())
        {
            match montant1_raw.parse::<u64>() {
                Ok(val) => {
                    if val == 0 {
                        issues.push(Issue {
                            severity: Severity::Warning,
                            field: "Net à payer",
                            message: "Net à payer égal à 0,00 DA".to_string(),
                        });
                    }
                    Some(val)
                }
                Err(_) => {
                    issues.push(Issue {
                        severity: Severity::Error,
                        field: "Net à payer",
                        message: "Net à payer hors limite numérique".to_string(),
                    });
                    None
                }
            }
        } else {
            issues.push(Issue {
                severity: Severity::Error,
                field: "Net à payer",
                message: format!(
                    "Net à payer invalide (13 chiffres requis) : '{montant1_raw}'"
                ),
            });
            None
        };

        // 5. Prime de rendement (Montant 2 - 13 chiffres)
        let montant2_centimes = if montant2_raw.len() == 13
            && montant2_raw.chars().all(|c| c.is_ascii_digit())
        {
            match montant2_raw.parse::<u64>() {
                Ok(val) => Some(val),
                Err(_) => {
                    issues.push(Issue {
                        severity: Severity::Error,
                        field: "Prime rend.",
                        message: "Prime de rendement hors limite numérique".to_string(),
                    });
                    None
                }
            }
        } else {
            issues.push(Issue {
                severity: Severity::Error,
                field: "Prime rend.",
                message: format!(
                    "Prime de rendement invalide (13 chiffres requis) : '{montant2_raw}'"
                ),
            });
            None
        };

        // 6. NSS / CNAS (strictement 12 chiffres + vérification de la clé)
        if nss.len() != 12 || !nss.chars().all(|c| c.is_ascii_digit()) {
            issues.push(Issue {
                severity: Severity::Error,
                field: "NSS",
                message: format!(
                    "NSS/CNAS invalide (doit contenir strictement 12 chiffres) : '{nss}'"
                ),
            });
        } else if nss == "000000000000" {
            issues.push(Issue {
                severity: Severity::Error,
                field: "NSS",
                message: "NSS/CNAS nul (000000000000)".to_string(),
            });
        } else {
            let corps = &nss[0..10];
            let cle_donnee = &nss[10..12];
            match compute_cnas_nss_key(corps) {
                Some(cle_attendue) => {
                    if cle_donnee != cle_attendue {
                        issues.push(Issue {
                            severity: Severity::Error,
                            field: "NSS",
                            message: format!(
                                "Clé NSS/CNAS invalide : trouvé {cle_donnee}, attendu {cle_attendue}"
                            ),
                        });
                    }
                }
                None => {
                    issues.push(Issue {
                        severity: Severity::Error,
                        field: "NSS",
                        message: "NSS/CNAS invalide : somme pondérée supérieure à 99".to_string(),
                    });
                }
            }
            nss_occurrences
                .entry(nss.clone())
                .or_default()
                .push(line_number);
        }

        // 7. Nom & Prénom (27 caractères)
        let nom_trimmed = nom_raw.trim();
        if nom_trimmed.is_empty() {
            issues.push(Issue {
                severity: Severity::Error,
                field: "Nom",
                message: "Nom et prénom vides".to_string(),
            });
        } else {
            if nom_raw.starts_with(' ') {
                issues.push(Issue {
                    severity: Severity::Warning,
                    field: "Nom",
                    message: "Espace(s) en début de nom".to_string(),
                });
            }
            if nom_trimmed.contains("  ") {
                issues.push(Issue {
                    severity: Severity::Warning,
                    field: "Nom",
                    message: "Espaces multiples dans le nom".to_string(),
                });
            }
            if nom_trimmed.chars().any(|c| c.is_lowercase()) {
                issues.push(Issue {
                    severity: Severity::Warning,
                    field: "Nom",
                    message: "Contient des minuscules (normalisation MAJUSCULES recommandée)"
                        .to_string(),
                });
            }
            if !nom_trimmed.is_ascii() {
                issues.push(Issue {
                    severity: Severity::Error,
                    field: "Nom",
                    message: "Contient des accents ou caractères non-ASCII".to_string(),
                });
            } else if nom_trimmed
                .chars()
                .any(|c| !(c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '\''))
            {
                issues.push(Issue {
                    severity: Severity::Warning,
                    field: "Nom",
                    message: "Contient des caractères spéciaux inhabituels".to_string(),
                });
            }
        }

        // 8. Code Statut (pos 87 : P = Permanent, D = Déterminé, I = Indéterminé)
        if statut.is_empty() {
            issues.push(Issue {
                severity: Severity::Error,
                field: "Statut",
                message: "Code statut manquant en position 87 (attendu : P, D ou I)".to_string(),
            });
        } else if matches!(statut.as_str(), "P" | "D" | "I") {
            // Valide
        } else if matches!(statut.as_str(), "p" | "d" | "i") {
            issues.push(Issue {
                severity: Severity::Warning,
                field: "Statut",
                message: format!(
                    "Code statut en minuscule : '{statut}' (attendu en majuscule : P, D ou I)"
                ),
            });
        } else {
            issues.push(Issue {
                severity: Severity::Error,
                field: "Statut",
                message: format!(
                    "Code statut invalide : '{statut}' (attendu : P = Permanent, D = Déterminé, I = Indéterminé)"
                ),
            });
        }

        parsed_lines.push(ParsedLine {
            line_number,
            raw: clean_raw,
            char_len,
            prefix,
            rip,
            montant1_raw,
            montant2_raw,
            montant1_centimes,
            montant2_centimes,
            nss,
            nom_raw,
            statut,
            issues,
            severity: Severity::Ok,
        });
    }

    // 9. Contrôles globaux : doublons RIP et NSS
    let mut duplicate_rip_count = 0usize;
    for (rip, lines_idx) in &rip_occurrences {
        if lines_idx.len() > 1 {
            duplicate_rip_count += 1;
            let list = lines_idx
                .iter()
                .map(|n| format!("L{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            for &ln in lines_idx {
                if let Some(item) = parsed_lines.get_mut(ln - 1) {
                    item.issues.push(Issue {
                        severity: Severity::Error,
                        field: "Doublon RIP",
                        message: format!("RIP {rip} en doublon sur les lignes : {list}"),
                    });
                }
            }
        }
    }

    let mut duplicate_nss_count = 0usize;
    for (nss, lines_idx) in &nss_occurrences {
        if lines_idx.len() > 1 {
            duplicate_nss_count += 1;
            let list = lines_idx
                .iter()
                .map(|n| format!("L{n}"))
                .collect::<Vec<_>>()
                .join(", ");
            for &ln in lines_idx {
                if let Some(item) = parsed_lines.get_mut(ln - 1) {
                    item.issues.push(Issue {
                        severity: Severity::Error,
                        field: "Doublon NSS",
                        message: format!("NSS {nss} en doublon sur les lignes : {list}"),
                    });
                }
            }
        }
    }

    // Calcul des sévérités finales et totaux
    let mut ok_count = 0usize;
    let mut warning_count = 0usize;
    let mut error_count = 0usize;
    let mut total_montant1_centimes = 0u64;
    let mut total_montant2_centimes = 0u64;

    for item in &mut parsed_lines {
        let mut sev = Severity::Ok;
        for iss in &item.issues {
            if iss.severity == Severity::Error {
                sev = Severity::Error;
                break;
            } else if iss.severity == Severity::Warning {
                sev = Severity::Warning;
            }
        }
        item.severity = sev;
        match sev {
            Severity::Ok => ok_count += 1,
            Severity::Warning => warning_count += 1,
            Severity::Error => error_count += 1,
        }
        if let Some(m1) = item.montant1_centimes {
            total_montant1_centimes = total_montant1_centimes.saturating_add(m1);
        }
        if let Some(m2) = item.montant2_centimes {
            total_montant2_centimes = total_montant2_centimes.saturating_add(m2);
        }
    }

    let summary = ValidationSummary {
        total_lines: parsed_lines.len(),
        ok_count,
        warning_count,
        error_count,
        total_montant1_centimes,
        total_montant2_centimes,
        duplicate_rip_count,
        duplicate_nss_count,
    };

    ValidationResult {
        lines: parsed_lines,
        summary,
    }
}

/// Génère un rapport CSV (séparateur ';') des anomalies détectées.
pub fn generate_anomalies_csv(result: &ValidationResult) -> String {
    let mut out = String::from("Ligne;Severite;RIP;NSS;Nom;Champ;Message\r\n");
    for line in &result.lines {
        for issue in &line.issues {
            let sev = match issue.severity {
                Severity::Error => "ERREUR",
                Severity::Warning => "AVERTISSEMENT",
                Severity::Ok => "OK",
            };
            let nom = line.nom_raw.trim().replace(';', ",");
            let msg = issue.message.replace(';', ",");
            out.push_str(&format!(
                "{};{};{};{};{};{};{}\r\n",
                line.line_number, sev, line.rip, line.nss, nom, issue.field, msg
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_algerie_poste_rip_key() {
        assert_eq!(compute_algerie_poste_rip_key(19717923), 44);
        assert_eq!(compute_algerie_poste_rip_key(18580698), 35);
        assert_eq!(compute_algerie_poste_rip_key(17569930), 22);
        assert_eq!(compute_algerie_poste_rip_key(16287752), 21);
        assert_eq!(compute_algerie_poste_rip_key(16455132), 50);
    }

    #[test]
    fn test_valid_line_and_lowercase_warning() {
        let lines = vec![
            "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P".to_string(),
            "*0079999900185806983500000099946670000005262894943364000844BACHIRI Sabiha             P".to_string(),
        ];
        let res = parse_and_validate(&lines);
        assert_eq!(res.summary.total_lines, 2);
        assert_eq!(res.summary.ok_count, 1);
        assert_eq!(res.summary.warning_count, 1);
        assert_eq!(res.summary.error_count, 0);
        assert_eq!(res.summary.total_montant1_centimes, 8754448 + 9994667);
    }

    #[test]
    fn test_bad_rip_and_auto_fix() {
        let bad = "*0079999900197179239900000087544480000003768645951728004899Souadek Sarrà              P".to_string();
        let res = parse_and_validate(&[bad]);
        assert_eq!(res.summary.error_count, 1);
        let fixed = auto_fix_line(&res.lines[0], true, true, true);
        assert_eq!(fixed.chars().count(), 87);
        let res2 = parse_and_validate(&[fixed]);
        assert_eq!(res2.summary.ok_count, 1);
        assert_eq!(res2.summary.error_count, 0);
    }

    #[test]
    fn test_duplicate_detection() {
        let l1 = "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P".to_string();
        let res = parse_and_validate(&[l1.clone(), l1]);
        assert_eq!(res.summary.duplicate_rip_count, 1);
        assert_eq!(res.summary.duplicate_nss_count, 1);
        assert_eq!(res.summary.error_count, 2);
    }

    #[test]
    fn test_format_centimes() {
        assert_eq!(format_centimes(8754448), "87 544,48");
        assert_eq!(format_centimes(50), "0,50");
        assert_eq!(format_centimes(123456789), "1 234 567,89");
    }

    #[test]
    fn test_valid_status_codes() {
        let p = "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P".to_string();
        let d = "*0079999900185806983500000099946670000005262894943364000844BACHIRI SABIHA             D".to_string();
        let i = "*0079999900175699302200000099946670000005262894940014015159BOUKHENOUS MERYEM          I".to_string();
        let bad = "*0079999900162877522100000099946670000003508596931223001461DJELOUAH NORA              X".to_string();
        let res = parse_and_validate(&[p, d, i, bad]);
        assert_eq!(res.summary.ok_count, 3);
        assert_eq!(res.summary.error_count, 1);
    }

    #[test]
    fn test_prime_higher_than_net_is_valid() {
        let line = "*0079999900197179234400000010000000000001512529951728004839LAADJ FARES                P".to_string();
        let res = parse_and_validate(&[line]);
        assert_eq!(res.summary.ok_count, 1);
        assert_eq!(res.summary.warning_count, 0);
        assert_eq!(res.summary.error_count, 0);
    }

    #[test]
    fn test_cnas_nss_key_validation() {
        assert_eq!(compute_cnas_nss_key("9517280048").as_deref(), Some("39"));
        assert_eq!(compute_cnas_nss_key("9433640008").as_deref(), Some("44"));
        assert_eq!(compute_cnas_nss_key("9400140151").as_deref(), Some("59"));
        assert_eq!(compute_cnas_nss_key("9312230014").as_deref(), Some("61"));
        assert_eq!(compute_cnas_nss_key("9318180012").as_deref(), Some("54"));

        // Clé erronée détectée
        let bad_key = "*0079999900197179234400000087544480000003768645951728004899SOUADEK SARRA              P".to_string();
        let res = parse_and_validate(&[bad_key]);
        assert_eq!(res.summary.error_count, 1);
        assert!(res.lines[0]
            .issues
            .iter()
            .any(|i| i.field == "NSS" && i.message.contains("attendu 39")));

        // Caractère non numérique dans le NSS détecté
        let bad_char = "*0079999900197179234400000087544480000003768645951728004A39SOUADEK SARRA              P".to_string();
        let res2 = parse_and_validate(&[bad_char]);
        assert_eq!(res2.summary.error_count, 1);
    }

    #[test]
    fn test_trailing_spaces_detected_and_fixed() {
        let with_spaces = "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P   ".to_string();
        let res = parse_and_validate(&[with_spaces.clone()]);
        assert_eq!(res.summary.error_count, 1);
        assert!(res.lines[0].issues[0].message.contains("espace(s) vide(s)"));
        let fixed = fix_raw_line_length(&with_spaces);
        assert_eq!(fixed.chars().count(), 87);
        let res2 = parse_and_validate(&[fixed]);
        assert_eq!(res2.summary.ok_count, 1);
    }
}
