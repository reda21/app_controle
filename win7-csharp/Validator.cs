using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace AppControleWin7
{
    public enum Severity
    {
        Ok = 0,
        Warning = 1,
        Error = 2
    }

    public class Issue
    {
        public Severity Severity { get; set; }
        public string Field { get; set; }
        public string Message { get; set; }

        public Issue(Severity severity, string field, string message)
        {
            Severity = severity;
            Field = field;
            Message = message;
        }
    }

    public class ParsedLine
    {
        public int LineNumber { get; set; }
        public string Raw { get; set; }
        public int CharLen { get; set; }
        public string Rip { get; set; }
        public string Montant1Raw { get; set; }
        public string Montant2Raw { get; set; }
        public ulong? Montant1Centimes { get; set; }
        public ulong? Montant2Centimes { get; set; }
        public string Nss { get; set; }
        public string NomRaw { get; set; }
        public string Statut { get; set; }
        public List<Issue> Issues { get; set; }
        public Severity Severity { get; set; }
        public string SearchHaystack { get; set; }

        public ParsedLine()
        {
            Issues = new List<Issue>();
            Raw = string.Empty;
            Rip = string.Empty;
            Montant1Raw = string.Empty;
            Montant2Raw = string.Empty;
            Nss = string.Empty;
            NomRaw = string.Empty;
            Statut = string.Empty;
            SearchHaystack = string.Empty;
        }
    }

    public class ValidationSummary
    {
        public int TotalLines { get; set; }
        public int OkCount { get; set; }
        public int WarningCount { get; set; }
        public int ErrorCount { get; set; }
        public ulong TotalMontant1Centimes { get; set; }
        public ulong TotalMontant2Centimes { get; set; }
        public int DuplicateRipCount { get; set; }
        public int DuplicateNssCount { get; set; }
    }

    public class ValidationResult
    {
        public List<ParsedLine> Lines { get; set; }
        public ValidationSummary Summary { get; set; }

        public ValidationResult()
        {
            Lines = new List<ParsedLine>();
            Summary = new ValidationSummary();
        }
    }

    public static class Validator
    {
        public const int ExpectedLineLen = 87;

        public const int PrefixStart = 0;
        public const int PrefixEnd = 1;
        public const int RipStart = 1;
        public const int RipEnd = 21;
        public const int M1Start = 21;
        public const int M1End = 34;
        public const int M2Start = 34;
        public const int M2End = 47;
        public const int NssStart = 47;
        public const int NssEnd = 59;
        public const int NomStart = 59;
        public const int NomEnd = 86;
        public const int StatutStart = 86;
        public const int StatutEnd = 87;

        public const int RipLen = RipEnd - RipStart;
        public const int MontantLen = M1End - M1Start;
        public const int NssLen = NssEnd - NssStart;
        public const int NomLen = NomEnd - NomStart;

        private static string Slice(string s, int start, int end)
        {
            if (string.IsNullOrEmpty(s) || start >= s.Length)
                return string.Empty;
            int clampedEnd = Math.Min(end, s.Length);
            return s.Substring(start, clampedEnd - start);
        }

        public static bool IsAsciiDigit(char c)
        {
            return c >= '0' && c <= '9';
        }

        public static bool IsAllAsciiDigits(string s)
        {
            if (s == null) return false;
            for (int i = 0; i < s.Length; i++)
            {
                if (!IsAsciiDigit(s[i])) return false;
            }
            return true;
        }

        public static bool IsAsciiAlphanumeric(char c)
        {
            return (c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z');
        }

        public static bool IsAsciiString(string s)
        {
            for (int i = 0; i < s.Length; i++)
            {
                if (s[i] > 127) return false;
            }
            return true;
        }

        /// <summary>
        /// Calcule la clé RIP Algérie Poste (2 chiffres) à partir des 10 chiffres du compte CCP.
        /// Formule officielle : 97 - ((compte * 100 + 85) % 97)
        /// </summary>
        public static ulong ComputeAlgeriePosteRipKey(ulong ccpAccount)
        {
            decimal val = (decimal)ccpAccount * 100m + 85m;
            decimal rem = val % 97m;
            return (ulong)(97m - rem);
        }

        /// <summary>
        /// Calcule la clé NSS / CNAS (2 chiffres) à partir des 10 premiers chiffres (corps).
        /// Positions impaires (1,3,5,7,9) * 2 + positions paires (2,4,6,8,10) * 1, puis 99 - somme.
        /// </summary>
        public static string ComputeCnasNssKey(string corps10)
        {
            if (string.IsNullOrEmpty(corps10) || corps10.Length != 10 || !IsAllAsciiDigits(corps10))
                return null;

            int somme = 0;
            for (int i = 0; i < 10; i++)
            {
                int d = corps10[i] - '0';
                if ((i + 1) % 2 == 1)
                    somme += d * 2;
                else
                    somme += d;
            }

            int cle = 99 - somme;
            if (cle < 0 || cle > 99)
                return null;

            return cle.ToString("00", CultureInfo.InvariantCulture);
        }

        public static string FormatCentimes(ulong centimes)
        {
            return FormatCentimesSep(centimes, ',');
        }

        public static string FormatCentimesDot(ulong centimes)
        {
            return FormatCentimesSep(centimes, '.');
        }

        private static string FormatCentimesSep(ulong centimes, char decimalSep)
        {
            ulong dinars = centimes / 100UL;
            ulong cents = centimes % 100UL;
            string dStr = dinars.ToString(CultureInfo.InvariantCulture);

            StringBuilder sb = new StringBuilder(dStr.Length + dStr.Length / 3 + 3);
            int len = dStr.Length;
            for (int i = 0; i < len; i++)
            {
                if (i > 0 && (len - i) % 3 == 0)
                    sb.Append(' ');
                sb.Append(dStr[i]);
            }
            sb.Append(decimalSep);
            sb.Append(cents.ToString("00", CultureInfo.InvariantCulture));
            return sb.ToString();
        }

        public static string SanitizeMontantInput(string input)
        {
            if (string.IsNullOrEmpty(input)) return string.Empty;
            int maxIntDigits = MontantLen - 2; // 11
            StringBuilder sb = new StringBuilder(input.Length);
            int intDigits = 0;
            int fracDigits = 0;
            bool seenSep = false;

            for (int i = 0; i < input.Length; i++)
            {
                char ch = input[i];
                if (IsAsciiDigit(ch))
                {
                    if (!seenSep)
                    {
                        if (intDigits < maxIntDigits)
                        {
                            sb.Append(ch);
                            intDigits++;
                        }
                    }
                    else if (fracDigits < 2)
                    {
                        sb.Append(ch);
                        fracDigits++;
                    }
                }
                else if (ch == '.' || ch == ',')
                {
                    if (!seenSep)
                    {
                        sb.Append('.');
                        seenSep = true;
                    }
                }
                else if ((ch == ' ' || ch == '\u00A0') && !seenSep && sb.Length > 0 && sb[sb.Length - 1] != ' ')
                {
                    sb.Append(' ');
                }
            }
            return sb.ToString();
        }

        public static int MontantCentimesDigitCount(string input)
        {
            if (string.IsNullOrEmpty(input)) return 0;
            StringBuilder cleanedSb = new StringBuilder(input.Length);
            for (int i = 0; i < input.Length; i++)
            {
                if (!char.IsWhiteSpace(input[i]))
                    cleanedSb.Append(input[i]);
            }
            string cleaned = cleanedSb.ToString();
            if (cleaned.Length == 0) return 0;

            int sepPos = cleaned.IndexOfAny(new[] { '.', ',' });
            string intPart = sepPos >= 0 ? cleaned.Substring(0, sepPos) : cleaned;
            string fracPart = sepPos >= 0 ? cleaned.Substring(sepPos + 1) : string.Empty;

            int intDigits = 0;
            for (int i = 0; i < intPart.Length; i++)
                if (IsAsciiDigit(intPart[i])) intDigits++;

            int fracDigits = 0;
            for (int i = 0; i < fracPart.Length; i++)
                if (IsAsciiDigit(fracPart[i])) fracDigits++;

            if (intDigits == 0 && fracDigits == 0) return 0;
            return Math.Max(1, intDigits) + 2;
        }

        public static bool TryParseMontantToCentimes(string input, string fieldLabel, out ulong total, out string error)
        {
            total = 0;
            error = null;

            StringBuilder cleanedSb = new StringBuilder();
            if (input != null)
            {
                for (int i = 0; i < input.Length; i++)
                {
                    if (!char.IsWhiteSpace(input[i]))
                        cleanedSb.Append(input[i]);
                }
            }
            string cleaned = cleanedSb.ToString();
            if (cleaned.Length == 0)
            {
                error = string.Format("Erreur {0} : veuillez saisir un montant.", fieldLabel);
                return false;
            }

            int sepCount = 0;
            int sepPos = -1;
            for (int i = 0; i < cleaned.Length; i++)
            {
                if (cleaned[i] == '.' || cleaned[i] == ',')
                {
                    sepCount++;
                    if (sepPos < 0) sepPos = i;
                }
            }
            if (sepCount > 1)
            {
                error = string.Format("Erreur {0} : un seul séparateur décimal autorisé (actuellement '{1}').", fieldLabel, input);
                return false;
            }

            string intPart = sepPos >= 0 ? cleaned.Substring(0, sepPos) : cleaned;
            string fracPart = sepPos >= 0 ? cleaned.Substring(sepPos + 1) : string.Empty;

            if (!IsAllAsciiDigits(intPart) || !IsAllAsciiDigits(fracPart))
            {
                error = string.Format("Erreur {0} : utilisez uniquement des chiffres et un point décimal (ex: 11 352.25).", fieldLabel);
                return false;
            }

            if (intPart.Length == 0 && fracPart.Length == 0)
            {
                error = string.Format("Erreur {0} : veuillez saisir un montant.", fieldLabel);
                return false;
            }

            if (fracPart.Length > 2)
            {
                error = string.Format("Erreur {0} : maximum 2 chiffres après la virgule (actuellement '{1}').", fieldLabel, input);
                return false;
            }

            int maxIntDigits = MontantLen - 2;
            string intTrimmed = intPart.TrimStart('0');
            if (intTrimmed.Length > maxIntDigits)
            {
                error = string.Format("Erreur {0} : maximum {1} chiffres en centimes ({2} chiffres avant la virgule).", fieldLabel, MontantLen, maxIntDigits);
                return false;
            }

            ulong dinars = 0;
            if (intPart.Length > 0)
            {
                if (!ulong.TryParse(intPart, NumberStyles.None, CultureInfo.InvariantCulture, out dinars))
                {
                    error = string.Format("Erreur {0} : montant trop grand (maximum {1} chiffres).", fieldLabel, MontantLen);
                    return false;
                }
            }

            ulong cents = 0;
            if (fracPart.Length == 1)
                cents = ulong.Parse(fracPart, CultureInfo.InvariantCulture) * 10UL;
            else if (fracPart.Length == 2)
                cents = ulong.Parse(fracPart, CultureInfo.InvariantCulture);

            if (dinars > 99999999999UL)
            {
                error = string.Format("Erreur {0} : dépasse la limite de {1} chiffres en centimes.", fieldLabel, MontantLen);
                return false;
            }

            total = dinars * 100UL + cents;
            if (total > 9999999999999UL)
            {
                error = string.Format("Erreur {0} : dépasse la limite de {1} chiffres en centimes.", fieldLabel, MontantLen);
                return false;
            }

            return true;
        }

        public static string NormalizeNameAscii(string input)
        {
            if (string.IsNullOrEmpty(input)) return string.Empty;
            string trimmed = input.Trim();
            StringBuilder sb = new StringBuilder(trimmed.Length);
            bool prevSpace = true;

            for (int i = 0; i < trimmed.Length; i++)
            {
                char ch = trimmed[i];
                char mapped;
                switch (ch)
                {
                    case 'à': case 'á': case 'â': case 'ã': case 'ä': case 'å':
                    case 'À': case 'Á': case 'Â': case 'Ã': case 'Ä': case 'Å':
                        mapped = 'A'; break;
                    case 'ç': case 'Ç':
                        mapped = 'C'; break;
                    case 'è': case 'é': case 'ê': case 'ë':
                    case 'È': case 'É': case 'Ê': case 'Ë':
                        mapped = 'E'; break;
                    case 'ì': case 'í': case 'î': case 'ï':
                    case 'Ì': case 'Í': case 'Î': case 'Ï':
                        mapped = 'I'; break;
                    case 'ñ': case 'Ñ':
                        mapped = 'N'; break;
                    case 'ò': case 'ó': case 'ô': case 'õ': case 'ö':
                    case 'Ò': case 'Ó': case 'Ô': case 'Õ': case 'Ö':
                        mapped = 'O'; break;
                    case 'ù': case 'ú': case 'û': case 'ü':
                    case 'Ù': case 'Ú': case 'Û': case 'Ü':
                        mapped = 'U'; break;
                    case 'ý': case 'ÿ': case 'Ý': case 'Ÿ':
                        mapped = 'Y'; break;
                    case '-': case '\'': case '.': case '/':
                        mapped = ' '; break;
                    default:
                        if (IsAsciiAlphanumeric(ch))
                            mapped = char.ToUpperInvariant(ch);
                        else if (char.IsWhiteSpace(ch))
                            mapped = ' ';
                        else
                            continue;
                        break;
                }

                if (mapped == ' ')
                {
                    if (!prevSpace)
                    {
                        sb.Append(' ');
                        prevSpace = true;
                    }
                }
                else
                {
                    sb.Append(mapped);
                    prevSpace = false;
                }
            }

            return sb.ToString().Trim();
        }

        public static string ValidateEditorFields(
            string rip,
            string montant1,
            string montant2,
            string nss,
            string nom,
            string statut)
        {
            string ripT = (rip ?? string.Empty).Trim();
            if (ripT.Length != RipLen || !IsAllAsciiDigits(ripT))
            {
                return string.Format("Erreur CCP/RIP : le numéro doit contenir exactement {0} chiffres (actuellement {1}).", RipLen, ripT.Length);
            }

            ulong tmp;
            string err;
            if (!TryParseMontantToCentimes(montant1, "Net à payer", out tmp, out err))
                return err;
            if (!TryParseMontantToCentimes(montant2, "Prime rend.", out tmp, out err))
                return err;

            string nssT = (nss ?? string.Empty).Trim();
            if (nssT.Length != NssLen || !IsAllAsciiDigits(nssT))
            {
                return string.Format("Erreur NSS/CNAS : le numéro doit contenir exactement {0} chiffres (actuellement {1}).", NssLen, nssT.Length);
            }

            string statutT = (statut ?? string.Empty).Trim();
            if (statutT != "P" && statutT != "D" && statutT != "I" && statutT != "p" && statutT != "d" && statutT != "i")
            {
                return string.Format("Erreur Statut : attendu P, D ou I (actuellement '{0}').", statutT);
            }

            string nomT = (nom ?? string.Empty).Trim();
            if (nomT.Length == 0)
            {
                return "Erreur Nom & Prénom : le champ ne peut pas être vide.";
            }
            if (nomT.Length > NomLen)
            {
                return string.Format("Erreur Nom & Prénom : maximum {0} caractères (actuellement {1}).", NomLen, nomT.Length);
            }

            return null;
        }

        private static string PadOrTrimDigits(string input, int width)
        {
            string trimmed = (input ?? string.Empty).Trim();
            if (IsAllAsciiDigits(trimmed) && trimmed.Length <= width)
            {
                return trimmed.PadLeft(width, '0');
            }
            if (trimmed.Length >= width)
                return trimmed.Substring(0, width);
            return trimmed.PadRight(width, ' ');
        }

        public static string BuildFixedLine(
            string rip,
            string montant1,
            string montant2,
            string nss,
            string nom,
            string statut)
        {
            string ripClean = PadOrTrimDigits(rip, RipLen);
            string m1Clean = PadOrTrimDigits(montant1, MontantLen);
            string m2Clean = PadOrTrimDigits(montant2, MontantLen);
            string nssClean = PadOrTrimDigits(nss, NssLen);

            string nomSafe = nom ?? string.Empty;
            string nomPadded = nomSafe.Length >= NomLen
                ? nomSafe.Substring(0, NomLen)
                : nomSafe.PadRight(NomLen, ' ');

            string stTrim = (statut ?? string.Empty).Trim();
            char stChar = stTrim.Length > 0 ? char.ToUpperInvariant(stTrim[0]) : 'P';

            return "*" + ripClean + m1Clean + m2Clean + nssClean + nomPadded + stChar;
        }

        public static string AutoFixLine(ParsedLine line, bool fixRipKey, bool fixNssKey, bool normalizeNames)
        {
            string rip = (line.Rip ?? string.Empty).Trim();
            if (fixRipKey && rip.Length == RipLen && rip.StartsWith("00799999", StringComparison.Ordinal) && IsAllAsciiDigits(rip))
            {
                ulong ccp;
                if (ulong.TryParse(rip.Substring(8, 10), NumberStyles.None, CultureInfo.InvariantCulture, out ccp))
                {
                    ulong expected = ComputeAlgeriePosteRipKey(ccp);
                    rip = rip.Substring(0, 18) + expected.ToString("00", CultureInfo.InvariantCulture);
                }
            }

            string nss = (line.Nss ?? string.Empty).Trim();
            if (fixNssKey && nss.Length == NssLen && IsAllAsciiDigits(nss) && nss != "000000000000")
            {
                string expected = ComputeCnasNssKey(nss.Substring(0, 10));
                if (expected != null)
                {
                    nss = nss.Substring(0, 10) + expected;
                }
            }

            string nom = normalizeNames
                ? NormalizeNameAscii(line.NomRaw)
                : (line.NomRaw ?? string.Empty).TrimEnd();

            string stTrim = (line.Statut ?? string.Empty).Trim();
            string statut = stTrim.Length == 0 ? "P" : stTrim.ToUpperInvariant();

            return BuildFixedLine(rip, line.Montant1Raw, line.Montant2Raw, nss, nom, statut);
        }

        public static string FixRawLineLength(string raw)
        {
            string cleaned = (raw ?? string.Empty).Replace("\r", string.Empty).Replace("\n", string.Empty);
            string trimmedEnd = cleaned.TrimEnd(' ');
            if (trimmedEnd.Length == ExpectedLineLen)
                return trimmedEnd;

            ParsedLine line = ParseSingleLine(1, cleaned);
            return AutoFixLine(line, false, false, false);
        }

        private static ParsedLine ParseSingleLine(int lineNumber, string raw)
        {
            string cleanRaw = (raw ?? string.Empty).TrimEnd('\r', '\n');
            int charLen = cleanRaw.Length;

            string prefix = Slice(cleanRaw, PrefixStart, PrefixEnd);
            string rip = Slice(cleanRaw, RipStart, RipEnd);
            string montant1Raw = Slice(cleanRaw, M1Start, M1End);
            string montant2Raw = Slice(cleanRaw, M2Start, M2End);
            string nss = Slice(cleanRaw, NssStart, NssEnd);
            string nomRaw = Slice(cleanRaw, NomStart, NomEnd);
            string statut = Slice(cleanRaw, StatutStart, StatutEnd);

            List<Issue> issues = new List<Issue>();

            // 1. Longueur de ligne
            if (charLen == 0)
            {
                issues.Add(new Issue(Severity.Error, "Ligne", "Ligne vide"));
            }
            else if (charLen != ExpectedLineLen)
            {
                int trailingSpaces = 0;
                for (int i = cleanRaw.Length - 1; i >= 0 && cleanRaw[i] == ' '; i--)
                    trailingSpaces++;

                string msg = (charLen > ExpectedLineLen && trailingSpaces > 0)
                    ? string.Format("Longueur incorrecte : {0} caractères (attendu : {1}) — {2} espace(s) vide(s) en trop en fin de ligne", charLen, ExpectedLineLen, trailingSpaces)
                    : string.Format("Longueur incorrecte : {0} caractères (attendu : {1})", charLen, ExpectedLineLen);

                issues.Add(new Issue(Severity.Error, "Longueur", msg));
            }

            // 2. Préfixe '*'
            if (prefix != "*")
            {
                issues.Add(new Issue(Severity.Error, "Préfixe", string.Format("Doit commencer par '*' (trouvé : '{0}')", prefix)));
            }

            // 3. RIP (20 chiffres + clé Algérie Poste)
            if (rip.Length != RipLen || !IsAllAsciiDigits(rip))
            {
                issues.Add(new Issue(Severity.Error, "RIP", string.Format("RIP invalide (doit contenir exactement {0} chiffres) : '{1}'", RipLen, rip)));
            }
            else if (rip.StartsWith("00799999", StringComparison.Ordinal))
            {
                ulong ccp, key;
                if (ulong.TryParse(rip.Substring(8, 10), NumberStyles.None, CultureInfo.InvariantCulture, out ccp) &&
                    ulong.TryParse(rip.Substring(18, 2), NumberStyles.None, CultureInfo.InvariantCulture, out key))
                {
                    if (ccp == 0)
                    {
                        issues.Add(new Issue(Severity.Error, "RIP", "Numéro de compte CCP nul (0000000000)"));
                    }
                    else
                    {
                        ulong expectedKey = ComputeAlgeriePosteRipKey(ccp);
                        if (key != expectedKey)
                        {
                            issues.Add(new Issue(Severity.Error, "RIP", string.Format("Clé RIP Algérie Poste invalide : trouvé {0:00}, attendu {1:00}", key, expectedKey)));
                        }
                    }
                }
            }
            else
            {
                issues.Add(new Issue(Severity.Warning, "RIP", string.Format("Préfixe hors Algérie Poste ({0}) : vérifiez qu'il s'agit bien d'un RIB bancaire", rip.Substring(0, 8))));
            }

            // 4. Net à payer (Montant 1)
            ulong? montant1Centimes = null;
            if (montant1Raw.Length == MontantLen && IsAllAsciiDigits(montant1Raw))
            {
                ulong val;
                if (ulong.TryParse(montant1Raw, NumberStyles.None, CultureInfo.InvariantCulture, out val))
                {
                    if (val == 0)
                    {
                        issues.Add(new Issue(Severity.Warning, "Net à payer", "Net à payer égal à 0,00 DA"));
                    }
                    montant1Centimes = val;
                }
                else
                {
                    issues.Add(new Issue(Severity.Error, "Net à payer", "Net à payer hors limite numérique"));
                }
            }
            else
            {
                issues.Add(new Issue(Severity.Error, "Net à payer", string.Format("Net à payer invalide ({0} chiffres requis) : '{1}'", MontantLen, montant1Raw)));
            }

            // 5. Prime de rendement (Montant 2)
            ulong? montant2Centimes = null;
            if (montant2Raw.Length == MontantLen && IsAllAsciiDigits(montant2Raw))
            {
                ulong val;
                if (ulong.TryParse(montant2Raw, NumberStyles.None, CultureInfo.InvariantCulture, out val))
                {
                    montant2Centimes = val;
                }
                else
                {
                    issues.Add(new Issue(Severity.Error, "Prime rend.", "Prime de rendement hors limite numérique"));
                }
            }
            else
            {
                issues.Add(new Issue(Severity.Error, "Prime rend.", string.Format("Prime de rendement invalide ({0} chiffres requis) : '{1}'", MontantLen, montant2Raw)));
            }

            // 6. NSS / CNAS (12 chiffres + clé CNAS)
            if (nss.Length != NssLen || !IsAllAsciiDigits(nss))
            {
                issues.Add(new Issue(Severity.Error, "NSS", string.Format("NSS/CNAS invalide (doit contenir strictement {0} chiffres) : '{1}'", NssLen, nss)));
            }
            else if (nss == "000000000000")
            {
                issues.Add(new Issue(Severity.Error, "NSS", "NSS/CNAS nul (000000000000)"));
            }
            else
            {
                string corps = nss.Substring(0, 10);
                string cleDonnee = nss.Substring(10, 2);
                string cleAttendue = ComputeCnasNssKey(corps);
                if (cleAttendue == null)
                {
                    issues.Add(new Issue(Severity.Error, "NSS", "NSS/CNAS invalide : somme pondérée supérieure à 99"));
                }
                else if (cleDonnee != cleAttendue)
                {
                    issues.Add(new Issue(Severity.Error, "NSS", string.Format("Clé NSS/CNAS invalide : trouvé {0}, attendu {1}", cleDonnee, cleAttendue)));
                }
            }

            // 7. Nom & Prénom (27 caractères)
            string nomTrimmed = nomRaw.Trim();
            if (nomTrimmed.Length == 0)
            {
                issues.Add(new Issue(Severity.Error, "Nom", "Nom et prénom vides"));
            }
            else
            {
                if (nomRaw.StartsWith(" ", StringComparison.Ordinal))
                    issues.Add(new Issue(Severity.Warning, "Nom", "Espace(s) en début de nom"));
                if (nomTrimmed.Contains("  "))
                    issues.Add(new Issue(Severity.Warning, "Nom", "Espaces multiples dans le nom"));

                bool hasLower = false;
                for (int i = 0; i < nomTrimmed.Length; i++)
                {
                    if (char.IsLower(nomTrimmed[i]))
                    {
                        hasLower = true;
                        break;
                    }
                }
                if (hasLower)
                    issues.Add(new Issue(Severity.Warning, "Nom", "Contient des minuscules (normalisation MAJUSCULES recommandée)"));

                if (!IsAsciiString(nomTrimmed))
                {
                    issues.Add(new Issue(Severity.Error, "Nom", "Contient des accents ou caractères non-ASCII"));
                }
                else
                {
                    bool hasSpecial = false;
                    for (int i = 0; i < nomTrimmed.Length; i++)
                    {
                        char c = nomTrimmed[i];
                        if (!(IsAsciiAlphanumeric(c) || c == ' ' || c == '-' || c == '\''))
                        {
                            hasSpecial = true;
                            break;
                        }
                    }
                    if (hasSpecial)
                        issues.Add(new Issue(Severity.Warning, "Nom", "Contient des caractères spéciaux inhabituels"));
                }
            }

            // 8. Code Statut (pos 87 : P, D ou I)
            if (statut.Length == 0)
            {
                issues.Add(new Issue(Severity.Error, "Statut", "Code statut manquant en position 87 (attendu : P, D ou I)"));
            }
            else if (statut == "P" || statut == "D" || statut == "I")
            {
                // Valide
            }
            else if (statut == "p" || statut == "d" || statut == "i")
            {
                issues.Add(new Issue(Severity.Warning, "Statut", string.Format("Code statut en minuscule : '{0}' (attendu en majuscule : P, D ou I)", statut)));
            }
            else
            {
                issues.Add(new Issue(Severity.Error, "Statut", string.Format("Code statut invalide : '{0}' (attendu : P = Permanent, D = Déterminé, I = Indéterminé)", statut)));
            }

            return new ParsedLine
            {
                LineNumber = lineNumber,
                Raw = cleanRaw,
                CharLen = charLen,
                Rip = rip,
                Montant1Raw = montant1Raw,
                Montant2Raw = montant2Raw,
                Montant1Centimes = montant1Centimes,
                Montant2Centimes = montant2Centimes,
                Nss = nss,
                NomRaw = nomRaw,
                Statut = statut,
                Issues = issues,
                Severity = Severity.Ok
            };
        }

        private static string BuildSearchHaystack(ParsedLine line)
        {
            StringBuilder sb = new StringBuilder(128);
            sb.Append(line.NomRaw.ToLowerInvariant()).Append('\0');
            sb.Append(line.Rip).Append('\0');
            sb.Append(line.Nss).Append('\0');
            sb.Append(line.Montant1Raw).Append('\0');
            sb.Append(line.Montant2Raw).Append('\0');
            sb.Append(line.LineNumber.ToString(CultureInfo.InvariantCulture));
            for (int i = 0; i < line.Issues.Count; i++)
            {
                sb.Append('\0');
                sb.Append(line.Issues[i].Field.ToLowerInvariant());
                sb.Append(' ');
                sb.Append(line.Issues[i].Message.ToLowerInvariant());
            }
            return sb.ToString();
        }

        public static ValidationResult ParseAndValidate(IList<string> rawLines)
        {
            int count = rawLines != null ? rawLines.Count : 0;
            List<ParsedLine> parsedLines = new List<ParsedLine>(count);
            Dictionary<string, List<int>> ripOccurrences = new Dictionary<string, List<int>>(StringComparer.Ordinal);
            Dictionary<string, List<int>> nssOccurrences = new Dictionary<string, List<int>>(StringComparer.Ordinal);

            for (int i = 0; i < count; i++)
            {
                int lineNumber = i + 1;
                ParsedLine line = ParseSingleLine(lineNumber, rawLines[i]);

                if (line.Rip.Length == RipLen && IsAllAsciiDigits(line.Rip))
                {
                    List<int> list;
                    if (!ripOccurrences.TryGetValue(line.Rip, out list))
                    {
                        list = new List<int>();
                        ripOccurrences[line.Rip] = list;
                    }
                    list.Add(lineNumber);
                }

                if (line.Nss.Length == NssLen && IsAllAsciiDigits(line.Nss) && line.Nss != "000000000000")
                {
                    List<int> list;
                    if (!nssOccurrences.TryGetValue(line.Nss, out list))
                    {
                        list = new List<int>();
                        nssOccurrences[line.Nss] = list;
                    }
                    list.Add(lineNumber);
                }

                parsedLines.Add(line);
            }

            // 9. Contrôles globaux : doublons RIP et NSS
            int duplicateRipCount = 0;
            foreach (KeyValuePair<string, List<int>> kv in ripOccurrences)
            {
                if (kv.Value.Count > 1)
                {
                    duplicateRipCount++;
                    string listStr = FormatLineList(kv.Value);
                    for (int i = 0; i < kv.Value.Count; i++)
                    {
                        int ln = kv.Value[i];
                        parsedLines[ln - 1].Issues.Add(new Issue(
                            Severity.Error,
                            "Doublon RIP",
                            string.Format("RIP {0} en doublon sur les lignes : {1}", kv.Key, listStr)));
                    }
                }
            }

            int duplicateNssCount = 0;
            foreach (KeyValuePair<string, List<int>> kv in nssOccurrences)
            {
                if (kv.Value.Count > 1)
                {
                    duplicateNssCount++;
                    string listStr = FormatLineList(kv.Value);
                    for (int i = 0; i < kv.Value.Count; i++)
                    {
                        int ln = kv.Value[i];
                        parsedLines[ln - 1].Issues.Add(new Issue(
                            Severity.Error,
                            "Doublon NSS",
                            string.Format("NSS {0} en doublon sur les lignes : {1}", kv.Key, listStr)));
                    }
                }
            }

            int okCount = 0;
            int warningCount = 0;
            int errorCount = 0;
            ulong totalM1 = 0;
            ulong totalM2 = 0;

            for (int i = 0; i < parsedLines.Count; i++)
            {
                ParsedLine item = parsedLines[i];
                Severity sev = Severity.Ok;
                for (int j = 0; j < item.Issues.Count; j++)
                {
                    if (item.Issues[j].Severity == Severity.Error)
                    {
                        sev = Severity.Error;
                        break;
                    }
                    if (item.Issues[j].Severity == Severity.Warning)
                    {
                        sev = Severity.Warning;
                    }
                }
                item.Severity = sev;
                item.SearchHaystack = BuildSearchHaystack(item);

                if (sev == Severity.Ok) okCount++;
                else if (sev == Severity.Warning) warningCount++;
                else errorCount++;

                if (item.Montant1Centimes.HasValue)
                    totalM1 = SaturatingAdd(totalM1, item.Montant1Centimes.Value);
                if (item.Montant2Centimes.HasValue)
                    totalM2 = SaturatingAdd(totalM2, item.Montant2Centimes.Value);
            }

            return new ValidationResult
            {
                Lines = parsedLines,
                Summary = new ValidationSummary
                {
                    TotalLines = parsedLines.Count,
                    OkCount = okCount,
                    WarningCount = warningCount,
                    ErrorCount = errorCount,
                    TotalMontant1Centimes = totalM1,
                    TotalMontant2Centimes = totalM2,
                    DuplicateRipCount = duplicateRipCount,
                    DuplicateNssCount = duplicateNssCount
                }
            };
        }

        private static string FormatLineList(List<int> lines)
        {
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < lines.Count; i++)
            {
                if (i > 0) sb.Append(", ");
                sb.Append('L').Append(lines[i].ToString(CultureInfo.InvariantCulture));
            }
            return sb.ToString();
        }

        private static ulong SaturatingAdd(ulong a, ulong b)
        {
            if (ulong.MaxValue - a < b) return ulong.MaxValue;
            return a + b;
        }

        public static string CsvEscapeField(string value)
        {
            if (string.IsNullOrEmpty(value)) return string.Empty;
            if (value.IndexOfAny(new[] { ';', '"', '\r', '\n' }) >= 0)
            {
                return "\"" + value.Replace("\"", "\"\"") + "\"";
            }
            return value;
        }

        public static string GenerateAnomaliesCsv(ValidationResult result)
        {
            StringBuilder sb = new StringBuilder();
            sb.Append("\uFEFFLigne;Severite;RIP;NSS;Nom;Champ;Message\r\n");
            if (result == null) return sb.ToString();

            for (int i = 0; i < result.Lines.Count; i++)
            {
                ParsedLine line = result.Lines[i];
                for (int j = 0; j < line.Issues.Count; j++)
                {
                    Issue issue = line.Issues[j];
                    string sev = issue.Severity == Severity.Error
                        ? "ERREUR"
                        : (issue.Severity == Severity.Warning ? "AVERTISSEMENT" : "OK");

                    sb.Append(line.LineNumber.ToString(CultureInfo.InvariantCulture)).Append(';')
                      .Append(sev).Append(';')
                      .Append(CsvEscapeField(line.Rip)).Append(';')
                      .Append(CsvEscapeField(line.Nss)).Append(';')
                      .Append(CsvEscapeField(line.NomRaw.Trim())).Append(';')
                      .Append(CsvEscapeField(issue.Field)).Append(';')
                      .Append(CsvEscapeField(issue.Message)).Append("\r\n");
                }
            }
            return sb.ToString();
        }
    }
}
