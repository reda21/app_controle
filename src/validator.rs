use std::collections::HashMap;
use std::fmt::Write as _;

pub const EXPECTED_LINE_LEN: usize = 87;

pub const PREFIX_START: usize = 0;
pub const PREFIX_END: usize = 1;
pub const RIP_START: usize = 1;
pub const RIP_END: usize = 21;
pub const M1_START: usize = 21;
pub const M1_END: usize = 34;
pub const M2_START: usize = 34;
pub const M2_END: usize = 47;
pub const NSS_START: usize = 47;
pub const NSS_END: usize = 59;
pub const NOM_START: usize = 59;
pub const NOM_END: usize = 86;
pub const STATUT_START: usize = 86;
pub const STATUT_END: usize = 87;

pub const RIP_LEN: usize = RIP_END - RIP_START;
pub const MONTANT_LEN: usize = M1_END - M1_START;
pub const NSS_LEN: usize = NSS_END - NSS_START;
pub const NOM_LEN: usize = NOM_END - NOM_START;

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
    pub line_number: usize,dans l'histoque j'ai choisi un fichier dans fllash disque n'est plus connecter l'application c'est bugé
    pub raw: String,
    pub char_len: usize,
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
    /// Texte pré-normalisé en minuscules pour accélérer la recherche instantanée.
    pub search_haystack: String,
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

fn slice_ascii(s: &str, start: usize, end: usize) -> String {
    if start >= s.len() {
        return String::new();
    }
    let clamped_end = end.min(s.len());
    s[start..clamped_end].to_string()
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

/// Formate un montant en centimes en chaîne lisible (ex: 8754448 -> "87 544,48")
/// avec une seule allocation de `String`.
pub fn format_centimes(centimes: u64) -> String {
    format_centimes_sep(centimes, ',')
}

/// Formate un montant en centimes pour l'édition avec point décimal (ex: 1135225 -> "11 352.25").
pub fn format_centimes_dot(centimes: u64) -> String {
    format_centimes_sep(centimes, '.')
}

fn format_centimes_sep(centimes: u64, decimal_sep: char) -> String {
    let mut dinars = centimes / 100;
    let cents = centimes % 100;

    // u64::MAX / 100 a au plus 18 chiffres
    let mut digits = [0u8; 20];
    let mut len = 0usize;
    if dinars == 0 {
        digits[0] = b'0';
        len = 1;
    } else {
        while dinars > 0 {
            digits[len] = b'0' + (dinars % 10) as u8;
            dinars /= 10;
            len += 1;
        }
    }

    let spaces = (len.saturating_sub(1)) / 3;
    let mut out = String::with_capacity(len + spaces + 3);
    for i in (0..len).rev() {
        out.push(digits[i] as char);
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
    }
    let _ = write!(out, "{decimal_sep}{cents:02}");
    out
}

/// Nettoie la saisie temps réel d'un montant :
/// - autorise uniquement les chiffres, espaces et un seul séparateur décimal (`.` ou `,`, normalisé en `.`)
/// - bloque à 11 chiffres maximum avant la virgule (= 13 chiffres maximum en centimes)
/// - bloque à 2 chiffres maximum après la virgule.
pub fn sanitize_montant_input(input: &str) -> String {
    let max_int_digits = MONTANT_LEN - 2; // 11 chiffres entiers + 2 centimes = 13 chiffres max
    let mut out = String::with_capacity(input.len());
    let mut int_digits = 0usize;
    let mut frac_digits = 0usize;
    let mut seen_sep = false;

    for ch in input.chars() {
        match ch {
            '0'..='9' => {
                if !seen_sep {
                    if int_digits < max_int_digits {
                        out.push(ch);
                        int_digits += 1;
                    }
                } else if frac_digits < 2 {
                    out.push(ch);
                    frac_digits += 1;
                }
            }
            '.' | ',' => {
                if !seen_sep {
                    out.push('.');
                    seen_sep = true;
                }
            }
            ' ' | '\u{00A0}' if !seen_sep && !out.is_empty() && !out.ends_with(' ') => {
                out.push(' ');
            }
            _ => {}
        }
    }

    out
}

/// Retourne le nombre de chiffres équivalent en centimes (max 13) pour le compteur UI.
pub fn montant_centimes_digit_count(input: &str) -> usize {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return 0;
    }
    let (int_part, frac_part) = match cleaned.find(['.', ',']) {
        Some(pos) => (&cleaned[..pos], Some(&cleaned[pos + 1..])),
        None => (cleaned.as_str(), None),
    };
    let int_digits = int_part.chars().filter(|c| c.is_ascii_digit()).count();
    let frac_digits = frac_part
        .map(|f| f.chars().filter(|c| c.is_ascii_digit()).count())
        .unwrap_or(0);
    if int_digits == 0 && frac_digits == 0 {
        return 0;
    }
    // En centimes, la partie entière occupe `int_digits` chiffres + toujours 2 chiffres pour les centimes.
    int_digits.max(1) + 2
}

