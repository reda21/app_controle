using System;
using System.Collections.Generic;
using System.IO;
using System.IO.Compression;
using System.Text;
using AppControleWin7;

internal static class ParityTests
{
    private static int passed = 0;

    private static void Assert(bool cond, string msg)
    {
        if (!cond) throw new Exception("ASSERTION FAILED: " + msg);
        passed++;
    }

    private static int Main(string[] args)
    {
        // 1. Algérie Poste RIP key
        Assert(Validator.ComputeAlgeriePosteRipKey(19717923UL) == 44UL, "RIP key 19717923");
        Assert(Validator.ComputeAlgeriePosteRipKey(18580698UL) == 35UL, "RIP key 18580698");
        Assert(Validator.ComputeAlgeriePosteRipKey(17569930UL) == 22UL, "RIP key 17569930");
        Assert(Validator.ComputeAlgeriePosteRipKey(16287752UL) == 21UL, "RIP key 16287752");
        Assert(Validator.ComputeAlgeriePosteRipKey(16455132UL) == 50UL, "RIP key 16455132");

        // 2. CNAS NSS key
        Assert(Validator.ComputeCnasNssKey("9517280048") == "39", "CNAS key 9517280048");
        Assert(Validator.ComputeCnasNssKey("9433640008") == "44", "CNAS key 9433640008");
        Assert(Validator.ComputeCnasNssKey("9400140151") == "59", "CNAS key 9400140151");
        Assert(Validator.ComputeCnasNssKey("9312230014") == "61", "CNAS key 9312230014");
        Assert(Validator.ComputeCnasNssKey("9318180012") == "54", "CNAS key 9318180012");
        Assert(Validator.ComputeCnasNssKey("9999999999") == null, "CNAS sum > 99 -> null");

        // 3. Montants parsing, formatting & sanitizing
        ulong c; string err;
        Assert(Validator.TryParseMontantToCentimes("11 352.25", "Net", out c, out err) && c == 1135225UL, "parse 11 352.25");
        Assert(Validator.TryParseMontantToCentimes("11352,5", "Net", out c, out err) && c == 1135250UL, "parse 11352,5");
        Assert(Validator.TryParseMontantToCentimes("11352", "Net", out c, out err) && c == 1135200UL, "parse 11352");
        Assert(!Validator.TryParseMontantToCentimes("1.2.3", "Net", out c, out err), "reject 1.2.3");
        Assert(!Validator.TryParseMontantToCentimes("12.345", "Net", out c, out err), "reject 12.345");
        Assert(Validator.SanitizeMontantInput("12a3,4567") == "123.45", "sanitize 12a3,4567");
        Assert(Validator.FormatCentimes(8754448UL) == "87 544,48", "format 87 544,48");
        Assert(Validator.FormatCentimesDot(1135225UL) == "11 352.25", "format dot 11 352.25");

        // 4. Normalize name ASCII
        Assert(Validator.NormalizeNameAscii("  Élodie-Anne  O'Brien ") == "ELODIE ANNE O BRIEN", "normalize Élodie");
        Assert(Validator.NormalizeNameAscii("François  Müller") == "FRANCOIS MULLER", "normalize François");

        // 5. Auto-fix & trailing spaces
        string bad = "*0079999900197179239900000087544480000003768645951728004899Souadek Sarrà              P";
        ValidationResult resBad = Validator.ParseAndValidate(new List<string> { bad });
        Assert(resBad.Summary.ErrorCount == 1, "bad line has error");
        string fixedLine = Validator.AutoFixLine(resBad.Lines[0], true, true, true);
        Assert(fixedLine.Length == 87, "fixed line len 87");
        ValidationResult resFixed = Validator.ParseAndValidate(new List<string> { fixedLine });
        Assert(resFixed.Summary.OkCount == 1 && resFixed.Summary.ErrorCount == 0, "fixed line is valid");

        string valid = "*0079999900197179234400000087544480000003768645951728004839SOUADEK SARRA              P";
        Assert(Validator.FixRawLineLength(valid + "   ") == valid, "strip trailing spaces to 87");

        // 6. Duplicates RIP & NSS
        ValidationResult dupRes = Validator.ParseAndValidate(new List<string> { valid, valid });
        Assert(dupRes.Summary.DuplicateRipCount == 1 && dupRes.Summary.DuplicateNssCount == 1 && dupRes.Summary.ErrorCount == 2, "duplicate detection");

        // 7. Real sample file exemple_controle.txt
        string samplePath = args.Length > 0 ? args[0] : "exemple_controle.txt";
        List<string> sampleLines = Storage.ReadTextLines(samplePath);
        Assert(sampleLines.Count == 28, "exemple_controle.txt has 28 lines");
        ValidationResult sampleRes = Validator.ParseAndValidate(sampleLines);
        Assert(sampleRes.Summary.TotalLines == 28, "sample total 28");
        Assert(sampleRes.Summary.ErrorCount == 0, "sample 0 errors");
        Assert(sampleRes.Summary.WarningCount == 3, "sample 3 lowercase warnings (Sabiha, Meryem, Ilyes Fares)");

        // 8. Export Excel (.xlsx)
        string tmpXlsx = Path.Combine(Path.GetTempPath(), "app_controle_win7_test.xlsx");
        Exporter.ExportExcel(tmpXlsx, sampleRes, new ExportOptions());
        Assert(File.Exists(tmpXlsx), "xlsx exists");
        using (ZipArchive zip = ZipFile.OpenRead(tmpXlsx))
        {
            Assert(zip.GetEntry("xl/worksheets/sheet1.xml") != null, "xlsx has sheet1.xml");
            using (StreamReader sr = new StreamReader(zip.GetEntry("xl/worksheets/sheet1.xml").Open(), Encoding.UTF8))
            {
                string xml = sr.ReadToEnd();
                Assert(xml.Contains("وزارة المالية"), "xlsx has Arabic header");
                Assert(xml.Contains("SUM(E10:E37)"), "xlsx has SUM formula");
            }
        }
        File.Delete(tmpXlsx);

        // 9. Export PDF (.pdf)
        string tmpPdf = Path.Combine(Path.GetTempPath(), "app_controle_win7_test.pdf");
        Exporter.ExportPdf(tmpPdf, sampleRes, new ExportOptions());
        Assert(File.Exists(tmpPdf), "pdf exists");
        byte[] pdfBytes = File.ReadAllBytes(tmpPdf);
        string pdfHead = Encoding.ASCII.GetString(pdfBytes, 0, Math.Min(16, pdfBytes.Length));
        string pdfTail = Encoding.ASCII.GetString(pdfBytes, Math.Max(0, pdfBytes.Length - 16), Math.Min(16, pdfBytes.Length));
        Assert(pdfHead.StartsWith("%PDF-1.4"), "pdf header valid");
        Assert(pdfTail.Contains("%%EOF"), "pdf EOF valid");
        Assert(pdfBytes.Length > 20000, "pdf non-empty multi-page content");
        File.Delete(tmpPdf);

        // 10. CSV anomalies
        string csv = Validator.GenerateAnomaliesCsv(sampleRes);
        Assert(csv.StartsWith("\uFEFFLigne;Severite;"), "csv BOM and header");

        Console.WriteLine("ALL TESTS PASSED (" + passed + " assertions)!");
        return 0;
    }
}
