using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Printing;
using System.Drawing.Text;
using System.Globalization;
using System.IO;
using System.IO.Compression;
using System.Security;
using System.Text;

namespace AppControleWin7
{
    public class ExportOptions
    {
        public string Titre { get; set; }
        public string DirectionRegionale { get; set; }
        public string PosteComptable { get; set; }
        public string Ordonnateur { get; set; }
        public bool IncludeTotals { get; set; }
        public bool IncludeObservations { get; set; }

        public ExportOptions()
        {
            Titre = "Liste Globale";
            DirectionRegionale = string.Empty;
            PosteComptable = string.Empty;
            Ordonnateur = string.Empty;
            IncludeTotals = true;
            IncludeObservations = false;
        }
    }

    public static class Exporter
    {
        private const int FirstPageRows = 19;
        private const int NextPageRows = 24;

        private static string ObservationForLine(ParsedLine line, bool includeObs)
        {
            if (!includeObs || line.Issues == null || line.Issues.Count == 0)
                return string.Empty;

            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < line.Issues.Count; i++)
            {
                if (i > 0) sb.Append(" | ");
                sb.Append(line.Issues[i].Field).Append(": ").Append(line.Issues[i].Message);
            }
            return sb.ToString();
        }

        private static List<List<ParsedLine>> Paginate(ValidationResult result, ExportOptions opts)
        {
            List<ParsedLine> lines = result != null && result.Lines != null
                ? result.Lines
                : new List<ParsedLine>();

            List<List<ParsedLine>> pages = new List<List<ParsedLine>>();
            if (lines.Count == 0)
            {
                pages.Add(new List<ParsedLine>());
                return pages;
            }

            int firstEnd = Math.Min(lines.Count, FirstPageRows);
            pages.Add(lines.GetRange(0, firstEnd));

            int start = firstEnd;
            while (start < lines.Count)
            {
                int end = Math.Min(start + NextPageRows, lines.Count);
                pages.Add(lines.GetRange(start, end - start));
                start = end;
            }

            // Réserver 1 ligne pour le TOTAL sur la dernière page afin d'éviter le débordement
            if (opts.IncludeTotals && pages.Count > 0)
            {
                int lastCapacity = pages.Count == 1 ? FirstPageRows : NextPageRows;
                List<ParsedLine> lastPage = pages[pages.Count - 1];
                if (lastPage.Count == lastCapacity && lastPage.Count > 1)
                {
                    ParsedLine overflow = lastPage[lastPage.Count - 1];
                    lastPage.RemoveAt(lastPage.Count - 1);
                    pages.Add(new List<ParsedLine> { overflow });
                }
            }

            return pages;
        }

        #region Export Excel (.xlsx) natif OpenXML (0 dépendance externe)

        public static void ExportExcel(string outputXlsx, ValidationResult result, ExportOptions opts)
        {
            if (opts == null) opts = new ExportOptions();
            List<ParsedLine> lines = result != null && result.Lines != null
                ? result.Lines
                : new List<ParsedLine>();

            string parent = Path.GetDirectoryName(outputXlsx);
            if (!string.IsNullOrEmpty(parent))
                Directory.CreateDirectory(parent);

            if (File.Exists(outputXlsx))
                File.Delete(outputXlsx);

            using (FileStream fs = new FileStream(outputXlsx, FileMode.Create, FileAccess.ReadWrite, FileShare.None))
            using (ZipArchive zip = new ZipArchive(fs, ZipArchiveMode.Create, false, Encoding.UTF8))
            {
                WriteZipEntry(zip, "[Content_Types].xml", BuildContentTypesXml());
                WriteZipEntry(zip, "_rels/.rels", BuildRootRelsXml());
                WriteZipEntry(zip, "xl/workbook.xml", BuildWorkbookXml());
                WriteZipEntry(zip, "xl/_rels/workbook.xml.rels", BuildWorkbookRelsXml());
                WriteZipEntry(zip, "xl/styles.xml", BuildStylesXml());
                WriteZipEntry(zip, "xl/worksheets/sheet1.xml", BuildSheetXml(lines, opts));
            }
        }

        private static void WriteZipEntry(ZipArchive zip, string entryName, string content)
        {
            ZipArchiveEntry entry = zip.CreateEntry(entryName, CompressionLevel.Optimal);
            using (Stream s = entry.Open())
            {
                byte[] data = new UTF8Encoding(false).GetBytes(content);
                s.Write(data, 0, data.Length);
            }
        }