/// Convertit un montant saisi (ex: "11 352.25", "11352,5", "11352") en centimes (`u64`).
/// Refuse plus de 2 décimales et tout montant dépassant 13 chiffres en centimes (99 999 999 999.99).
pub fn parse_montant_to_centimes(input: &str, field_label: &str) -> Result<u64, String> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return Err(format!(
            "Erreur {field_label} : veuillez saisir un montant."
        ));
    }

    let sep_count = cleaned.chars().filter(|&c| c == '.' || c == ',').count();
    if sep_count > 1 {
        return Err(format!(
            "Erreur {field_label} : un seul séparateur décimal autorisé (actuellement '{input}')."
        ));
    }

    let (int_part, frac_part) = match cleaned.find(['.', ',']) {
        Some(pos) => (&cleaned[..pos], &cleaned[pos + 1..]),
        None => (cleaned.as_str(), ""),
    };

    if !int_part.chars().all(|c| c.is_ascii_digit())
        || !frac_part.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!(
            "Erreur {field_label} : utilisez uniquement des chiffres et un point décimal (ex: 11 352.25)."
        ));
    }

    if int_part.is_empty() && frac_part.is_empty() {
        return Err(format!(
            "Erreur {field_label} : veuillez saisir un montant."
        ));
    }

    if frac_part.len() > 2 {
        return Err(format!(
            "Erreur {field_label} : maximum 2 chiffres après la virgule (actuellement '{input}')."
        ));
    }

    let max_int_digits = MONTANT_LEN - 2;
    let int_trimmed = int_part.trim_start_matches('0');
    if int_trimmed.len() > max_int_digits {
        return Err(format!(
            "Erreur {field_label} : maximum {MONTANT_LEN} chiffres en centimes ({max_int_digits} chiffres avant la virgule)."
        ));
    }

    let dinars: u64 = if int_part.is_empty() {
        0
    } else {
        int_part.parse::<u64>().map_err(|_| {
            format!("Erreur {field_label} : montant trop grand (maximum {MONTANT_LEN} chiffres).")
        })?
    };

    let cents: u64 = match frac_part.len() {
        0 => 0,
        1 => frac_part.parse::<u64>().unwrap_or(0) * 10,
        2 => frac_part.parse::<u64>().unwrap_or(0),
        _ => unreachable!(),
    };

    let total = dinars
        .checked_mul(100)
        .and_then(|v| v.checked_add(cents))
        .ok_or_else(|| format!("Erreur {field_label} : montant trop grand."))?;

    if total > 9_999_999_999_999 {
        return Err(format!(
            "Erreur {field_label} : dépasse la limite de {MONTANT_LEN} chiffres en centimes."
        ));
    }

    Ok(total)
}

