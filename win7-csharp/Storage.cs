using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Text;
using System.Web.Script.Serialization;

namespace AppControleWin7
{
    public class HistoryEntry
    {
        public string timestamp { get; set; }
        public string file_path { get; set; }
        public string file_name { get; set; }
        public int total_lines { get; set; }
        public int error_count { get; set; }
        public int warning_count { get; set; }
        public string total_m1 { get; set; }
        public string total_m2 { get; set; }
    }

    public class AppSettings
    {
        public bool dark_mode { get; set; }
    }

    public static class Storage
    {
        public const int MaxBackups = 20;
        public const int MaxHistory = 100;

        private static readonly char[] Windows1252C1 = new[]
        {
            '\u20AC', '\uFFFD', '\u201A', '\u0192', '\u201E', '\u2026', '\u2020', '\u2021',
            '\u02C6', '\u2030', '\u0160', '\u2039', '\u0152', '\uFFFD', '\u017D', '\uFFFD',
            '\uFFFD', '\u2018', '\u2019', '\u201C', '\u201D', '\u2022', '\u2013', '\u2014',
            '\u02DC', '\u2122', '\u0161', '\u203A', '\u0153', '\uFFFD', '\u017E', '\u0178'
        };

        public static string DecodeWindows1252(byte[] bytes)
        {
            StringBuilder sb = new StringBuilder(bytes.Length);
            for (int i = 0; i < bytes.Length; i++)
            {
                byte b = bytes[i];
                if (b >= 0x80 && b <= 0x9F)
                    sb.Append(Windows1252C1[b - 0x80]);
                else
                    sb.Append((char)b);
            }
            return sb.ToString();
        }

        public static string AppDataDir()
        {
            string localAppData = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string dir = string.IsNullOrEmpty(localAppData)
                ? Path.Combine(AppDomain.CurrentDomain.BaseDirectory, ".app_controle_data")
                : Path.Combine(localAppData, "AppControle", "AppControle", "data");
            Directory.CreateDirectory(dir);
            return dir;
        }

        public static string BackupsDir()
        {
            string dir = Path.Combine(AppDataDir(), "backups");
            Directory.CreateDirectory(dir);
            return dir;
        }

        private static string HistoryFilePath()
        {
            return Path.Combine(AppDataDir(), "history.json");
        }

        private static string SettingsFilePath()
        {
            return Path.Combine(AppDataDir(), "settings.json");
        }

        private static void AtomicWrite(string path, byte[] data)
        {
            string parent = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(parent))
                Directory.CreateDirectory(parent);
            else
                parent = ".";

            string fileName = Path.GetFileName(path);
            int pid = Process.GetCurrentProcess().Id;
            long ticks = DateTime.UtcNow.Ticks;
            string tmpPath = Path.Combine(parent, string.Format(".{0}.{1}.{2}.tmp", fileName, pid, ticks));

            try
            {
                using (FileStream fs = new FileStream(tmpPath, FileMode.Create, FileAccess.Write, FileShare.None))
                {
                    fs.Write(data, 0, data.Length);
                    fs.Flush(true);
                }

                if (File.Exists(path))
                {
                    File.Replace(tmpPath, path, null, true);
                }
                else
                {
                    File.Move(tmpPath, path);
                }
            }
            catch
            {
                try { if (File.Exists(tmpPath)) File.Delete(tmpPath); } catch { }
                throw;
            }
        }

        public static List<string> ReadTextLines(string path)
        {
            byte[] bytes = File.ReadAllBytes(path);
            string content;

            if (bytes.Length >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE)
            {
                content = Encoding.Unicode.GetString(bytes, 2, bytes.Length - 2);
            }
            else if (bytes.Length >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF)
            {
                content = Encoding.BigEndianUnicode.GetString(bytes, 2, bytes.Length - 2);
            }
            else
            {
                try
                {
                    UTF8Encoding strictUtf8 = new UTF8Encoding(false, true);
                    content = strictUtf8.GetString(bytes);
                }
                catch (DecoderFallbackException)
                {
                    content = DecodeWindows1252(bytes);
                }
            }

            if (content.Length > 0 && content[0] == '\uFEFF')
                content = content.Substring(1);

            string[] parts = content.Split('\n');
            List<string> lines = new List<string>(parts.Length);
            for (int i = 0; i < parts.Length; i++)
            {
                lines.Add(parts[i].TrimEnd('\r'));
            }

            if (lines.Count > 0 && lines[lines.Count - 1].Length == 0)
            {
                lines.RemoveAt(lines.Count - 1);
            }

            return lines;
        }