        private static string XmlEsc(string s)
        {
            if (string.IsNullOrEmpty(s)) return string.Empty;
            // Filtrer les caractères de contrôle XML invalides
            StringBuilder clean = new StringBuilder(s.Length);
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '\t' || c == '\n' || c == '\r' || c >= 0x20)
                    clean.Append(c);
            }
            return SecurityElement.Escape(clean.ToString());
        }

        private static string BuildContentTypesXml()
        {
            return "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>" +
                   "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">" +
                   "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>" +
                   "<Default Extension=\"xml\" ContentType=\"application/xml\"/>" +
                   "<Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>" +
                   "<Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>" +
                   "<Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>" +
                   "</Types>";
        }

        private static string BuildRootRelsXml()
        {
            return "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>" +
                   "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">" +
                   "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>" +
                   "</Relationships>";
        }

        private static string BuildWorkbookXml()
        {
            return "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>" +
                   "<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">" +
                   "<sheets><sheet name=\"Liste Globale\" sheetId=\"1\" r:id=\"rId1\"/></sheets>" +
                   "<definedNames><definedName name=\"_xlnm.Print_Titles\" localSheetId=\"0\">'Liste Globale'!$9:$9</definedName></definedNames>" +
                   "</workbook>";
        }

        private static string BuildWorkbookRelsXml()
        {
            return "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>" +
                   "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">" +
                   "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>" +
                   "<Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>" +
                   "</Relationships>";
        }

        // Styles:
        // 0: default
        // 1: rep title (Arial 11 center)
        // 2: fr header (Times New Roman 11 left)
        // 3: ar header (Arial 11 center)
        // 4: doc title (Arial 13 bold italic center)
        // 5: table header (Arial 9.5 bold center + border)
        // 6: cell center (Arial 9.5 center + border)
        // 7: cell left (Arial 9.5 left + border)
        // 8: cell num (Arial 9.5 right + #,##0.00 + border)
        // 9: total label (Arial 9.5 bold right + fill + border)
        // 10: total num (Arial 9.5 bold right + #,##0.00 + fill + border)
        private static string BuildStylesXml()
        {
            return "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>" +
                   "<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">" +
                   "<numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\"/></numFmts>" +
                   "<fonts count=\"6\">" +
                   "<font><sz val=\"10\"/><name val=\"Arial\"/></font>" +
                   "<font><sz val=\"11\"/><name val=\"Arial\"/></font>" +
                   "<font><sz val=\"11\"/><name val=\"Times New Roman\"/></font>" +
                   "<font><b/><i/><sz val=\"13\"/><name val=\"Arial\"/></font>" +
                   "<font><b/><sz val=\"9.5\"/><name val=\"Arial\"/></font>" +
                   "<font><sz val=\"9.5\"/><name val=\"Arial\"/></font>" +
                   "</fonts>" +
                   "<fills count=\"3\">" +
                   "<fill><patternFill patternType=\"none\"/></fill>" +
                   "<fill><patternFill patternType=\"gray125\"/></fill>" +
                   "<fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFF3F4F6\"/><bgColor indexed=\"64\"/></patternFill></fill>" +
                   "</fills>" +
                   "<borders count=\"2\">" +
                   "<border><left/><right/><top/><bottom/><diagonal/></border>" +
                   "<border><left style=\"thin\"><color auto=\"1\"/></left><right style=\"thin\"><color auto=\"1\"/></right><top style=\"thin\"><color auto=\"1\"/></top><bottom style=\"thin\"><color auto=\"1\"/></bottom><diagonal/></border>" +
                   "</borders>" +
                   "<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>" +
                   "<cellXfs count=\"11\">" +
                   "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>" +
                   "<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"0\" fontId=\"2\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"0\" fontId=\"3\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"0\" fontId=\"5\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"center\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"0\" fontId=\"5\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"left\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"164\" fontId=\"5\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"right\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"0\" fontId=\"4\" fillId=\"2\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"right\" vertical=\"center\"/></xf>" +
                   "<xf numFmtId=\"164\" fontId=\"4\" fillId=\"2\" borderId=\"1\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\" applyAlignment=\"1\"><alignment horizontal=\"right\" vertical=\"center\"/></xf>" +
                   "</cellXfs>" +
                   "</styleSheet>";
        }

        private static string CellStr(string cellRef, int styleIdx, string value)
        {
            return string.Format("<c r=\"{0}\" s=\"{1}\" t=\"inlineStr\"><is><t>{2}</t></is></c>", cellRef, styleIdx, XmlEsc(value));
        }

        private static string CellNum(string cellRef, int styleIdx, string numInvariant)
        {
            return string.Format("<c r=\"{0}\" s=\"{1}\"><v>{2}</v></c>", cellRef, styleIdx, numInvariant);
        }

        private static string CellFormula(string cellRef, int styleIdx, string formula)
        {
            return string.Format("<c r=\"{0}\" s=\"{1}\"><f>{2}</f></c>", cellRef, styleIdx, XmlEsc(formula));
        }

        private static string BuildSheetXml(List<ParsedLine> lines, ExportOptions opts)
        {
            StringBuilder sb = new StringBuilder(lines.Count * 220 + 2048);
            sb.Append("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>");
            sb.Append("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">");
            sb.Append("<sheetPr><pageSetUpPr fitToPage=\"1\"/></sheetPr>");
            sb.Append("<cols>");
            double[] widths = new[] { 7.5, 16.5, 24.5, 30.5, 15.5, 15.5, 32.5 };
            for (int i = 0; i < widths.Length; i++)
            {
                sb.AppendFormat(CultureInfo.InvariantCulture, "<col min=\"{0}\" max=\"{0}\" width=\"{1:0.##}\" customWidth=\"1\"/>", i + 1, widths[i]);
            }
            sb.Append("</cols>");
            sb.Append("<sheetData>");

            string drt = string.IsNullOrWhiteSpace(opts.DirectionRegionale)
                ? "Direction Régionale du Trésor à ..................................."
                : "Direction Régionale du Trésor à " + opts.DirectionRegionale.Trim();
            string poste = string.IsNullOrWhiteSpace(opts.PosteComptable)
                ? "Poste Comptable : ........................................................"
                : "Poste Comptable : " + opts.PosteComptable.Trim();
            string ord = string.IsNullOrWhiteSpace(opts.Ordonnateur)
                ? "Ordonnateur : ................................................................"
                : "Ordonnateur : " + opts.Ordonnateur.Trim();
            string titre = string.IsNullOrWhiteSpace(opts.Titre) ? "Liste Globale" : opts.Titre.Trim();

            // Row 1: République
            sb.Append("<row r=\"1\" ht=\"20\" customHeight=\"1\">");
            sb.Append(CellStr("A1", 1, "REPUBLIQUE ALGERIENNE DEMOCRATIQUE ET POPULAIRE"));
            sb.Append("</row>");

            // Row 2-6: En-tête FR + AR
            sb.Append("<row r=\"2\">").Append(CellStr("A2", 2, "Ministère des Finances")).Append(CellStr("F2", 3, "وزارة المالية")).Append("</row>");
            sb.Append("<row r=\"3\">").Append(CellStr("A3", 2, "Direction Générale du Trésor et de la Comptabilité")).Append(CellStr("F3", 3, "المديرية العامة للخزينة و المحاسبة")).Append("</row>");
            sb.Append("<row r=\"4\">").Append(CellStr("A4", 2, drt)).Append(CellStr("F4", 3, "المديرية الجهوية للخزينة")).Append("</row>");
            sb.Append("<row r=\"5\">").Append(CellStr("A5", 2, poste)).Append("</row>");
            sb.Append("<row r=\"6\">").Append(CellStr("A6", 2, ord)).Append("</row>");

            // Row 7: Titre
            sb.Append("<row r=\"7\" ht=\"22\" customHeight=\"1\">").Append(CellStr("A7", 4, titre)).Append("</row>");

            // Row 9: En-tête tableau
            sb.Append("<row r=\"9\" ht=\"20\" customHeight=\"1\">");
            string[] headers = new[] { "Ligne", "N° SS", "N° Compte", "Nom et prénom", "Net", "Rendement", "Observation" };
            string[] cols = new[] { "A", "B", "C", "D", "E", "F", "G" };
            for (int c = 0; c < headers.Length; c++)
            {
                sb.Append(CellStr(cols[c] + "9", 5, headers[c]));
            }
            sb.Append("</row>");

            // Données à partir de la ligne 10
            int firstDataRow = 10;
            for (int i = 0; i < lines.Count; i++)
            {
                ParsedLine line = lines[i];
                int r = firstDataRow + i;
                string rStr = r.ToString(CultureInfo.InvariantCulture);

                sb.AppendFormat("<row r=\"{0}\" ht=\"18\" customHeight=\"1\">", rStr);
                sb.Append(CellNum("A" + rStr, 6, line.LineNumber.ToString(CultureInfo.InvariantCulture)));
                sb.Append(CellStr("B" + rStr, 6, line.Nss));
                sb.Append(CellStr("C" + rStr, 6, line.Rip));
                sb.Append(CellStr("D" + rStr, 7, line.NomRaw.Trim()));

                if (line.Montant1Centimes.HasValue)
                    sb.Append(CellNum("E" + rStr, 8, (line.Montant1Centimes.Value / 100.0).ToString("0.00", CultureInfo.InvariantCulture)));
                else
                    sb.Append(CellStr("E" + rStr, 7, line.Montant1Raw));

                if (line.Montant2Centimes.HasValue)
                    sb.Append(CellNum("F" + rStr, 8, (line.Montant2Centimes.Value / 100.0).ToString("0.00", CultureInfo.InvariantCulture)));
                else
                    sb.Append(CellStr("F" + rStr, 7, line.Montant2Raw));

                sb.Append(CellStr("G" + rStr, 7, ObservationForLine(line, opts.IncludeObservations)));
                sb.Append("</row>");
            }

            // Ligne TOTAL
            int totalRow = -1;
            if (opts.IncludeTotals && lines.Count > 0)
            {
                totalRow = firstDataRow + lines.Count;
                int lastDataRow = firstDataRow + lines.Count - 1;
                string trStr = totalRow.ToString(CultureInfo.InvariantCulture);
                sb.AppendFormat("<row r=\"{0}\" ht=\"20\" customHeight=\"1\">", trStr);
                sb.Append(CellStr("A" + trStr, 9, string.Format("TOTAL ({0} lignes)", lines.Count)));
                sb.Append(CellStr("B" + trStr, 9, string.Empty));
                sb.Append(CellStr("C" + trStr, 9, string.Empty));
                sb.Append(CellStr("D" + trStr, 9, string.Empty));
                sb.Append(CellFormula("E" + trStr, 10, string.Format("SUM(E{0}:E{1})", firstDataRow, lastDataRow)));
                sb.Append(CellFormula("F" + trStr, 10, string.Format("SUM(F{0}:F{1})", firstDataRow, lastDataRow)));
                sb.Append(CellStr("G" + trStr, 7, string.Empty));
                sb.Append("</row>");
            }

            sb.Append("</sheetData>");

            // Cellules fusionnées
            List<string> merges = new List<string> { "A1:G1", "F2:G2", "F3:G3", "F4:G4", "A7:G7" };
            if (totalRow > 0)
                merges.Add(string.Format("A{0}:D{0}", totalRow));

            sb.AppendFormat("<mergeCells count=\"{0}\">", merges.Count);
            for (int i = 0; i < merges.Count; i++)
                sb.AppendFormat("<mergeCell ref=\"{0}\"/>", merges[i]);
            sb.Append("</mergeCells>");

            sb.Append("<pageMargins left=\"0.35\" right=\"0.35\" top=\"0.4\" bottom=\"0.4\" header=\"0.2\" footer=\"0.2\"/>");
            sb.Append("<pageSetup paperSize=\"9\" orientation=\"landscape\" fitToWidth=\"1\" fitToHeight=\"0\"/>");
            sb.Append("<headerFooter><oddFooter>&amp;RPage &amp;P / &amp;N</oddFooter></headerFooter>");
            sb.Append("</worksheet>");
            return sb.ToString();
        }

        #endregion

        #region Rendu A4 Paysage GDI+ (Impression / Aperçu & PDF natif 100% compatible Windows 7)

        /// <summary>
        /// Crée un PrintDocument A4 Paysage prêt pour l'impression ou l'aperçu avant impression natif Windows 7.
        /// </summary>
        public static PrintDocument CreatePrintDocument(ValidationResult result, ExportOptions opts)
        {
            if (opts == null) opts = new ExportOptions();
            List<List<ParsedLine>> pages = Paginate(result, opts);
            int currentPageIdx = 0;

            PrintDocument doc = new PrintDocument();
            doc.DocumentName = string.IsNullOrWhiteSpace(opts.Titre) ? "Liste Globale" : opts.Titre.Trim();
            doc.DefaultPageSettings.Landscape = true;
            doc.DefaultPageSettings.Margins = new Margins(30, 30, 30, 30);

            foreach (PaperSize ps in doc.PrinterSettings.PaperSizes)
            {
                if (ps.Kind == PaperKind.A4)
                {
                    doc.DefaultPageSettings.PaperSize = ps;
                    break;
                }
            }

            doc.BeginPrint += delegate { currentPageIdx = 0; };
            doc.PrintPage += delegate(object sender, PrintPageEventArgs e)
            {
                RectangleF pageRect = new RectangleF(0, 0, e.PageBounds.Width, e.PageBounds.Height);
                DrawOfficialPage(e.Graphics, pageRect, pages[currentPageIdx], currentPageIdx + 1, pages.Count, result, opts);
                currentPageIdx++;
                e.HasMorePages = currentPageIdx < pages.Count;
            };

            return doc;
        }

        /// <summary>
        /// Exporte au format PDF A4 Paysage (bilingue FR + Arabe RTL).
        /// 100 % autonome sur Windows 7 : génère directement un PDF 1.4 valide haute résolution
        /// via le moteur GDI+ de Windows (qui gère nativement l'Arabe RTL), sans aucun logiciel tiers requis.
        /// </summary>
        public static void ExportPdf(string outputPdf, ValidationResult result, ExportOptions opts)
        {
            if (opts == null) opts = new ExportOptions();
            List<List<ParsedLine>> pages = Paginate(result, opts);

            // A4 Paysage : 297 x 210 mm = 841.89 x 595.28 pt
            // Rendu net à 180 DPI (~2105 x 1488 px) -> texte parfaitement lisible à l'impression et à l'écran
            const float dpi = 180f;
            int imgW = (int)Math.Round(297.0 / 25.4 * dpi);
            int imgH = (int)Math.Round(210.0 / 25.4 * dpi);

            List<byte[]> jpegPages = new List<byte[]>(pages.Count);
            ImageCodecInfo jpegCodec = GetJpegCodec();
            EncoderParameters encParams = new EncoderParameters(1);
            encParams.Param[0] = new EncoderParameter(System.Drawing.Imaging.Encoder.Quality, 90L);

            for (int p = 0; p < pages.Count; p++)
            {
                using (Bitmap bmp = new Bitmap(imgW, imgH, PixelFormat.Format24bppRgb))
                {
                    bmp.SetResolution(dpi, dpi);
                    using (Graphics g = Graphics.FromImage(bmp))
                    {
                        g.Clear(Color.White);
                        g.SmoothingMode = SmoothingMode.AntiAlias;
                        g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                        g.PageUnit = GraphicsUnit.Millimeter;

                        RectangleF pageMm = new RectangleF(0, 0, 297f, 210f);
                        DrawOfficialPageMm(g, pageMm, pages[p], p + 1, pages.Count, result, opts);
                    }

                    using (MemoryStream ms = new MemoryStream())
                    {
                        if (jpegCodec != null)
                            bmp.Save(ms, jpegCodec, encParams);
                        else
                            bmp.Save(ms, ImageFormat.Jpeg);
                        jpegPages.Add(ms.ToArray());
                    }
                }
            }

            WriteJpegPagesToPdf(outputPdf, jpegPages, imgW, imgH);
        }

        private static ImageCodecInfo GetJpegCodec()
        {
            ImageCodecInfo[] codecs = ImageCodecInfo.GetImageEncoders();
            for (int i = 0; i < codecs.Length; i++)
            {
                if (codecs[i].FormatID == ImageFormat.Jpeg.Guid)
                    return codecs[i];
            }
            return null;
        }

        private static void DrawOfficialPage(
            Graphics g,
            RectangleF boundsHundredthsInch,
            List<ParsedLine> chunk,
            int pageNum,
            int totalPages,
            ValidationResult result,
            ExportOptions opts)
        {
            GraphicsState state = g.Save();
            try
            {
                g.PageUnit = GraphicsUnit.Millimeter;
                float widthMm = boundsHundredthsInch.Width * 25.4f / 100f;
                float heightMm = boundsHundredthsInch.Height * 25.4f / 100f;
                if (widthMm < 100f) widthMm = 297f;
                if (heightMm < 100f) heightMm = 210f;
                DrawOfficialPageMm(g, new RectangleF(0, 0, widthMm, heightMm), chunk, pageNum, totalPages, result, opts);
            }
            finally
            {
                g.Restore(state);
            }
        }

        private static void DrawOfficialPageMm(
            Graphics g,
            RectangleF pageMm,
            List<ParsedLine> chunk,
            int pageNum,
            int totalPages,
            ValidationResult result,
            ExportOptions opts)
        {
            bool isFirst = pageNum == 1;
            bool isLast = pageNum == totalPages;

            float marginLeft = 10f;
            float marginRight = 10f;
            float marginTop = 9f;
            float contentW = pageMm.Width - marginLeft - marginRight;
            float y = marginTop;

            using (Font fRep = new Font("Arial", 11f, FontStyle.Regular, GraphicsUnit.Point))
            using (Font fFr = new Font("Times New Roman", 10.5f, FontStyle.Regular, GraphicsUnit.Point))
            using (Font fAr = new Font("Tahoma", 11f, FontStyle.Regular, GraphicsUnit.Point))
            using (Font fTitle = new Font("Arial", 13f, FontStyle.Bold | FontStyle.Italic, GraphicsUnit.Point))
            using (Font fTh = new Font("Arial", 8.8f, FontStyle.Bold, GraphicsUnit.Point))
            using (Font fCell = new Font("Arial", 8.5f, FontStyle.Regular, GraphicsUnit.Point))
            using (Font fObs = new Font("Arial", 7.4f, FontStyle.Regular, GraphicsUnit.Point))
            using (Font fTotal = new Font("Arial", 8.8f, FontStyle.Bold, GraphicsUnit.Point))
            using (Font fFooter = new Font("Arial", 8.8f, FontStyle.Regular, GraphicsUnit.Point))
            using (Pen borderPen = new Pen(Color.Black, 0.25f))
            using (Brush totalBg = new SolidBrush(Color.FromArgb(243, 244, 246)))
            using (StringFormat sfCenter = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center, Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap })
            using (StringFormat sfLeft = new StringFormat { Alignment = StringAlignment.Near, LineAlignment = StringAlignment.Center, Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap })
            using (StringFormat sfRight = new StringFormat { Alignment = StringAlignment.Far, LineAlignment = StringAlignment.Center, Trimming = StringTrimming.EllipsisCharacter, FormatFlags = StringFormatFlags.NoWrap })
            using (StringFormat sfAr = new StringFormat(StringFormatFlags.DirectionRightToLeft) { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Near })
            {
                if (isFirst)
                {
                    g.DrawString("REPUBLIQUE ALGERIENNE DEMOCRATIQUE ET POPULAIRE", fRep, Brushes.Black,
                        new RectangleF(marginLeft, y, contentW, 6f), sfCenter);
                    y += 7f;

                    string drt = string.IsNullOrWhiteSpace(opts.DirectionRegionale)
                        ? "Direction Régionale du Trésor à ..................................."
                        : "Direction Régionale du Trésor à " + opts.DirectionRegionale.Trim();
                    string poste = string.IsNullOrWhiteSpace(opts.PosteComptable)
                        ? "Poste Comptable : ........................................................"
                        : "Poste Comptable : " + opts.PosteComptable.Trim();
                    string ord = string.IsNullOrWhiteSpace(opts.Ordonnateur)
                        ? "Ordonnateur : ................................................................"
                        : "Ordonnateur : " + opts.Ordonnateur.Trim();

                    float headerTop = y;
                    float lh = 4.9f;
                    g.DrawString("Ministère des Finances", fFr, Brushes.Black, marginLeft, y); y += lh;
                    g.DrawString("Direction Générale du Trésor et de la Comptabilité", fFr, Brushes.Black, marginLeft, y); y += lh;
                    g.DrawString(drt, fFr, Brushes.Black, marginLeft, y); y += lh;
                    g.DrawString(poste, fFr, Brushes.Black, marginLeft, y); y += lh;
                    g.DrawString(ord, fFr, Brushes.Black, marginLeft, y); y += lh;

                    // Bloc Arabe RTL à droite
                    float arW = 78f;
                    float arX = marginLeft + contentW - arW;
                    g.DrawString("وزارة المالية", fAr, Brushes.Black, new RectangleF(arX, headerTop, arW, 6f), sfAr);
                    g.DrawString("المديرية العامة للخزينة و المحاسبة", fAr, Brushes.Black, new RectangleF(arX, headerTop + 6f, arW, 6f), sfAr);
                    g.DrawString("المديرية الجهوية للخزينة", fAr, Brushes.Black, new RectangleF(arX, headerTop + 12f, arW, 6f), sfAr);

                    y += 1.5f;
                    string titre = string.IsNullOrWhiteSpace(opts.Titre) ? "Liste Globale" : opts.Titre.Trim();
                    g.DrawString(titre, fTitle, Brushes.Black, new RectangleF(marginLeft, y, contentW, 7f), sfCenter);
                    y += 8.5f;
                }

                // Colonnes : 5%, 11.5%, 16.5%, 20.5%, 10.5%, 10.5%, 25.5%
                float[] pcts = new[] { 0.05f, 0.115f, 0.165f, 0.205f, 0.105f, 0.105f, 0.255f };
                float[] colW = new float[7];
                float[] colX = new float[7];
                float curX = marginLeft;
                for (int c = 0; c < 7; c++)
                {
                    colW[c] = contentW * pcts[c];
                    colX[c] = curX;
                    curX += colW[c];
                }

                float rowH = 6.7f;
                string[] headers = new[] { "Ligne", "N° SS", "N° Compte", "Nom et prénom", "Net", "Rendement", "Observation" };

                // En-tête du tableau
                for (int c = 0; c < 7; c++)
                {
                    RectangleF cell = new RectangleF(colX[c], y, colW[c], rowH);
                    g.DrawRectangle(borderPen, cell.X, cell.Y, cell.Width, cell.Height);
                    g.DrawString(headers[c], fTh, Brushes.Black, cell, sfCenter);
                }
                y += rowH;

                // Lignes de données
                for (int i = 0; i < chunk.Count; i++)
                {
                    ParsedLine line = chunk[i];
                    string net = line.Montant1Centimes.HasValue
                        ? Validator.FormatCentimes(line.Montant1Centimes.Value)
                        : line.Montant1Raw;
                    string rend = line.Montant2Centimes.HasValue
                        ? Validator.FormatCentimes(line.Montant2Centimes.Value)
                        : line.Montant2Raw;
                    string nom = line.NomRaw.Trim();
                    string obs = ObservationForLine(line, opts.IncludeObservations);

                    string[] vals = new[]
                    {
                        line.LineNumber.ToString(CultureInfo.InvariantCulture),
                        line.Nss,
                        line.Rip,
                        nom,
                        net,
                        rend,
                        obs
                    };

                    for (int c = 0; c < 7; c++)
                    {
                        RectangleF cell = new RectangleF(colX[c], y, colW[c], rowH);
                        g.DrawRectangle(borderPen, cell.X, cell.Y, cell.Width, cell.Height);
                        RectangleF pad = new RectangleF(cell.X + 1.2f, cell.Y, cell.Width - 2.4f, cell.Height);
                        StringFormat sf = (c <= 2) ? sfCenter : (c == 4 || c == 5 ? sfRight : sfLeft);
                        Font f = (c == 6) ? fObs : fCell;
                        g.DrawString(vals[c], f, Brushes.Black, pad, sf);
                    }
                    y += rowH;
                }

                // Ligne TOTAL
                if (isLast && opts.IncludeTotals && result != null)
                {
                    float mergeW = colW[0] + colW[1] + colW[2] + colW[3];
                    RectangleF cLbl = new RectangleF(colX[0], y, mergeW, rowH);
                    RectangleF cNet = new RectangleF(colX[4], y, colW[4], rowH);
                    RectangleF cRend = new RectangleF(colX[5], y, colW[5], rowH);
                    RectangleF cObs = new RectangleF(colX[6], y, colW[6], rowH);

                    g.FillRectangle(totalBg, colX[0], y, contentW, rowH);
                    g.DrawRectangle(borderPen, cLbl.X, cLbl.Y, cLbl.Width, cLbl.Height);
                    g.DrawRectangle(borderPen, cNet.X, cNet.Y, cNet.Width, cNet.Height);
                    g.DrawRectangle(borderPen, cRend.X, cRend.Y, cRend.Width, cRend.Height);
                    g.DrawRectangle(borderPen, cObs.X, cObs.Y, cObs.Width, cObs.Height);

                    g.DrawString(string.Format("TOTAL ({0} lignes)", result.Summary.TotalLines), fTotal, Brushes.Black,
                        new RectangleF(cLbl.X + 1.2f, cLbl.Y, cLbl.Width - 2.4f, cLbl.Height), sfRight);
                    g.DrawString(Validator.FormatCentimes(result.Summary.TotalMontant1Centimes), fTotal, Brushes.Black,
                        new RectangleF(cNet.X + 1.2f, cNet.Y, cNet.Width - 2.4f, cNet.Height), sfRight);
                    g.DrawString(Validator.FormatCentimes(result.Summary.TotalMontant2Centimes), fTotal, Brushes.Black,
                        new RectangleF(cRend.X + 1.2f, cRend.Y, cRend.Width - 2.4f, cRend.Height), sfRight);
                }

                // Pied de page : Page X / Y
                string footerText = string.Format("Page {0} / {1}", pageNum, totalPages);
                g.DrawString(footerText, fFooter, Brushes.Black,
                    new RectangleF(marginLeft, pageMm.Height - 11f, contentW - 12f, 6f), sfRight);
            }
        }

        /// <summary>
        /// Écrit un fichier PDF 1.4 valide (A4 Paysage : 841.89 x 595.28 pt) embarquant les pages JPEG.
        /// Zéro dépendance externe, 100 % compatible Windows 7 SP1.
        /// </summary>
        private static void WriteJpegPagesToPdf(string outputPdf, List<byte[]> jpegPages, int imgW, int imgH)
        {
            string parent = Path.GetDirectoryName(outputPdf);
            if (!string.IsNullOrEmpty(parent))
                Directory.CreateDirectory(parent);

            const string pageW = "841.89";
            const string pageH = "595.28";

            int pageCount = jpegPages.Count;
            // Objects:
            // 1: Catalog
            // 2: Pages
            // For each page i (0..pageCount-1):
            //   pageObj = 3 + i*3
            //   imgObj  = 4 + i*3
            //   cntObj  = 5 + i*3
            int totalObjects = 2 + pageCount * 3;
            long[] offsets = new long[totalObjects + 1];

            using (FileStream fs = new FileStream(outputPdf, FileMode.Create, FileAccess.Write, FileShare.None))
            {
                WriteAscii(fs, "%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

                // Obj 1: Catalog
                offsets[1] = fs.Position;
                WriteAscii(fs, "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

                // Obj 2: Pages
                offsets[2] = fs.Position;
                StringBuilder kids = new StringBuilder();
                for (int i = 0; i < pageCount; i++)
                {
                    if (i > 0) kids.Append(' ');
                    kids.Append(3 + i * 3).Append(" 0 R");
                }
                WriteAscii(fs, string.Format(CultureInfo.InvariantCulture,
                    "2 0 obj\n<< /Type /Pages /Kids [{0}] /Count {1} >>\nendobj\n", kids, pageCount));

                for (int i = 0; i < pageCount; i++)
                {
                    int pageObj = 3 + i * 3;
                    int imgObj = 4 + i * 3;
                    int cntObj = 5 + i * 3;
                    byte[] imgBytes = jpegPages[i];

                    // Page object
                    offsets[pageObj] = fs.Position;
                    WriteAscii(fs, string.Format(CultureInfo.InvariantCulture,
                        "{0} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {1} {2}] /Resources << /XObject << /Im0 {3} 0 R >> >> /Contents {4} 0 R >>\nendobj\n",
                        pageObj, pageW, pageH, imgObj, cntObj));

                    // Image XObject
                    offsets[imgObj] = fs.Position;
                    WriteAscii(fs, string.Format(CultureInfo.InvariantCulture,
                        "{0} 0 obj\n<< /Type /XObject /Subtype /Image /Width {1} /Height {2} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {3} >>\nstream\n",
                        imgObj, imgW, imgH, imgBytes.Length));
                    fs.Write(imgBytes, 0, imgBytes.Length);
                    WriteAscii(fs, "\nendstream\nendobj\n");

                    // Content stream
                    string content = string.Format(CultureInfo.InvariantCulture, "q\n{0} 0 0 {1} 0 0 cm\n/Im0 Do\nQ\n", pageW, pageH);
                    byte[] contentBytes = Encoding.ASCII.GetBytes(content);
                    offsets[cntObj] = fs.Position;
                    WriteAscii(fs, string.Format(CultureInfo.InvariantCulture,
                        "{0} 0 obj\n<< /Length {1} >>\nstream\n", cntObj, contentBytes.Length));
                    fs.Write(contentBytes, 0, contentBytes.Length);
                    WriteAscii(fs, "endstream\nendobj\n");
                }

                // Cross-reference table
                long xrefPos = fs.Position;
                WriteAscii(fs, string.Format(CultureInfo.InvariantCulture, "xref\n0 {0}\n", totalObjects + 1));
                WriteAscii(fs, "0000000000 65535 f \n");
                for (int i = 1; i <= totalObjects; i++)
                {
                    WriteAscii(fs, string.Format(CultureInfo.InvariantCulture, "{0:D10} 00000 n \n", offsets[i]));
                }

                WriteAscii(fs, string.Format(CultureInfo.InvariantCulture,
                    "trailer\n<< /Size {0} /Root 1 0 R >>\nstartxref\n{1}\n%%EOF\n",
                    totalObjects + 1, xrefPos));
            }
        }

        private static void WriteAscii(Stream s, string text)
        {
            byte[] bytes = Encoding.GetEncoding("ISO-8859-1").GetBytes(text);
            s.Write(bytes, 0, bytes.Length);
        }

        #endregion
    }
}