/// Normalise un nom/prénom en MAJUSCULES ASCII sans accents ni espaces superflus.
pub fn normalize_name_ascii(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;

    for ch in input.trim().chars() {
        let mapped = match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => {
                'A'
            }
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

/// Valide les champs saisis dans l'éditeur avant de reconstruire une ligne de 87 caractères.
pub fn validate_editor_fields(
    rip: &str,
    montant1: &str,
    montant2: &str,
    nss: &str,
    nom: &str,
    statut: &str,
) -> Result<(), String> {
    let rip_t = rip.trim();
    let rip_len = rip_t.chars().count();
    if rip_len != RIP_LEN || !rip_t.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "Erreur CCP/RIP : le numéro doit contenir exactement {RIP_LEN} chiffres (actuellement {rip_len})."
        ));
    }

    parse_montant_to_centimes(montant1, "Net à payer")?;
    parse_montant_to_centimes(montant2, "Prime rend.")?;

    let nss_t = nss.trim();
    let nss_len = nss_t.chars().count();
    if nss_len != NSS_LEN || !nss_t.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "Erreur NSS/CNAS : le numéro doit contenir exactement {NSS_LEN} chiffres (actuellement {nss_len})."
        ));
    }

    let statut_t = statut.trim();
    if !matches!(statut_t, "P" | "D" | "I" | "p" | "d" | "i") {
        return Err(format!(
            "Erreur Statut : attendu P, D ou I (actuellement '{statut_t}')."
        ));
    }

    let nom_t = nom.trim();
    let nom_len = nom_t.chars().count();
    if nom_len == 0 {
        return Err("Erreur Nom & Prénom : le champ ne peut pas être vide.".to_string());
    }
    if nom_len > NOM_LEN {
        return Err(format!(
            "Erreur Nom & Prénom : maximum {NOM_LEN} caractères (actuellement {nom_len})."
        ));
    }

    Ok(())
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
    let rip_clean = pad_or_trim_digits(rip, RIP_LEN);
    let m1_clean = pad_or_trim_digits(montant1, MONTANT_LEN);
    let m2_clean = pad_or_trim_digits(montant2, MONTANT_LEN);
    let nss_clean = pad_or_trim_digits(nss, NSS_LEN);

    let mut nom_chars: Vec<char> = nom.chars().take(NOM_LEN).collect();
    while nom_chars.len() < NOM_LEN {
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
        && rip.len() == RIP_LEN
        && rip.starts_with("00799999")
        && rip.chars().all(|c| c.is_ascii_digit())
    {
        if let Ok(ccp) = rip[8..18].parse::<u64>() {
            let expected = compute_algerie_poste_rip_key(ccp);
            rip = format!("{}{expected:02}", &rip[0..18]);
        }
    }

    let mut nss = line.nss.trim().to_string();
    if fix_nss_key
        && nss.len() == NSS_LEN
        && nss.chars().all(|c| c.is_ascii_digit())
        && nss != "000000000000"
    {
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
    let line = parse_single_line(1, &cleaned);
    auto_fix_line(&line, false, false, false)
}

/// Parse et valide une seule ligne sans allocations globales (doublons).
fn parse_single_line(line_number: usize, raw: &str) -> ParsedLine {
    let clean_raw = raw.trim_end_matches(['\r', '\n']).to_string();
    // Chemin rapide ASCII sans allocation de Vec<char>
    let (char_len, prefix, rip, montant1_raw, montant2_raw, nss, nom_raw, statut) =
        if clean_raw.is_ascii() {
            (
                clean_raw.len(),
                slice_ascii(&clean_raw, PREFIX_START, PREFIX_END),
                slice_ascii(&clean_raw, RIP_START, RIP_END),
                slice_ascii(&clean_raw, M1_START, M1_END),
                slice_ascii(&clean_raw, M2_START, M2_END),
                slice_ascii(&clean_raw, NSS_START, NSS_END),
                slice_ascii(&clean_raw, NOM_START, NOM_END),
                slice_ascii(&clean_raw, STATUT_START, STATUT_END),
            )
        } else {
            let chars: Vec<char> = clean_raw.chars().collect();
            (
                chars.len(),
                slice_chars(&chars, PREFIX_START, PREFIX_END),
                slice_chars(&chars, RIP_START, RIP_END),
                slice_chars(&chars, M1_START, M1_END),
                slice_chars(&chars, M2_START, M2_END),
                slice_chars(&chars, NSS_START, NSS_END),
                slice_chars(&chars, NOM_START, NOM_END),
                slice_chars(&chars, STATUT_START, STATUT_END),
            )
        };

    let mut issues = Vec::new();

    // 1. Longueur de ligne (y compris espaces vides en fin de ligne)
    if char_len == 0 {
        issues.push(Issue {
            severity: Severity::Error,
            field: "Ligne",
            message: "Ligne vide".to_string(),
        });
    } else if char_len != EXPECTED_LINE_LEN {
        let trailing_spaces = clean_raw.chars().rev().take_while(|&c| c == ' ').count();
        let msg = if char_len > EXPECTED_LINE_LEN && trailing_spaces > 0 {
            format!(
                "Longueur incorrecte : {char_len} caractères (attendu : {EXPECTED_LINE_LEN}) — {trailing_spaces} espace(s) vide(s) en trop en fin de ligne"
            )
        } else {
            format!("Longueur incorrecte : {char_len} caractères (attendu : {EXPECTED_LINE_LEN})")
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
            message: format!("Doit commencer par '*' (trouvé : '{prefix}')"),
        });
    }

    // 3. RIP (20 chiffres + clé Algérie Poste)
    if rip.len() != RIP_LEN || !rip.chars().all(|c| c.is_ascii_digit()) {
        issues.push(Issue {
            severity: Severity::Error,
            field: "RIP",
            message: format!(
                "RIP invalide (doit contenir exactement {RIP_LEN} chiffres) : '{rip}'"
            ),
        });
    } else if rip.starts_with("00799999") {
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
                "Préfixe hors Algérie Poste ({}) : vérifiez qu'il s'agit bien d'un RIB ba
                    ncaire",
                &rip[0..8]
            ),
        });
    }

    // 4. Net à payer (Montant 1 - 13 chiffres)
    let montant1_centimes =
        if montant1_raw.len() == MONTANT_LEN && montant1_raw.chars().all(|c| c.is_ascii_digit()) {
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
                    "Net à payer invalide ({MONTANT_LEN} chiffres requis) : '{montant1_raw}'"
                ),
            });
            None
        };

    // 5. Prime de rendement (Montant 2 - 13 chiffres)
    let montant2_centimes =
        if montant2_raw.len() == MONTANT_LEN && montant2_raw.chars().all(|c| c.is_ascii_digit()) {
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
                    "Prime de rendement invalide ({MONTANT_LEN} chiffres requis) : '{montant2_raw}'"
                ),
            });
            None
        };

    // 6. NSS / CNAS (strictement 12 chiffres + vérification de la clé)
    if nss.len() != NSS_LEN || !nss.chars().all(|c| c.is_ascii_digit()) {
        issues.push(Issue {
            severity: Severity::Error,
            field: "NSS",
            message: format!(
                "NSS/CNAS invalide (doit contenir strictement {NSS_LEN} chiffres) : '{nss}'"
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

    ParsedLine {
        line_number,
        raw: clean_raw,
        char_len,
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
        search_haystack: String::new(),
    }
}

fn build_search_haystack(line: &ParsedLine) -> String {
    let mut s = String::with_capacity(128);
    let _ = write!(
        s,
        "{}\0{}\0{}\0{}\0{}\0{}",
        line.nom_raw.to_lowercase(),
        line.rip,
        line.nss,
        line.montant1_raw,
        line.montant2_raw,
        line.line_number
    );
    for iss in &line.issues {
        s.push('\0');
        s.push_str(&iss.field.to_lowercase());
        s.push(' ');
        s.push_str(&iss.message.to_lowercase());
    }
    s
}

pub fn parse_and_validate(raw_lines: &[String]) -> ValidationResult {
    let mut parsed_lines = Vec::with_capacity(raw_lines.len());
    let mut rip_occurrences: HashMap<String, Vec<usize>> = HashMap::new();
    let mut nss_occurrences: HashMap<String, Vec<usize>> = HashMap::new();

    for (idx, raw) in raw_lines.iter().enumerate() {
        let line_number = idx + 1;
        let line = parse_single_line(line_number, raw);

        if line.rip.len() == RIP_LEN && line.rip.chars().all(|c| c.is_ascii_digit()) {
            rip_occurrences
                .entry(line.rip.clone())
                .or_default()
                .push(line_number);
        }
        if line.nss.len() == NSS_LEN
            && line.nss.chars().all(|c| c.is_ascii_digit())
            && line.nss != "000000000000"
        {
            nss_occurrences
                .entry(line.nss.clone())
                .or_default()
                .push(line_number);
        }

        parsed_lines.push(line);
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

    // Calcul des sévérités finales, totaux et index de recherche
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
        item.search_haystack = build_search_haystack(item);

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

fn csv_escape_field(value: &str) -> String {
    if value.contains([';', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Génère un rapport CSV (séparateur ';', BOM UTF-8 pour Excel) des anomalies détectées.
pub fn generate_anomalies_csv(result: &ValidationResult) -> String {
    let mut out = String::from("\u{feff}Ligne;Severite;RIP;NSS;Nom;Champ;Message\r\n");
    for line in &result.lines {
        for issue in &line.issues {
            let sev = match issue.severity {
                Severity::Error => "ERREUR",
                Severity::Warning => "AVERTISSEMENT",
                Severity::Ok => "OK",
            };
            out.push_str(&format!(
                "{};{};{};{};{};{};{}\r\n",
                line.line_number,
                sev,
                csv_escape_field(&line.rip),
                csv_escape_field(&line.nss),
                csv_escape_field(line.nom_raw.trim()),
                csv_escape_field(issue.field),
                csv_escape_field(&issue.message),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_montant_to_centimes_valid_and_invalid() {
        assert_eq!(parse_montant_to_centimes("11 352.25", "Net"), Ok(1_135_225));
        assert_eq!(parse_montant_to_centimes("11352,5", "Net"), Ok(1_135_250));
        assert_eq!(parse_montant_to_centimes("11352", "Net"), Ok(1_135_200));
        assert_eq!(
            parse_montant_to_centimes("99999999999.99", "Net"),
            Ok(9_999_999_999_999)
        );
        assert!(parse_montant_to_centimes("", "Net").is_err());
        assert!(parse_montant_to_centimes("1.2.3", "Net").is_err());
        assert!(parse_montant_to_centimes("12.345", "Net").is_err());
        assert!(parse_montant_to_centimes("abc", "Net").is_err());
        assert!(parse_montant_to_centimes("100000000000", "Net").is_err());
    }

    #[test]
    fn test_sanitize_montant_input_limits() {
        assert_eq!(sanitize_montant_input("12a3,4567"), "123.45");
        assert_eq!(sanitize_montant_input("1,2,3"), "1.23");
        assert_eq!(sanitize_montant_input("123456789012"), "12345678901");
    }

    #[test]
    fn test_normalize_name_ascii() {
        assert_eq!(
            normalize_name_ascii("  Élodie-Anne  O'Brien "),
            "ELODIE ANNE O BRIEN"
        );
        assert_eq!(normalize_name_ascii("François  Müller"), "FRANCOIS MULLER");
    }

    #[test]
    fn test_fix_raw_line_length_always_87() {
        let valid = "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P";
        assert_eq!(valid.chars().count(), EXPECTED_LINE_LEN);
        assert_eq!(fix_raw_line_length(valid), valid);
        // Espaces de fin superflus supprimés
        assert_eq!(fix_raw_line_length(&format!("{valid}   ")), valid);
        // Ligne trop courte : reconstruite à 87 caractères exactement
        assert_eq!(
            fix_raw_line_length("*0079999900197179234400")
                .chars()
                .count(),
            EXPECTED_LINE_LEN
        );
    }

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
        assert_eq!(format_centimes(0), "0,00");
        assert_eq!(format_centimes(50), "0,50");
        assert_eq!(format_centimes(100), "1,00");
        assert_eq!(format_centimes(8754448), "87 544,48");
        assert_eq!(format_centimes(123456789), "1 234 567,89");
        assert_eq!(format_centimes(100000000000), "1 000 000 000,00");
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
        // Somme pondérée > 99 -> None
        assert_eq!(compute_cnas_nss_key("9999999999"), None);

        let bad_key = "*0079999900197179234400000087544480000003768645951728004899SOUADEK SARRA              P".to_string();
        let res = parse_and_validate(&[bad_key]);
        assert_eq!(res.summary.error_count, 1);
        assert!(res.lines[0]
            .issues
            .iter()
            .any(|i| i.field == "NSS" && i.message.contains("attendu 39")));

        let bad_char = "*0079999900197179234400000087544480000003768645951728004A39SOUADEK SARRA              P".to_string();
        let res2 = parse_and_validate(&[bad_char]);
        assert_eq!(res2.summary.error_count, 1);
    }

    #[test]
    fn test_trailing_spaces_detected_and_fixed() {
        let with_spaces = "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P   ".to_string();
        let res = parse_and_validate(std::slice::from_ref(&with_spaces));
        assert_eq!(res.summary.error_count, 1);
        assert!(res.lines[0].issues[0].message.contains("espace(s) vide(s)"));
        let fixed = fix_raw_line_length(&with_spaces);
        assert_eq!(fixed.chars().count(), 87);
        let res2 = parse_and_validate(&[fixed]);
        assert_eq!(res2.summary.ok_count, 1);
    }

    #[test]
    fn test_non_algerie_poste_rib_warning_and_utf8_line() {
        let rib_banque = "*0020001200123456789000000087544480000003768645951728004839SOUADEK SARRA              P".to_string();
        let res = parse_and_validate(&[rib_banque]);
        assert_eq!(res.summary.warning_count, 1);
        assert_eq!(res.summary.error_count, 0);

        let utf8_line = "*0079999900197179234400000087544480000003768645951728004839SOUADEK ÉLODIE             P".to_string();
        let res2 = parse_and_validate(&[utf8_line]);
        assert_eq!(res2.lines[0].char_len, 87);
        assert_eq!(res2.summary.error_count, 1);
        assert!(res2.lines[0].issues.iter().any(|i| i.field == "Nom"));
    }

    #[test]
    fn test_validate_editor_fields() {
        assert!(validate_editor_fields(
            "00799999001971792344",
            "8754448",
            "3768645",
            "951728004839",
            "SOUADEK SARRA",
            "P"
        )
        .is_ok());

        // La virgule décimale est acceptée (87 544,48 DA) ...
        assert!(validate_editor_fields(
            "00799999001971792344",
            "87544,48",
            "0",
            "951728004839",
            "SOUADEK SARRA",
            "P"
        )
        .is_ok());

        // ... mais pas deux séparateurs décimaux.
        assert!(validate_editor_fields(
            "00799999001971792344",
            "87544,4,8",
            "0",
            "951728004839",
            "SOUADEK SARRA",
            "P"
        )
        .is_err());

        assert!(validate_editor_fields(
            "00799999001971792344",
            "100",
            "0",
            "12345",
            "SOUADEK SARRA",
            "P"
        )
        .is_err());

        assert!(validate_editor_fields(
            "00799999001971792344",
            "100",
            "0",
            "951728004839",
            "SOUADEK SARRA",
            "X"
        )
        .is_err());
    }

    #[test]
    fn test_csv_escape_and_bom() {
        assert_eq!(csv_escape_field("simple"), "simple");
        assert_eq!(csv_escape_field("a;b\"c"), "\"a;b\"\"c\"");
        let bad = "*0079999900197179239900000087544480000003768645951728004839SOUADEK;\"SARRA\"            P".to_string();
        let res = parse_and_validate(&[bad]);
        let csv = generate_anomalies_csv(&res);
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("\"SOUADEK;\"\"SARRA\"\"\""));
    }
}