        public static void WriteTextLines(string path, IList<string> lines)
        {
            StringBuilder sb = new StringBuilder();
            for (int i = 0; i < lines.Count; i++)
            {
                if (i > 0) sb.Append("\r\n");
                sb.Append(lines[i]);
            }
            if (lines.Count > 0)
                sb.Append("\r\n");

            byte[] data = new UTF8Encoding(false).GetBytes(sb.ToString());
            AtomicWrite(path, data);
        }

        public static string CreateBackup(string originalPath)
        {
            string fileName = Path.GetFileName(originalPath);
            if (string.IsNullOrEmpty(fileName)) fileName = "fichier.txt";
            string stamp = DateTime.Now.ToString("yyyyMMdd_HHmmss", CultureInfo.InvariantCulture);
            string backupPath = Path.Combine(BackupsDir(), string.Format("{0}.{1}.bak", fileName, stamp));
            File.Copy(originalPath, backupPath, true);
            try { PruneBackups(MaxBackups); } catch { }
            return backupPath;
        }

        public static int PruneBackups(int keep)
        {
            string dir = BackupsDir();
            if (!Directory.Exists(dir)) return 0;
            FileInfo[] files = new DirectoryInfo(dir).GetFiles("*.bak");
            if (files.Length <= keep) return 0;

            Array.Sort(files, delegate(FileInfo a, FileInfo b)
            {
                int cmp = b.LastWriteTimeUtc.CompareTo(a.LastWriteTimeUtc);
                return cmp != 0 ? cmp : string.Compare(b.Name, a.Name, StringComparison.OrdinalIgnoreCase);
            });

            int removed = 0;
            for (int i = keep; i < files.Length; i++)
            {
                try
                {
                    files[i].Delete();
                    removed++;
                }
                catch { }
            }
            return removed;
        }

        public static AppSettings LoadSettings()
        {
            try
            {
                string path = SettingsFilePath();
                if (!File.Exists(path)) return new AppSettings();
                string json = File.ReadAllText(path, Encoding.UTF8);
                JavaScriptSerializer ser = new JavaScriptSerializer();
                AppSettings s = ser.Deserialize<AppSettings>(json);
                return s ?? new AppSettings();
            }
            catch
            {
                return new AppSettings();
            }
        }

        public static void SaveSettings(AppSettings settings)
        {
            string path = SettingsFilePath();
            JavaScriptSerializer ser = new JavaScriptSerializer();
            string json = ser.Serialize(settings ?? new AppSettings());
            AtomicWrite(path, new UTF8Encoding(false).GetBytes(json));
        }

        public static List<HistoryEntry> LoadHistory()
        {
            try
            {
                string path = HistoryFilePath();
                if (!File.Exists(path)) return new List<HistoryEntry>();
                string json = File.ReadAllText(path, Encoding.UTF8);
                JavaScriptSerializer ser = new JavaScriptSerializer();
                List<HistoryEntry> list = ser.Deserialize<List<HistoryEntry>>(json);
                return list ?? new List<HistoryEntry>();
            }
            catch
            {
                return new List<HistoryEntry>();
            }
        }

        public static void SaveHistory(List<HistoryEntry> entries)
        {
            string path = HistoryFilePath();
            JavaScriptSerializer ser = new JavaScriptSerializer();
            string json = ser.Serialize(entries ?? new List<HistoryEntry>());
            AtomicWrite(path, new UTF8Encoding(false).GetBytes(json));
        }

        public static List<HistoryEntry> RecordHistory(string path, ValidationSummary summary)
        {
            List<HistoryEntry> entries = LoadHistory();
            string fileName = Path.GetFileName(path);
            if (string.IsNullOrEmpty(fileName)) fileName = "Sans nom";

            entries.RemoveAll(delegate(HistoryEntry e)
            {
                return string.Equals(e.file_path, path, StringComparison.OrdinalIgnoreCase);
            });

            entries.Insert(0, new HistoryEntry
            {
                timestamp = DateTime.Now.ToString("dd/MM/yyyy HH:mm:ss", CultureInfo.InvariantCulture),
                file_path = path,
                file_name = fileName,
                total_lines = summary.TotalLines,
                error_count = summary.ErrorCount,
                warning_count = summary.WarningCount,
                total_m1 = Validator.FormatCentimes(summary.TotalMontant1Centimes) + " DA",
                total_m2 = Validator.FormatCentimes(summary.TotalMontant2Centimes) + " DA"
            });

            if (entries.Count > MaxHistory)
                entries.RemoveRange(MaxHistory, entries.Count - MaxHistory);

            SaveHistory(entries);
            return entries;
        }

        public static List<HistoryEntry> ClearHistory()
        {
            List<HistoryEntry> empty = new List<HistoryEntry>();
            SaveHistory(empty);
            return empty;
        }
    }
}
