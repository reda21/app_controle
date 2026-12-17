using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Printing;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using System.Threading;
using System.Windows.Forms;

namespace AppControleWin7
{
    public enum FilterMode
    {
        All,
        Anomalies,
        Errors,
        Warnings,
        Valid
    }

    public enum StatusFilter
    {
        All,
        P,
        D,
        I
    }

    public enum SortColumn
    {
        Line,
        Controle,
        Rip,
        Montant1,
        Montant2,
        Nss,
        Statut,
        Nom
    }

    internal class UndoSnapshot
    {
        public List<string> RawLines;
        public int? SelectedIndex;
        public HashSet<int> ModifiedIndices;
        public bool IsDirty;
    }

    public class MainForm : Form
    {
        private const int MaxUndoHistory = 50;

        // État métier
        private string currentPath;
        private List<string> rawLines = new List<string>();
        private ValidationResult validation = Validator.ParseAndValidate(new List<string>());
        private List<int> visibleIndices = new List<int>();
        private HashSet<int> modifiedIndices = new HashSet<int>();
        private int? selectedIndex;
        private bool isDirty;
        private bool backupCreatedForCurrent;
        private bool autoSaveEnabled;
        private bool darkMode;
        private bool isFullscreen;
        private FormBorderStyle savedBorderStyle;
        private FormWindowState savedWindowState;

        private string searchQuery = string.Empty;
        private FilterMode filterMode = FilterMode.All;
        private StatusFilter statusFilter = StatusFilter.All;
        private SortColumn sortColumn = SortColumn.Line;
        private bool sortAscending = true;

        private readonly List<UndoSnapshot> undoStack = new List<UndoSnapshot>();
        private readonly List<UndoSnapshot> redoStack = new List<UndoSnapshot>();
        private ExportOptions exportOptions = new ExportOptions();
        private List<HistoryEntry> historyEntries = new List<HistoryEntry>();

        private bool suppressEditorEvents;
        private bool suppressSelectionEvents;

        // Contrôles UI principaux
        private Panel pnlTopBar;
        private Label lblFileTitle;
        private Button btnOpen;
        private Button btnSave;
        private Button btnSaveAs;
        private Button btnUndo;
        private Button btnRedo;
        private CheckBox chkAutoSave;
        private Button btnFixNames;
        private Button btnFixRip;
        private Button btnAddLine;
        private Button btnExport;
        private Button btnTheme;

        private TabControl tabMain;
        private TabPage tabControle;
        private TabPage tabHistorique;

        // Barre KPI
        private Panel pnlKpi;
        private Label lblKpiTotalVal;
        private Label lblKpiOkVal;
        private Label lblKpiWarnVal;
        private Label lblKpiErrVal;
        private Label lblKpiM1Val;
        private Label lblKpiM2Val;

        // Barre recherche & filtres
        private Panel pnlFilters;
        private TextBox txtSearch;
        private ComboBox cboFilter;
        private ComboBox cboStatusFilter;
        private Label lblVisibleCount;

        // Table principale + éditeur
        private SplitContainer splitMain;
        private DataGridView dgvLines;

        // Panneau éditeur droite
        private Panel pnlEditor;
        private Label lblEditHeader;
        private Label lblCharBadge;
        private Label lblModifiedBadge;
        private ListBox lstIssues;
        private Label lblRipCount;
        private TextBox txtEditRip;
        private Label lblM1Count;
        private TextBox txtEditM1;
        private Label lblM2Count;
        private TextBox txtEditM2;
        private Label lblNssCount;
        private TextBox txtEditNss;
        private Label lblStatutCount;
        private TextBox txtEditStatut;
        private Label lblNomCount;
        private TextBox txtEditNom;
        private Label lblFormError;
        private Button btnApplyFields;
        private Button btnAutoFixLine;
        private Button btnDeleteLine;

        private Label lblRawCount;
        private TextBox txtEditRaw;
        private Button btnFixRawLen;
        private Button btnApplyRaw;

        // Onglet historique
        private DataGridView dgvHistory;
        private Button btnOpenHistory;
        private Button btnClearHistory;

        // Barre d'état
        private StatusStrip statusStrip;
        private ToolStripStatusLabel lblStatus;

        public MainForm(string initialFilePath)
        {
            AppSettings settings = Storage.LoadSettings();
            darkMode = settings.dark_mode;

            InitializeComponent();
            ApplyTheme();
            LoadHistoryIntoGrid();
            RefreshUi();

            if (!string.IsNullOrEmpty(initialFilePath) && File.Exists(initialFilePath))
            {
                LoadFileIntoApp(initialFilePath);
            }
        }

        private void InitializeComponent()
        {
            Text = "App Contrôle — Édition Windows 7 (.NET 4.5+)";
            MinimumSize = new Size(1060, 660);
            Size = new Size(1340, 820);
            StartPosition = FormStartPosition.CenterScreen;
            Font = new Font("Segoe UI", 9.2f);
            KeyPreview = true;
            AllowDrop = true;

            try
            {
                Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
            }
            catch { }

            KeyDown += MainForm_KeyDown;
            FormClosing += MainForm_FormClosing;
            DragEnter += MainForm_DragEnter;
            DragDrop += MainForm_DragDrop;

            // --- Barre supérieure ---
            pnlTopBar = new Panel
            {
                Dock = DockStyle.Top,
                Height = 82,
                Padding = new Padding(10, 6, 10, 6)
            };

            lblFileTitle = new Label
            {
                Text = "Aucun fichier ouvert — cliquez sur Ouvrir ou glissez un fichier .txt ici",
                Font = new Font("Segoe UI", 9.8f, FontStyle.Bold),
                Location = new Point(12, 6),
                Size = new Size(920, 22),
                AutoEllipsis = true
            };
            pnlTopBar.Controls.Add(lblFileTitle);

            FlowLayoutPanel flowTools = new FlowLayoutPanel
            {
                Location = new Point(10, 34),
                Size = new Size(1300, 40),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                WrapContents = false,
                AutoScroll = false
            };

            btnOpen = MakeTopBtn("Ouvrir", Color.FromArgb(37, 99, 235), 82);
            btnOpen.Click += delegate { OpenFileDialogAndLoad(); };

            btnSave = MakeTopBtn("Enregistrer", Color.FromArgb(22, 163, 74), 120);
            btnSave.Click += delegate { SaveCurrentFile(false); };

            btnSaveAs = MakeTopBtn("Enreg. sous", Color.FromArgb(71, 85, 105), 98);
            btnSaveAs.Click += delegate { SaveCurrentFile(true); };

            btnUndo = MakeTopBtn("Annuler", Color.FromArgb(100, 116, 139), 78);
            btnUndo.Click += delegate { PerformUndo(); };

            btnRedo = MakeTopBtn("Rétablir", Color.FromArgb(100, 116, 139), 78);
            btnRedo.Click += delegate { PerformRedo(); };

            chkAutoSave = new CheckBox
            {
                Text = "Auto-save",
                AutoSize = true,
                Margin = new Padding(8, 8, 8, 0),
                Checked = false
            };
            chkAutoSave.CheckedChanged += delegate { autoSaveEnabled = chkAutoSave.Checked; };

            btnFixNames = MakeTopBtn("MAJ noms", Color.FromArgb(14, 116, 144), 92);
            btnFixNames.Click += delegate
            {
                ApplyBatchFix(false, false, true, "ligne(s) normalisée(s)", "Tous les noms sont déjà normalisés.");
            };

            btnFixRip = MakeTopBtn("Corriger clés RIP", Color.FromArgb(180, 83, 9), 132);
            btnFixRip.Click += delegate
            {
                ApplyBatchFix(true, false, false, "clé(s) RIP corrigée(s)", "Aucune clé RIP Algérie Poste erronée à corriger.");
            };

            btnAddLine = MakeTopBtn("+ Ligne", Color.FromArgb(79, 70, 229), 78);
            btnAddLine.Click += delegate { AddNewLine(); };

            btnExport = MakeTopBtn("Exporter...", Color.FromArgb(190, 24, 93), 96);
            btnExport.Click += delegate { OpenExportModal(); };

            btnTheme = MakeTopBtn("Sombre", Color.FromArgb(51, 65, 85), 82);
            btnTheme.Click += delegate
            {
                darkMode = !darkMode;
                try { Storage.SaveSettings(new AppSettings { dark_mode = darkMode }); } catch { }
                ApplyTheme();
            };

            flowTools.Controls.AddRange(new Control[]
            {
                btnOpen, btnSave, btnSaveAs, btnUndo, btnRedo, chkAutoSave,
                btnFixNames, btnFixRip, btnAddLine, btnExport, btnTheme
            });
            pnlTopBar.Controls.Add(flowTools);

            // --- Onglets ---
            tabMain = new TabControl
            {
                Dock = DockStyle.Fill
            };
            tabControle = new TabPage("Contrôle & Correction");
            tabHistorique = new TabPage("Historique (100 derniers)");
            tabMain.TabPages.Add(tabControle);
            tabMain.TabPages.Add(tabHistorique);

            BuildControleTab();
            BuildHistoryTab();

            // --- Barre d'état ---
            statusStrip = new StatusStrip();
            lblStatus = new ToolStripStatusLabel("Prêt — Ouvrez un fichier .txt (87 caractères) pour lancer le contrôle.");
            statusStrip.Items.Add(lblStatus);

            Controls.Add(tabMain);
            Controls.Add(pnlTopBar);
            Controls.Add(statusStrip);
        }

        private static Button MakeTopBtn(string text, Color bg, int width)
        {
            Button b = new Button
            {
                Text = text,
                Width = width,
                Height = 32,
                FlatStyle = FlatStyle.Flat,
                BackColor = bg,
                ForeColor = Color.White,
                Font = new Font("Segoe UI", 8.8f, FontStyle.Bold),
                Margin = new Padding(0, 2, 6, 2),
                Cursor = Cursors.Hand
            };
            b.FlatAppearance.BorderSize = 0;
            return b;
        }

        private void BuildControleTab()
        {
            // Barre KPI
            pnlKpi = new Panel
            {
                Dock = DockStyle.Top,
                Height = 66,
                Padding = new Padding(8, 6, 8, 6)
            };

            TableLayoutPanel tlpKpi = new TableLayoutPanel
            {
                Dock = DockStyle.Fill,
                ColumnCount = 6,
                RowCount = 1
            };
            tlpKpi.RowStyles.Add(new RowStyle(SizeType.Percent, 100f));
            for (int i = 0; i < 6; i++)
                tlpKpi.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, i < 4 ? 13.5f : 23f));

            lblKpiTotalVal = AddKpiCard(tlpKpi, 0, "TOTAL LIGNES", Color.FromArgb(24, 32, 46));
            lblKpiOkVal = AddKpiCard(tlpKpi, 1, "VALIDES", Color.FromArgb(22, 163, 74));
            lblKpiWarnVal = AddKpiCard(tlpKpi, 2, "AVERTISSEMENTS", Color.FromArgb(217, 119, 6));
            lblKpiErrVal = AddKpiCard(tlpKpi, 3, "ERREURS", Color.FromArgb(220, 38, 38));
            lblKpiM1Val = AddKpiCard(tlpKpi, 4, "TOTAL NET À PAYER", Color.FromArgb(37, 99, 235));
            lblKpiM2Val = AddKpiCard(tlpKpi, 5, "TOTAL PRIME REND.", Color.FromArgb(14, 116, 144));
            pnlKpi.Controls.Add(tlpKpi);

            // Barre recherche & filtres
            pnlFilters = new Panel
            {
                Dock = DockStyle.Top,
                Height = 40,
                Padding = new Padding(10, 6, 10, 4)
            };

            Label lblSearch = new Label { Text = "Recherche :", Location = new Point(10, 10), AutoSize = true };
            txtSearch = new TextBox { Location = new Point(88, 7), Width = 280 };
            txtSearch.TextChanged += delegate
            {
                searchQuery = txtSearch.Text;
                RefreshUi();
            };

            Label lblFilt = new Label { Text = "Afficher :", Location = new Point(382, 10), AutoSize = true };
            cboFilter = new ComboBox
            {
                Location = new Point(445, 7),
                Width = 140,
                DropDownStyle = ComboBoxStyle.DropDownList
            };
            cboFilter.Items.AddRange(new object[] { "Toutes", "Anomalies", "Erreurs", "Avertissements", "Valides" });
            cboFilter.SelectedIndex = 0;
            cboFilter.SelectedIndexChanged += delegate
            {
                filterMode = (FilterMode)cboFilter.SelectedIndex;
                RefreshUi();
            };

            Label lblStat = new Label { Text = "Statut :", Location = new Point(600, 10), AutoSize = true };
            cboStatusFilter = new ComboBox
            {
                Location = new Point(650, 7),
                Width = 130,
                DropDownStyle = ComboBoxStyle.DropDownList
            };
            cboStatusFilter.Items.AddRange(new object[] { "Tous (P/D/I)", "P — Permanent", "D — Déterminé", "I — Indéterminé" });
            cboStatusFilter.SelectedIndex = 0;
            cboStatusFilter.SelectedIndexChanged += delegate
            {
                statusFilter = (StatusFilter)cboStatusFilter.SelectedIndex;
                RefreshUi();
            };

            lblVisibleCount = new Label
            {
                Text = "0 ligne(s) affichée(s)",
                Location = new Point(796, 10),
                AutoSize = true,
                Font = new Font("Segoe UI", 9f, FontStyle.Italic)
            };

            pnlFilters.Controls.AddRange(new Control[]
            {
                lblSearch, txtSearch, lblFilt, cboFilter, lblStat, cboStatusFilter, lblVisibleCount
            });

            // SplitContainer : DataGridView à gauche, Panneau d'édition directe à droite
            splitMain = new SplitContainer
            {
                Dock = DockStyle.Fill,
                FixedPanel = FixedPanel.Panel2,
                SplitterWidth = 6
            };

            dgvLines = new DataGridView
            {
                Dock = DockStyle.Fill,
                VirtualMode = true,
                ReadOnly = true,
                AllowUserToAddRows = false,
                AllowUserToDeleteRows = false,
                AllowUserToResizeRows = false,
                MultiSelect = false,
                SelectionMode = DataGridViewSelectionMode.FullRowSelect,
                RowHeadersVisible = false,
                AutoSizeColumnsMode = DataGridViewAutoSizeColumnsMode.None,
                BorderStyle = BorderStyle.None,
                CellBorderStyle = DataGridViewCellBorderStyle.SingleHorizontal,
                ColumnHeadersHeightSizeMode = DataGridViewColumnHeadersHeightSizeMode.DisableResizing,
                ColumnHeadersHeight = 30
            };
            dgvLines.RowTemplate.Height = 26;
            EnableDoubleBuffering(dgvLines);

            dgvLines.Columns.Add(MakeCol("colLine", "#", 58, DataGridViewContentAlignment.MiddleCenter));
            dgvLines.Columns.Add(MakeCol("colSev", "Contrôle", 74, DataGridViewContentAlignment.MiddleCenter));
            dgvLines.Columns.Add(MakeCol("colRip", "RIP / CCP (20)", 155, DataGridViewContentAlignment.MiddleCenter));
            dgvLines.Columns.Add(MakeCol("colM1", "Net à payer", 105, DataGridViewContentAlignment.MiddleRight));
            dgvLines.Columns.Add(MakeCol("colM2", "Prime rend.", 105, DataGridViewContentAlignment.MiddleRight));
            dgvLines.Columns.Add(MakeCol("colNss", "NSS / CNAS", 105, DataGridViewContentAlignment.MiddleCenter));
            dgvLines.Columns.Add(MakeCol("colStat", "St.", 38, DataGridViewContentAlignment.MiddleCenter));
            dgvLines.Columns.Add(MakeCol("colNom", "Nom & Prénom", 190, DataGridViewContentAlignment.MiddleLeft));
            DataGridViewTextBoxColumn colObs = MakeCol("colObs", "Diagnostic", 260, DataGridViewContentAlignment.MiddleLeft);
            colObs.AutoSizeMode = DataGridViewAutoSizeColumnMode.Fill;
            dgvLines.Columns.Add(colObs);

            dgvLines.CellValueNeeded += DgvLines_CellValueNeeded;
            dgvLines.CellFormatting += DgvLines_CellFormatting;
            dgvLines.SelectionChanged += DgvLines_SelectionChanged;
            dgvLines.ColumnHeaderMouseClick += DgvLines_ColumnHeaderMouseClick;

            splitMain.Panel1.Controls.Add(dgvLines);

            BuildEditorPanel();
            splitMain.Panel2.Controls.Add(pnlEditor);

            tabControle.Controls.Add(splitMain);
            tabControle.Controls.Add(pnlFilters);
            tabControle.Controls.Add(pnlKpi);

            Load += delegate
            {
                if (splitMain.Width > 460)
                    splitMain.SplitterDistance = splitMain.Width - 395;
            };
        }

        private static Label AddKpiCard(TableLayoutPanel tlp, int col, string title, Color accent)
        {
            Panel card = new Panel
            {
                Dock = DockStyle.Fill,
                Margin = new Padding(3, 0, 3, 0),
                BorderStyle = BorderStyle.FixedSingle,
                Tag = "kpi"
            };
            Panel stripe = new Panel
            {
                Dock = DockStyle.Left,
                Width = 4,
                BackColor = accent
            };
            Label lblT = new Label
            {
                Text = title,
                Location = new Point(11, 5),
                Size = new Size(220, 16),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                Font = new Font("Segoe UI", 7.4f, FontStyle.Bold),
                ForeColor = Color.FromArgb(100, 116, 139),
                UseMnemonic = false
            };
            Label lblV = new Label
            {
                Text = "0",
                Location = new Point(11, 23),
                Size = new Size(220, 24),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                Font = new Font("Segoe UI", 11.5f, FontStyle.Bold),
                ForeColor = accent,
                TextAlign = ContentAlignment.MiddleLeft,
                UseMnemonic = false,
                Tag = col == 0 ? "kpi_total_val" : "kpi_val"
            };
            card.Controls.Add(lblV);
            card.Controls.Add(lblT);
            card.Controls.Add(stripe);
            tlp.Controls.Add(card, col, 0);
            return lblV;
        }

        private static DataGridViewTextBoxColumn MakeCol(string name, string header, int width, DataGridViewContentAlignment align)
        {
            DataGridViewTextBoxColumn c = new DataGridViewTextBoxColumn
            {
                Name = name,
                HeaderText = header,
                Width = width,
                SortMode = DataGridViewColumnSortMode.Programmatic
            };
            c.DefaultCellStyle.Alignment = align;
            return c;
        }

        private void BuildEditorPanel()
        {
            pnlEditor = new Panel
            {
                Dock = DockStyle.Fill,
                AutoScroll = true,
                Padding = new Padding(12, 8, 12, 10)
            };

            int y = 10;
            lblEditHeader = new Label
            {
                Text = "Aucune ligne sélectionnée",
                Font = new Font("Segoe UI", 11f, FontStyle.Bold),
                Location = new Point(12, y),
                Size = new Size(165, 24),
                UseMnemonic = false
            };
            lblModifiedBadge = new Label
            {
                Text = "Modifiée",
                Font = new Font("Segoe UI", 8f, FontStyle.Bold),
                ForeColor = Color.White,
                BackColor = Color.FromArgb(37, 99, 235),
                TextAlign = ContentAlignment.MiddleCenter,
                Location = new Point(180, y + 2),
                Size = new Size(76, 20),
                Visible = false,
                Tag = "badge"
            };
            lblCharBadge = new Label
            {
                Text = "0 / 87 car.",
                Font = new Font("Segoe UI", 8.5f, FontStyle.Bold),
                ForeColor = Color.FromArgb(21, 128, 61),
                BackColor = Color.FromArgb(220, 252, 231),
                TextAlign = ContentAlignment.MiddleCenter,
                Location = new Point(268, y),
                Size = new Size(104, 24),
                Visible = false,
                Tag = "badge"
            };
            pnlEditor.Controls.Add(lblEditHeader);
            pnlEditor.Controls.Add(lblModifiedBadge);
            pnlEditor.Controls.Add(lblCharBadge);
            y += 30;

            // Bannière / liste des messages de validation et d'erreur juste sous Ligne #N (comme la version Rust)
            lstIssues = new ListBox
            {
                Location = new Point(12, y),
                Size = new Size(360, 72),
                DrawMode = DrawMode.OwnerDrawVariable,
                BorderStyle = BorderStyle.FixedSingle,
                IntegralHeight = false
            };
            lstIssues.MeasureItem += LstIssues_MeasureItem;
            lstIssues.DrawItem += LstIssues_DrawItem;
            pnlEditor.Controls.Add(lstIssues);
            y += 80;

            // RIP / CCP (pleine largeur)
            txtEditRip = AddEditorFieldAt("RIP / CCP (20 chiffres)", "0 / 20", 12, y, 360, out lblRipCount, true);
            txtEditRip.TextChanged += delegate
            {
                if (suppressEditorEvents) return;
                UpdateFieldCounter(lblRipCount, txtEditRip.Text.Length, Validator.RipLen, true);
                lblFormError.Text = string.Empty;
            };
            y += 48;

            // Net à payer | Prime rend. (côte à côte)
            txtEditM1 = AddEditorFieldAt("Net à payer", "0 / 13", 12, y, 174, out lblM1Count, true);
            txtEditM1.TextChanged += delegate
            {
                if (suppressEditorEvents) return;
                SanitizeMontantBox(txtEditM1, lblM1Count);
            };
            txtEditM2 = AddEditorFieldAt("Prime rend.", "0 / 13", 198, y, 174, out lblM2Count, true);
            txtEditM2.TextChanged += delegate
            {
                if (suppressEditorEvents) return;
                SanitizeMontantBox(txtEditM2, lblM2Count);
            };
            y += 48;

            // NSS / CNAS | Statut (côte à côte)
            txtEditNss = AddEditorFieldAt("NSS / CNAS", "0 / 12", 12, y, 232, out lblNssCount, true);
            txtEditNss.TextChanged += delegate
            {
                if (suppressEditorEvents) return;
                UpdateFieldCounter(lblNssCount, txtEditNss.Text.Length, Validator.NssLen, true);
                lblFormError.Text = string.Empty;
            };
            txtEditStatut = AddEditorFieldAt("Statut (P/D/I)", "0 / 1", 256, y, 116, out lblStatutCount, true);
            txtEditStatut.TextChanged += delegate
            {
                if (suppressEditorEvents) return;
                UpdateFieldCounter(lblStatutCount, txtEditStatut.Text.Length, 1, true);
                lblFormError.Text = string.Empty;
            };
            y += 48;

            // Nom & Prénom (pleine largeur)
            txtEditNom = AddEditorFieldAt("Nom & Prénom", "0 / 27", 12, y, 360, out lblNomCount, false);
            txtEditNom.TextChanged += delegate
            {
                if (suppressEditorEvents) return;
                UpdateFieldCounter(lblNomCount, txtEditNom.Text.Length, Validator.NomLen, false);
                lblFormError.Text = string.Empty;
            };
            y += 48;

            lblFormError = new Label
            {
                Text = string.Empty,
                ForeColor = Color.FromArgb(220, 38, 38),
                Font = new Font("Segoe UI", 8.4f, FontStyle.Bold),
                Location = new Point(12, y),
                Size = new Size(360, 28),
                UseMnemonic = false
            };
            pnlEditor.Controls.Add(lblFormError);
            y += 28;

            btnApplyFields = MakeTopBtn("Appliquer les champs", Color.FromArgb(37, 99, 235), 146);
            btnApplyFields.Location = new Point(12, y);
            btnApplyFields.Click += delegate { ApplyFieldsEdit(); };

            btnAutoFixLine = MakeTopBtn("Correction auto", Color.FromArgb(22, 163, 74), 116);
            btnAutoFixLine.Location = new Point(164, y);
            btnAutoFixLine.Click += delegate { AutoFixSelectedLine(); };

            btnDeleteLine = MakeTopBtn("Supprimer", Color.FromArgb(220, 38, 38), 86);
            btnDeleteLine.Location = new Point(286, y);
            btnDeleteLine.Click += delegate { DeleteSelectedLine(); };

            pnlEditor.Controls.AddRange(new Control[] { btnApplyFields, btnAutoFixLine, btnDeleteLine });
            y += 42;

            // Section ligne brute (87 car.)
            Label lblRawTitle = new Label
            {
                Text = "Ligne brute (.txt) — édition directe",
                Font = new Font("Segoe UI", 8.8f, FontStyle.Bold),
                Location = new Point(12, y),
                Size = new Size(265, 18),
                UseMnemonic = false
            };
            lblRawCount = new Label
            {
                Text = "0 / 87",
                Font = new Font("Segoe UI", 8.5f, FontStyle.Bold),
                Location = new Point(282, y),
                Size = new Size(90, 18),
                TextAlign = ContentAlignment.MiddleRight
            };
            pnlEditor.Controls.Add(lblRawTitle);
            pnlEditor.Controls.Add(lblRawCount);
            y += 20;

            txtEditRaw = new TextBox
            {
                Location = new Point(12, y),
                Size = new Size(360, 48),
                Multiline = true,
                WordWrap = true,
                Font = new Font("Consolas", 9f)
            };
            txtEditRaw.TextChanged += delegate
            {
                if (suppressEditorEvents) return;
                int len = txtEditRaw.Text.Replace("\r", string.Empty).Replace("\n", string.Empty).Length;
                UpdateFieldCounter(lblRawCount, len, Validator.ExpectedLineLen, true);
            };
            pnlEditor.Controls.Add(txtEditRaw);
            y += 54;

            btnFixRawLen = MakeTopBtn("Recaler 87 car.", Color.FromArgb(180, 83, 9), 140);
            btnFixRawLen.Location = new Point(12, y);
            btnFixRawLen.Click += delegate
            {
                string fixedRaw = Validator.FixRawLineLength(txtEditRaw.Text);
                txtEditRaw.Text = fixedRaw;
                UpdateFieldCounter(lblRawCount, fixedRaw.Length, Validator.ExpectedLineLen, true);
            };

            btnApplyRaw = MakeTopBtn("Appliquer brut", Color.FromArgb(71, 85, 105), 130);
            btnApplyRaw.Location = new Point(158, y);
            btnApplyRaw.Click += delegate { ApplyRawEdit(); };

            pnlEditor.Controls.Add(btnFixRawLen);
            pnlEditor.Controls.Add(btnApplyRaw);
        }

        private TextBox AddEditorFieldAt(string label, string counterText, int x, int y, int width, out Label lblCounter, bool mono)
        {
            int counterW = 54;
            Label lbl = new Label
            {
                Text = label,
                Location = new Point(x, y),
                Size = new Size(width - counterW, 18),
                Font = new Font("Segoe UI", 8.4f),
                UseMnemonic = false
            };
            lblCounter = new Label
            {
                Text = counterText,
                Location = new Point(x + width - counterW, y),
                Size = new Size(counterW, 18),
                Font = new Font("Segoe UI", 8.2f, FontStyle.Bold),
                TextAlign = ContentAlignment.MiddleRight
            };
            TextBox tb = new TextBox
            {
                Location = new Point(x, y + 19),
                Size = new Size(width, 24),
                Font = mono ? new Font("Consolas", 9.5f) : new Font("Segoe UI", 9.3f)
            };
            pnlEditor.Controls.Add(lbl);
            pnlEditor.Controls.Add(lblCounter);
            pnlEditor.Controls.Add(tb);
            return tb;
        }

        private void SanitizeMontantBox(TextBox tb, Label lblCount)
        {
            string cur = tb.Text;
            string san = Validator.SanitizeMontantInput(cur);
            if (san != cur)
            {
                int pos = tb.SelectionStart;
                suppressEditorEvents = true;
                tb.Text = san;
                tb.SelectionStart = Math.Min(pos, san.Length);
                suppressEditorEvents = false;
            }
            int digits = Validator.MontantCentimesDigitCount(san);
            UpdateFieldCounter(lblCount, digits, Validator.MontantLen, false);
            lblFormError.Text = string.Empty;
        }

        private static void UpdateFieldCounter(Label lbl, int count, int target, bool exact)
        {
            lbl.Text = string.Format("{0} / {1}", count, target);
            bool ok = exact ? (count == target) : (count <= target && count > 0);
            lbl.ForeColor = ok ? Color.FromArgb(22, 163, 74) : Color.FromArgb(220, 38, 38);
        }

        private void BuildHistoryTab()
        {
            Panel pnlHistTop = new Panel
            {
                Dock = DockStyle.Top,
                Height = 44,
                Padding = new Padding(10, 6, 10, 6)
            };

            btnOpenHistory = MakeTopBtn("Rouvrir le fichier sélectionné", Color.FromArgb(37, 99, 235), 210);
            btnOpenHistory.Location = new Point(10, 6);
            btnOpenHistory.Click += delegate { OpenSelectedHistoryEntry(); };

            btnClearHistory = MakeTopBtn("Vider l'historique", Color.FromArgb(220, 38, 38), 140);
            btnClearHistory.Location = new Point(228, 6);
            btnClearHistory.Click += delegate
            {
                if (MessageBox.Show("Voulez-vous vraiment vider tout l'historique ?", "Confirmation",
                    MessageBoxButtons.YesNo, MessageBoxIcon.Question) == DialogResult.Yes)
                {
                    historyEntries = Storage.ClearHistory();
                    BindHistoryGrid();
                    SetStatus("Historique effacé.");
                }
            };

            pnlHistTop.Controls.Add(btnOpenHistory);
            pnlHistTop.Controls.Add(btnClearHistory);

            dgvHistory = new DataGridView
            {
                Dock = DockStyle.Fill,
                ReadOnly = true,
                AllowUserToAddRows = false,
                AllowUserToDeleteRows = false,
                MultiSelect = false,
                SelectionMode = DataGridViewSelectionMode.FullRowSelect,
                RowHeadersVisible = false,
                AutoSizeColumnsMode = DataGridViewAutoSizeColumnsMode.Fill,
                BorderStyle = BorderStyle.None
            };
            dgvHistory.Columns.Add("colDate", "Date / Heure");
            dgvHistory.Columns.Add("colName", "Fichier");
            dgvHistory.Columns.Add("colLines", "Lignes");
            dgvHistory.Columns.Add("colErr", "Erreurs");
            dgvHistory.Columns.Add("colWarn", "Avert.");
            dgvHistory.Columns.Add("colM1", "Total Net");
            dgvHistory.Columns.Add("colM2", "Total Prime");
            dgvHistory.Columns.Add("colPath", "Chemin complet");
            dgvHistory.CellDoubleClick += delegate { OpenSelectedHistoryEntry(); };

            tabHistorique.Controls.Add(dgvHistory);
            tabHistorique.Controls.Add(pnlHistTop);
        }

        private void ApplyTheme()
        {
            Color bg = darkMode ? Color.FromArgb(24, 28, 36) : Color.FromArgb(244, 246, 250);
            Color panelBg = darkMode ? Color.FromArgb(32, 37, 47) : Color.White;
            Color fg = darkMode ? Color.FromArgb(234, 238, 245) : Color.FromArgb(24, 32, 46);
            Color inputBg = darkMode ? Color.FromArgb(44, 50, 62) : Color.White;
            Color gridBg = darkMode ? Color.FromArgb(28, 32, 40) : Color.White;
            Color headerBg = darkMode ? Color.FromArgb(40, 46, 58) : Color.FromArgb(238, 242, 248);

            BackColor = bg;
            ForeColor = fg;
            pnlTopBar.BackColor = panelBg;
            lblFileTitle.ForeColor = fg;
            chkAutoSave.ForeColor = fg;
            btnTheme.Text = darkMode ? "Clair" : "Sombre";

            tabControle.BackColor = bg;
            tabHistorique.BackColor = bg;
            pnlKpi.BackColor = bg;
            pnlFilters.BackColor = panelBg;
            pnlEditor.BackColor = panelBg;

            ApplyControlColors(pnlFilters, panelBg, fg, inputBg);
            ApplyControlColors(pnlEditor, panelBg, fg, inputBg);

            foreach (Control c in pnlKpi.Controls)
            {
                if (c is TableLayoutPanel)
                {
                    foreach (Control card in c.Controls)
                    {
                        card.BackColor = panelBg;
                        foreach (Control child in card.Controls)
                        {
                            if (child is Label && (string)child.Tag == "kpi_total_val")
                            {
                                child.ForeColor = fg;
                            }
                        }
                    }
                }
            }

            StyleGrid(dgvLines, gridBg, fg, headerBg);
            StyleGrid(dgvHistory, gridBg, fg, headerBg);

            lstIssues.BackColor = inputBg;
            lstIssues.ForeColor = fg;
            statusStrip.BackColor = panelBg;
            lblStatus.ForeColor = fg;

            dgvLines.Invalidate();
            lstIssues.Invalidate();
        }

        private static void ApplyControlColors(Control parent, Color panelBg, Color fg, Color inputBg)
        {
            foreach (Control c in parent.Controls)
            {
                if (c is TextBox || c is ComboBox)
                {
                    c.BackColor = inputBg;
                    c.ForeColor = fg;
                }
                else if (c is Label && c.Tag == null && c.ForeColor != Color.White && c.ForeColor != Color.FromArgb(220, 38, 38) && c.ForeColor != Color.FromArgb(22, 163, 74))
                {
                    c.ForeColor = fg;
                }
            }
        }

        private void StyleGrid(DataGridView dgv, Color bg, Color fg, Color headerBg)
        {
            dgv.BackgroundColor = bg;
            dgv.GridColor = darkMode ? Color.FromArgb(52, 58, 72) : Color.FromArgb(226, 232, 240);
            dgv.EnableHeadersVisualStyles = false;
            dgv.ColumnHeadersDefaultCellStyle.BackColor = headerBg;
            dgv.ColumnHeadersDefaultCellStyle.ForeColor = fg;
            dgv.ColumnHeadersDefaultCellStyle.Font = new Font("Segoe UI", 8.8f, FontStyle.Bold);
            dgv.DefaultCellStyle.BackColor = bg;
            dgv.DefaultCellStyle.ForeColor = fg;
            dgv.DefaultCellStyle.SelectionBackColor = darkMode ? Color.FromArgb(37, 99, 235) : Color.FromArgb(219, 234, 254);
            dgv.DefaultCellStyle.SelectionForeColor = darkMode ? Color.White : Color.FromArgb(15, 23, 42);
        }

        private static void EnableDoubleBuffering(DataGridView dgv)
        {
            PropertyInfo pi = typeof(DataGridView).GetProperty("DoubleBuffered", BindingFlags.Instance | BindingFlags.NonPublic);
            if (pi != null) pi.SetValue(dgv, true, null);
        }

        #region État, Undo/Redo et Rafraîchissement UI

        private UndoSnapshot TakeSnapshot()
        {
            return new UndoSnapshot
            {
                RawLines = new List<string>(rawLines),
                SelectedIndex = selectedIndex,
                ModifiedIndices = new HashSet<int>(modifiedIndices),
                IsDirty = isDirty
            };
        }

        private void PushUndo()
        {
            if (undoStack.Count >= MaxUndoHistory)
                undoStack.RemoveAt(0);
            undoStack.Add(TakeSnapshot());
            redoStack.Clear();
        }

        private void RestoreSnapshot(UndoSnapshot snap)
        {
            rawLines = new List<string>(snap.RawLines);
            selectedIndex = snap.SelectedIndex;
            modifiedIndices = new HashSet<int>(snap.ModifiedIndices);
            isDirty = snap.IsDirty;
            Revalidate();
            RefreshUi();
        }

        private void PerformUndo()
        {
            if (undoStack.Count == 0) return;
            UndoSnapshot prev = undoStack[undoStack.Count - 1];
            undoStack.RemoveAt(undoStack.Count - 1);
            redoStack.Add(TakeSnapshot());
            RestoreSnapshot(prev);
            SetStatus("Dernière modification annulée.");
        }

        private void PerformRedo()
        {
            if (redoStack.Count == 0) return;
            UndoSnapshot next = redoStack[redoStack.Count - 1];
            redoStack.RemoveAt(redoStack.Count - 1);
            undoStack.Add(TakeSnapshot());
            RestoreSnapshot(next);
            SetStatus("Modification rétablie.");
        }

        private void Revalidate()
        {
            validation = Validator.ParseAndValidate(rawLines);
            if (selectedIndex.HasValue && selectedIndex.Value >= rawLines.Count)
            {
                selectedIndex = rawLines.Count == 0 ? (int?)null : rawLines.Count - 1;
            }
        }

        private void RefreshUi()
        {
            ValidationSummary sum = validation.Summary;
            bool hasFile = currentPath != null || rawLines.Count > 0;

            btnSave.Text = modifiedIndices.Count > 0
                ? string.Format("Enregistrer ({0})", modifiedIndices.Count)
                : "Enregistrer";
            btnSave.Enabled = hasFile;
            btnSaveAs.Enabled = hasFile;
            btnFixNames.Enabled = hasFile;
            btnFixRip.Enabled = hasFile;
            btnExport.Enabled = hasFile;
            btnUndo.Enabled = undoStack.Count > 0;
            btnRedo.Enabled = redoStack.Count > 0;

            lblKpiTotalVal.Text = sum.TotalLines.ToString("N0", CultureInfo.GetCultureInfo("fr-FR"));
            lblKpiOkVal.Text = sum.OkCount.ToString("N0", CultureInfo.GetCultureInfo("fr-FR"));
            lblKpiWarnVal.Text = sum.WarningCount.ToString("N0", CultureInfo.GetCultureInfo("fr-FR"));
            lblKpiErrVal.Text = sum.ErrorCount.ToString("N0", CultureInfo.GetCultureInfo("fr-FR"));
            lblKpiM1Val.Text = Validator.FormatCentimes(sum.TotalMontant1Centimes) + " DA";
            lblKpiM2Val.Text = Validator.FormatCentimes(sum.TotalMontant2Centimes) + " DA";

            string q = (searchQuery ?? string.Empty).Trim().ToLowerInvariant();
            visibleIndices = new List<int>(validation.Lines.Count);
            for (int i = 0; i < validation.Lines.Count; i++)
            {
                ParsedLine line = validation.Lines[i];
                if (!PassesFilter(line) || !PassesStatusFilter(line.Statut))
                    continue;
                if (q.Length > 0 && !line.SearchHaystack.Contains(q))
                    continue;
                visibleIndices.Add(i);
            }

            SortVisibleIndices();
            UpdateColumnSortGlyphs();

            lblVisibleCount.Text = string.Format("{0} / {1} ligne(s) affichée(s)", visibleIndices.Count, sum.TotalLines);

            suppressSelectionEvents = true;
            dgvLines.RowCount = visibleIndices.Count;
            dgvLines.Invalidate();

            if (selectedIndex.HasValue)
            {
                int pos = visibleIndices.IndexOf(selectedIndex.Value);
                if (pos >= 0 && pos < dgvLines.RowCount)
                {
                    dgvLines.ClearSelection();
                    dgvLines.Rows[pos].Selected = true;
                    dgvLines.CurrentCell = dgvLines.Rows[pos].Cells[0];
                }
            }
            suppressSelectionEvents = false;

            RefreshSelectionPanel();
        }

        private bool PassesFilter(ParsedLine line)
        {
            switch (filterMode)
            {
                case FilterMode.Anomalies: return line.Severity != Severity.Ok;
                case FilterMode.Errors: return line.Severity == Severity.Error;
                case FilterMode.Warnings: return line.Severity == Severity.Warning;
                case FilterMode.Valid: return line.Severity == Severity.Ok;
                default: return true;
            }
        }

        private bool PassesStatusFilter(string statut)
        {
            switch (statusFilter)
            {
                case StatusFilter.P: return string.Equals(statut, "P", StringComparison.OrdinalIgnoreCase);
                case StatusFilter.D: return string.Equals(statut, "D", StringComparison.OrdinalIgnoreCase);
                case StatusFilter.I: return string.Equals(statut, "I", StringComparison.OrdinalIgnoreCase);
                default: return true;
            }
        }

        private void SortVisibleIndices()
        {
            visibleIndices.Sort(delegate(int aIdx, int bIdx)
            {
                ParsedLine a = validation.Lines[aIdx];
                ParsedLine b = validation.Lines[bIdx];
                int cmp;
                switch (sortColumn)
                {
                    case SortColumn.Nom:
                        cmp = string.Compare(a.NomRaw.Trim(), b.NomRaw.Trim(), StringComparison.OrdinalIgnoreCase);
                        break;
                    case SortColumn.Rip:
                        cmp = string.Compare(a.Rip, b.Rip, StringComparison.Ordinal);
                        break;
                    case SortColumn.Nss:
                        cmp = string.Compare(a.Nss, b.Nss, StringComparison.Ordinal);
                        break;
                    case SortColumn.Statut:
                        cmp = string.Compare(a.Statut, b.Statut, StringComparison.OrdinalIgnoreCase);
                        break;
                    case SortColumn.Montant1:
                        cmp = Nullable.Compare(a.Montant1Centimes, b.Montant1Centimes);
                        if (cmp == 0) cmp = string.Compare(a.Montant1Raw, b.Montant1Raw, StringComparison.Ordinal);
                        break;
                    case SortColumn.Montant2:
                        cmp = Nullable.Compare(a.Montant2Centimes, b.Montant2Centimes);
                        if (cmp == 0) cmp = string.Compare(a.Montant2Raw, b.Montant2Raw, StringComparison.Ordinal);
                        break;
                    case SortColumn.Controle:
                        cmp = SeverityRank(a.Severity).CompareTo(SeverityRank(b.Severity));
                        if (cmp == 0) cmp = b.Issues.Count.CompareTo(a.Issues.Count);
                        break;
                    default:
                        cmp = a.LineNumber.CompareTo(b.LineNumber);
                        break;
                }
                if (!sortAscending) cmp = -cmp;
                return cmp != 0 ? cmp : a.LineNumber.CompareTo(b.LineNumber);
            });
        }

        private static int SeverityRank(Severity s)
        {
            if (s == Severity.Error) return 0;
            if (s == Severity.Warning) return 1;
            return 2;
        }

        private void UpdateColumnSortGlyphs()
        {
            string[] baseHeaders = new[]
            {
                "#", "Contrôle", "RIP / CCP (20)", "Net à payer", "Prime rend.", "NSS / CNAS", "St.", "Nom & Prénom", "Diagnostic"
            };
            SortColumn[] colMap = new[]
            {
                SortColumn.Line, SortColumn.Controle, SortColumn.Rip, SortColumn.Montant1,
                SortColumn.Montant2, SortColumn.Nss, SortColumn.Statut, SortColumn.Nom
            };
            for (int i = 0; i < colMap.Length; i++)
            {
                string suffix = (colMap[i] == sortColumn) ? (sortAscending ? " ▲" : " ▼") : string.Empty;
                dgvLines.Columns[i].HeaderText = baseHeaders[i] + suffix;
            }
        }

        private void RefreshSelectionPanel()
        {
            suppressEditorEvents = true;
            try
            {
                bool hasSel = selectedIndex.HasValue && selectedIndex.Value >= 0 && selectedIndex.Value < validation.Lines.Count;
                btnApplyFields.Enabled = hasSel;
                btnAutoFixLine.Enabled = hasSel;
                btnDeleteLine.Enabled = hasSel;
                btnFixRawLen.Enabled = hasSel;
                btnApplyRaw.Enabled = hasSel;
                txtEditRip.Enabled = hasSel;
                txtEditM1.Enabled = hasSel;
                txtEditM2.Enabled = hasSel;
                txtEditNss.Enabled = hasSel;
                txtEditStatut.Enabled = hasSel;
                txtEditNom.Enabled = hasSel;
                txtEditRaw.Enabled = hasSel;

                lstIssues.Items.Clear();
                lblFormError.Text = string.Empty;

                if (!hasSel)
                {
                    lblEditHeader.Text = "Aucune ligne sélectionnée";
                    lblModifiedBadge.Visible = false;
                    lblCharBadge.Visible = false;
                    txtEditRip.Text = string.Empty;
                    txtEditM1.Text = string.Empty;
                    txtEditM2.Text = string.Empty;
                    txtEditNss.Text = string.Empty;
                    txtEditStatut.Text = string.Empty;
                    txtEditNom.Text = string.Empty;
                    txtEditRaw.Text = string.Empty;
                    return;
                }

                int idx = selectedIndex.Value;
                ParsedLine line = validation.Lines[idx];
                lblEditHeader.Text = string.Format("Ligne #{0}", line.LineNumber);
                lblModifiedBadge.Visible = modifiedIndices.Contains(idx);

                bool lenOk = line.CharLen == Validator.ExpectedLineLen;
                lblCharBadge.Text = string.Format("{0} / {1} car.", line.CharLen, Validator.ExpectedLineLen);
                lblCharBadge.ForeColor = lenOk ? Color.FromArgb(21, 128, 61) : Color.FromArgb(185, 28, 28);
                lblCharBadge.BackColor = lenOk ? Color.FromArgb(220, 252, 231) : Color.FromArgb(254, 226, 226);
                lblCharBadge.Visible = true;

                string nomTrimmed = line.NomRaw.TrimEnd();
                string m1Edit = line.Montant1Centimes.HasValue
                    ? Validator.FormatCentimesDot(line.Montant1Centimes.Value)
                    : line.Montant1Raw;
                string m2Edit = line.Montant2Centimes.HasValue
                    ? Validator.FormatCentimesDot(line.Montant2Centimes.Value)
                    : line.Montant2Raw;

                txtEditRip.Text = line.Rip;
                txtEditM1.Text = m1Edit;
                txtEditM2.Text = m2Edit;
                txtEditNss.Text = line.Nss;
                txtEditStatut.Text = line.Statut;
                txtEditNom.Text = nomTrimmed;
                txtEditRaw.Text = line.Raw;

                UpdateFieldCounter(lblRipCount, line.Rip.Length, Validator.RipLen, true);
                UpdateFieldCounter(lblM1Count, Validator.MontantCentimesDigitCount(m1Edit), Validator.MontantLen, false);
                UpdateFieldCounter(lblM2Count, Validator.MontantCentimesDigitCount(m2Edit), Validator.MontantLen, false);
                UpdateFieldCounter(lblNssCount, line.Nss.Length, Validator.NssLen, true);
                UpdateFieldCounter(lblStatutCount, line.Statut.Length, 1, true);
                UpdateFieldCounter(lblNomCount, nomTrimmed.Length, Validator.NomLen, false);
                UpdateFieldCounter(lblRawCount, line.CharLen, Validator.ExpectedLineLen, true);

                if (line.Issues.Count == 0)
                {
                    lstIssues.Items.Add(new Issue(Severity.Ok, "OK", "Aucune anomalie détectée sur cette ligne."));
                }
                else
                {
                    for (int i = 0; i < line.Issues.Count; i++)
                        lstIssues.Items.Add(line.Issues[i]);
                }
            }
            finally
            {
                suppressEditorEvents = false;
            }
        }

        #endregion

        #region Événements DataGridView & ListBox

        private void DgvLines_CellValueNeeded(object sender, DataGridViewCellValueEventArgs e)
        {
            if (e.RowIndex < 0 || e.RowIndex >= visibleIndices.Count) return;
            int idx = visibleIndices[e.RowIndex];
            ParsedLine line = validation.Lines[idx];

            switch (e.ColumnIndex)
            {
                case 0:
                    e.Value = modifiedIndices.Contains(idx)
                        ? string.Format("#{0} *", line.LineNumber)
                        : string.Format("#{0}", line.LineNumber);
                    break;
                case 1:
                    e.Value = line.Severity == Severity.Error ? "ERREUR" : (line.Severity == Severity.Warning ? "AVERT." : "OK");
                    break;
                case 2:
                    e.Value = line.Rip;
                    break;
                case 3:
                    e.Value = line.Montant1Centimes.HasValue ? Validator.FormatCentimes(line.Montant1Centimes.Value) : line.Montant1Raw;
                    break;
                case 4:
                    e.Value = line.Montant2Centimes.HasValue ? Validator.FormatCentimes(line.Montant2Centimes.Value) : line.Montant2Raw;
                    break;
                case 5:
                    e.Value = line.Nss;
                    break;
                case 6:
                    e.Value = line.Statut;
                    break;
                case 7:
                    e.Value = line.NomRaw.TrimEnd();
                    break;
                case 8:
                    if (line.Issues.Count == 0)
                        e.Value = "Valide";
                    else if (line.Issues.Count == 1)
                        e.Value = string.Format("[{0}] {1}", line.Issues[0].Field, line.Issues[0].Message);
                    else
                        e.Value = string.Format("[{0}] {1} (+{2} autre(s))", line.Issues[0].Field, line.Issues[0].Message, line.Issues.Count - 1);
                    break;
            }
        }

        private void DgvLines_CellFormatting(object sender, DataGridViewCellFormattingEventArgs e)
        {
            if (e.RowIndex < 0 || e.RowIndex >= visibleIndices.Count) return;
            int idx = visibleIndices[e.RowIndex];
            ParsedLine line = validation.Lines[idx];
            bool mod = modifiedIndices.Contains(idx);

            if (line.Severity == Severity.Error)
            {
                e.CellStyle.BackColor = darkMode ? Color.FromArgb(68, 28, 32) : Color.FromArgb(254, 242, 242);
                if (e.ColumnIndex == 1)
                {
                    e.CellStyle.ForeColor = darkMode ? Color.FromArgb(252, 165, 165) : Color.FromArgb(185, 28, 28);
                    e.CellStyle.Font = new Font(dgvLines.Font, FontStyle.Bold);
                }
            }
            else if (line.Severity == Severity.Warning)
            {
                e.CellStyle.BackColor = darkMode ? Color.FromArgb(66, 50, 22) : Color.FromArgb(255, 251, 235);
                if (e.ColumnIndex == 1)
                {
                    e.CellStyle.ForeColor = darkMode ? Color.FromArgb(253, 224, 71) : Color.FromArgb(180, 83, 9);
                    e.CellStyle.Font = new Font(dgvLines.Font, FontStyle.Bold);
                }
            }
            else if (mod)
            {
                e.CellStyle.BackColor = darkMode ? Color.FromArgb(28, 45, 74) : Color.FromArgb(239, 246, 255);
            }

            if (e.ColumnIndex == 0 && mod)
            {
                e.CellStyle.ForeColor = darkMode ? Color.FromArgb(147, 197, 253) : Color.FromArgb(29, 78, 216);
                e.CellStyle.Font = new Font(dgvLines.Font, FontStyle.Bold);
            }
            if (e.ColumnIndex == 2 || e.ColumnIndex == 3 || e.ColumnIndex == 4 || e.ColumnIndex == 5)
            {
                e.CellStyle.Font = new Font("Consolas", 8.8f);
            }
        }

        private void DgvLines_SelectionChanged(object sender, EventArgs e)
        {
            if (suppressSelectionEvents) return;
            if (dgvLines.SelectedRows.Count > 0)
            {
                int rowIdx = dgvLines.SelectedRows[0].Index;
                if (rowIdx >= 0 && rowIdx < visibleIndices.Count)
                {
                    selectedIndex = visibleIndices[rowIdx];
                    RefreshSelectionPanel();
                }
            }
        }

        private void DgvLines_ColumnHeaderMouseClick(object sender, DataGridViewCellMouseEventArgs e)
        {
            SortColumn[] colMap = new[]
            {
                SortColumn.Line, SortColumn.Controle, SortColumn.Rip, SortColumn.Montant1,
                SortColumn.Montant2, SortColumn.Nss, SortColumn.Statut, SortColumn.Nom
            };
            if (e.ColumnIndex < 0 || e.ColumnIndex >= colMap.Length) return;

            SortColumn clicked = colMap[e.ColumnIndex];
            if (sortColumn == clicked)
                sortAscending = !sortAscending;
            else
            {
                sortColumn = clicked;
                sortAscending = true;
            }
            RefreshUi();
        }

        private static string FormatIssueLine(Issue iss)
        {
            if (iss.Severity == Severity.Ok)
                return "✓ " + iss.Message;
            string prefix = iss.Severity == Severity.Error ? "✕ " : "▲ ";
            return string.Format("{0}{1} : {2}", prefix, iss.Field, iss.Message);
        }

        private void LstIssues_MeasureItem(object sender, MeasureItemEventArgs e)
        {
            if (e.Index < 0 || e.Index >= lstIssues.Items.Count) return;
            Issue iss = lstIssues.Items[e.Index] as Issue;
            if (iss == null) return;

            string text = FormatIssueLine(iss);
            SizeF sz = e.Graphics.MeasureString(text, lstIssues.Font, Math.Max(100, lstIssues.ClientSize.Width - 12));
            e.ItemHeight = Math.Max(26, (int)Math.Ceiling(sz.Height) + 10);
        }

        private void LstIssues_DrawItem(object sender, DrawItemEventArgs e)
        {
            if (e.Index < 0 || e.Index >= lstIssues.Items.Count) return;

            Issue iss = lstIssues.Items[e.Index] as Issue;
            if (iss == null) return;

            Color fg;
            Color bg;
            if (iss.Severity == Severity.Error)
            {
                fg = darkMode ? Color.FromArgb(252, 165, 165) : Color.FromArgb(185, 28, 28);
                bg = darkMode ? Color.FromArgb(68, 28, 32) : Color.FromArgb(254, 242, 242);
            }
            else if (iss.Severity == Severity.Warning)
            {
                fg = darkMode ? Color.FromArgb(253, 224, 71) : Color.FromArgb(180, 83, 9);
                bg = darkMode ? Color.FromArgb(66, 50, 22) : Color.FromArgb(255, 251, 235);
            }
            else
            {
                fg = darkMode ? Color.FromArgb(134, 239, 172) : Color.FromArgb(21, 128, 61);
                bg = darkMode ? Color.FromArgb(22, 54, 38) : Color.FromArgb(240, 253, 244);
            }

            string text = FormatIssueLine(iss);

            using (Brush bgBrush = new SolidBrush(bg))
            using (Brush fgBrush = new SolidBrush(fg))
            using (Font boldFont = new Font(e.Font, FontStyle.Bold))
            {
                e.Graphics.FillRectangle(bgBrush, e.Bounds);
                Font drawFont = iss.Severity == Severity.Ok ? boldFont : e.Font;
                e.Graphics.DrawString(text, drawFont, fgBrush,
                    new RectangleF(e.Bounds.X + 6, e.Bounds.Y + 4, e.Bounds.Width - 12, e.Bounds.Height - 6));
            }
        }

        #endregion

        #region Actions Fichiers, Édition et Export

        private bool ConfirmDiscardUnsaved()
        {
            if (!isDirty) return true;
            string msg = modifiedIndices.Count > 0
                ? string.Format("{0} ligne(s) modifiée(s) n'ont pas encore été enregistrées.\nVoulez-vous vraiment continuer et abandonner ces modifications ?", modifiedIndices.Count)
                : "Des modifications non enregistrées sont en cours.\nVoulez-vous vraiment continuer et les abandonner ?";
            return MessageBox.Show(msg, "Modifications non enregistrées", MessageBoxButtons.YesNo, MessageBoxIcon.Warning) == DialogResult.Yes;
        }

        private void OpenFileDialogAndLoad()
        {
            if (!ConfirmDiscardUnsaved()) return;
            using (OpenFileDialog ofd = new OpenFileDialog())
            {
                ofd.Filter = "Fichiers texte (*.txt)|*.txt|Tous les fichiers (*.*)|*.*";
                ofd.Title = "Ouvrir un fichier de virement (87 caractères)";
                if (ofd.ShowDialog(this) == DialogResult.OK)
                {
                    LoadFileIntoApp(ofd.FileName);
                }
            }
        }

        private void LoadFileIntoApp(string path)
        {
            try
            {
                List<string> lines = Storage.ReadTextLines(path);
                currentPath = path;
                rawLines = lines;
                isDirty = false;
                modifiedIndices.Clear();
                backupCreatedForCurrent = false;
                undoStack.Clear();
                redoStack.Clear();
                Revalidate();

                selectedIndex = null;
                if (rawLines.Count > 0)
                {
                    int firstAnomaly = validation.Lines.FindIndex(delegate(ParsedLine l) { return l.Severity != Severity.Ok; });
                    selectedIndex = firstAnomaly >= 0 ? firstAnomaly : 0;
                }

                lblFileTitle.Text = string.Format("{0}  —  {1}", Path.GetFileName(path), path);
                tabMain.SelectedTab = tabControle;

                try
                {
                    historyEntries = Storage.RecordHistory(path, validation.Summary);
                    BindHistoryGrid();
                }
                catch { }

                ValidationSummary s = validation.Summary;
                SetStatus(string.Format("Contrôle terminé : {0} lignes ({1} erreur(s), {2} avertissement(s), {3} doublon(s) RIP, {4} doublon(s) NSS).",
                    s.TotalLines, s.ErrorCount, s.WarningCount, s.DuplicateRipCount, s.DuplicateNssCount));

                RefreshUi();
            }
            catch (Exception ex)
            {
                MessageBox.Show("Impossible d'ouvrir le fichier :\n" + ex.Message, "Erreur", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }

        private void SaveCurrentFile(bool saveAs)
        {
            string target = saveAs ? null : currentPath;
            if (string.IsNullOrEmpty(target))
            {
                using (SaveFileDialog sfd = new SaveFileDialog())
                {
                    sfd.Filter = "Fichiers texte (*.txt)|*.txt";
                    sfd.FileName = currentPath != null ? Path.GetFileName(currentPath) : "fichier_corrige.txt";
                    if (sfd.ShowDialog(this) != DialogResult.OK) return;
                    target = sfd.FileName;
                    backupCreatedForCurrent = false;
                }
            }

            PerformSave(target);
        }

        private bool PerformSave(string path)
        {
            try
            {
                string backupNote = string.Empty;
                if (!backupCreatedForCurrent && File.Exists(path))
                {
                    try
                    {
                        string bak = Storage.CreateBackup(path);
                        backupCreatedForCurrent = true;
                        backupNote = " (copie de sécurité : " + Path.GetFileName(bak) + ")";
                    }
                    catch (Exception ex)
                    {
                        backupNote = " (avertissement sauvegarde : " + ex.Message + ")";
                    }
                }

                Storage.WriteTextLines(path, rawLines);
                currentPath = path;
                isDirty = false;
                modifiedIndices.Clear();
                lblFileTitle.Text = string.Format("{0}  —  {1}", Path.GetFileName(path), path);

                try
                {
                    historyEntries = Storage.RecordHistory(path, validation.Summary);
                    BindHistoryGrid();
                }
                catch { }

                RefreshUi();
                SetStatus(string.Format("Enregistré à {0:HH:mm:ss}{1}", DateTime.Now, backupNote));
                return true;
            }
            catch (Exception ex)
            {
                MessageBox.Show("Erreur lors de l'enregistrement :\n" + ex.Message, "Erreur", MessageBoxButtons.OK, MessageBoxIcon.Error);
                return false;
            }
        }

        private void MaybeAutoSave()
        {
            if (autoSaveEnabled && !string.IsNullOrEmpty(currentPath))
            {
                PerformSave(currentPath);
            }
            else
            {
                if (modifiedIndices.Count > 0)
                    SetStatus(string.Format("{0} ligne(s) modifiée(s) en attente d'enregistrement — cliquez sur Enregistrer.", modifiedIndices.Count));
                else
                    SetStatus("Modification appliquée (non enregistrée — cliquez sur Enregistrer).");
            }
        }

        private void ApplyLineChange(int idx, string newLine)
        {
            if (idx >= 0 && idx < rawLines.Count && rawLines[idx] != newLine)
            {
                PushUndo();
                rawLines[idx] = newLine;
                isDirty = true;
                modifiedIndices.Add(idx);
                Revalidate();
                RefreshUi();
                MaybeAutoSave();
            }
        }

        private void ApplyFieldsEdit()
        {
            if (!selectedIndex.HasValue) return;

            string err = Validator.ValidateEditorFields(
                txtEditRip.Text, txtEditM1.Text, txtEditM2.Text, txtEditNss.Text, txtEditNom.Text, txtEditStatut.Text);
            if (err != null)
            {
                lblFormError.Text = err;
                SetStatus(err);
                return;
            }
            lblFormError.Text = string.Empty;

            ulong c1, c2;
            string e1, e2;
            if (!Validator.TryParseMontantToCentimes(txtEditM1.Text, "Net à payer", out c1, out e1)) return;
            if (!Validator.TryParseMontantToCentimes(txtEditM2.Text, "Prime rend.", out c2, out e2)) return;

            string m1Raw = c1.ToString(CultureInfo.InvariantCulture).PadLeft(Validator.MontantLen, '0');
            string m2Raw = c2.ToString(CultureInfo.InvariantCulture).PadLeft(Validator.MontantLen, '0');

            string rebuilt = Validator.BuildFixedLine(
                txtEditRip.Text.Trim(), m1Raw, m2Raw, txtEditNss.Text.Trim(), txtEditNom.Text, txtEditStatut.Text.Trim());

            ApplyLineChange(selectedIndex.Value, rebuilt);
        }

        private void ApplyRawEdit()
        {
            if (!selectedIndex.HasValue) return;
            string cleaned = txtEditRaw.Text.Replace("\r", string.Empty).Replace("\n", string.Empty);
            ApplyLineChange(selectedIndex.Value, cleaned);
        }

        private void AutoFixSelectedLine()
        {
            if (!selectedIndex.HasValue || selectedIndex.Value >= validation.Lines.Count) return;
            ParsedLine line = validation.Lines[selectedIndex.Value];
            string fixedLine = Validator.AutoFixLine(line, true, true, true);
            ApplyLineChange(selectedIndex.Value, fixedLine);
        }

        private void DeleteSelectedLine()
        {
            if (!selectedIndex.HasValue) return;
            int idx = selectedIndex.Value;
            if (idx < 0 || idx >= rawLines.Count) return;

            PushUndo();
            rawLines.RemoveAt(idx);
            HashSet<int> updated = new HashSet<int>();
            foreach (int i in modifiedIndices)
            {
                if (i < idx) updated.Add(i);
                else if (i > idx) updated.Add(i - 1);
            }
            modifiedIndices = updated;
            isDirty = true;
            Revalidate();
            RefreshUi();
            MaybeAutoSave();
        }

        private void AddNewLine()
        {
            PushUndo();
            string newLine = Validator.BuildFixedLine(
                "00799999000000000000", "0", "0", "000000000000", "NOUVEAU BENEFICIAIRE", "P");
            rawLines.Add(newLine);
            int newIdx = rawLines.Count - 1;
            selectedIndex = newIdx;
            modifiedIndices.Add(newIdx);
            isDirty = true;
            Revalidate();
            RefreshUi();
            MaybeAutoSave();
        }

        private void ApplyBatchFix(bool fixRip, bool fixNss, bool normalizeNames, string actionLabel, string emptyMsg)
        {
            List<int> changed = new List<int>();
            List<string> nextLines = new List<string>(validation.Lines.Count);

            for (int i = 0; i < validation.Lines.Count; i++)
            {
                ParsedLine line = validation.Lines[i];
                string fixedLine = Validator.AutoFixLine(line, fixRip, fixNss, normalizeNames);
                if (fixedLine != line.Raw)
                    changed.Add(i);
                nextLines.Add(fixedLine);
            }

            if (changed.Count == 0)
            {
                SetStatus(emptyMsg);
                return;
            }

            PushUndo();
            rawLines = nextLines;
            isDirty = true;
            for (int i = 0; i < changed.Count; i++)
                modifiedIndices.Add(changed[i]);

            Revalidate();
            RefreshUi();
            MaybeAutoSave();

            if (autoSaveEnabled && !string.IsNullOrEmpty(currentPath))
                SetStatus(string.Format("{0} {1} et enregistrée(s).", changed.Count, actionLabel));
            else
                SetStatus(string.Format("{0} {1} ({2} modifiée(s) en attente d'enregistrement).", changed.Count, actionLabel, modifiedIndices.Count));
        }

        private void OpenExportModal()
        {
            using (ExportDialog dlg = new ExportDialog(exportOptions, darkMode))
            {
                if (dlg.ShowDialog(this) != DialogResult.OK) return;
                exportOptions = dlg.Options;

                if (dlg.ChosenAction == ExportActionKind.Csv)
                {
                    using (SaveFileDialog sfd = new SaveFileDialog { Filter = "Rapport CSV (*.csv)|*.csv", FileName = "rapport_anomalies.csv" })
                    {
                        if (sfd.ShowDialog(this) == DialogResult.OK)
                        {
                            string csv = Validator.GenerateAnomaliesCsv(validation);
                            File.WriteAllText(sfd.FileName, csv, new UTF8Encoding(false));
                            SetStatus("Rapport CSV exporté : " + sfd.FileName);
                        }
                    }
                }
                else if (dlg.ChosenAction == ExportActionKind.Excel)
                {
                    using (SaveFileDialog sfd = new SaveFileDialog { Filter = "Classeur Excel (*.xlsx)|*.xlsx", FileName = "Liste_Globale.xlsx" })
                    {
                        if (sfd.ShowDialog(this) == DialogResult.OK)
                        {
                            string target = sfd.FileName;
                            ValidationResult snap = validation;
                            ExportOptions optSnap = exportOptions;
                            SetStatus("Génération du fichier Excel (.xlsx) en cours...");
                            ThreadPool.QueueUserWorkItem(delegate
                            {
                                try
                                {
                                    Exporter.ExportExcel(target, snap, optSnap);
                                    BeginInvoke((MethodInvoker)delegate { SetStatus("Fichier Excel exporté : " + target); });
                                }
                                catch (Exception ex)
                                {
                                    BeginInvoke((MethodInvoker)delegate
                                    {
                                        SetStatus("Erreur export Excel : " + ex.Message);
                                        MessageBox.Show(ex.Message, "Erreur Excel", MessageBoxButtons.OK, MessageBoxIcon.Error);
                                    });
                                }
                            });
                        }
                    }
                }
                else if (dlg.ChosenAction == ExportActionKind.Pdf)
                {
                    using (SaveFileDialog sfd = new SaveFileDialog { Filter = "Document PDF (*.pdf)|*.pdf", FileName = "Liste_Globale.pdf" })
                    {
                        if (sfd.ShowDialog(this) == DialogResult.OK)
                        {
                            string target = sfd.FileName;
                            ValidationResult snap = validation;
                            ExportOptions optSnap = exportOptions;
                            SetStatus("Génération du PDF A4 Paysage en cours...");
                            ThreadPool.QueueUserWorkItem(delegate
                            {
                                try
                                {
                                    Exporter.ExportPdf(target, snap, optSnap);
                                    BeginInvoke((MethodInvoker)delegate { SetStatus("PDF exporté avec succès : " + target); });
                                }
                                catch (Exception ex)
                                {
                                    BeginInvoke((MethodInvoker)delegate
                                    {
                                        SetStatus("Erreur export PDF : " + ex.Message);
                                        MessageBox.Show(ex.Message, "Erreur PDF", MessageBoxButtons.OK, MessageBoxIcon.Error);
                                    });
                                }
                            });
                        }
                    }
                }
                else if (dlg.ChosenAction == ExportActionKind.PrintPreview)
                {
                    try
                    {
                        using (PrintDocument doc = Exporter.CreatePrintDocument(validation, exportOptions))
                        using (PrintPreviewDialog preview = new PrintPreviewDialog())
                        {
                            preview.Document = doc;
                            preview.WindowState = FormWindowState.Maximized;
                            preview.Text = "Aperçu avant impression — " + doc.DocumentName;
                            preview.ShowDialog(this);
                        }
                    }
                    catch (Exception ex)
                    {
                        MessageBox.Show("Erreur d'impression / aperçu :\n" + ex.Message, "Erreur", MessageBoxButtons.OK, MessageBoxIcon.Error);
                    }
                }
            }
        }

        #endregion

        #region Historique, Raccourcis, Drag&Drop et Fermeture

        private void LoadHistoryIntoGrid()
        {
            historyEntries = Storage.LoadHistory();
            BindHistoryGrid();
        }

        private void BindHistoryGrid()
        {
            dgvHistory.Rows.Clear();
            for (int i = 0; i < historyEntries.Count; i++)
            {
                HistoryEntry h = historyEntries[i];
                dgvHistory.Rows.Add(h.timestamp, h.file_name, h.total_lines, h.error_count, h.warning_count, h.total_m1, h.total_m2, h.file_path);
            }
        }

        private void OpenSelectedHistoryEntry()
        {
            if (dgvHistory.SelectedRows.Count == 0) return;
            int idx = dgvHistory.SelectedRows[0].Index;
            if (idx < 0 || idx >= historyEntries.Count) return;

            if (!ConfirmDiscardUnsaved()) return;
            string p = historyEntries[idx].file_path;
            if (File.Exists(p))
                LoadFileIntoApp(p);
            else
                SetStatus("Fichier introuvable : " + p);
        }

        private void MainForm_KeyDown(object sender, KeyEventArgs e)
        {
            if (e.Control && e.KeyCode == Keys.O)
            {
                e.SuppressKeyPress = true;
                OpenFileDialogAndLoad();
            }
            else if (e.Control && e.Shift && e.KeyCode == Keys.S)
            {
                e.SuppressKeyPress = true;
                SaveCurrentFile(true);
            }
            else if (e.Control && e.KeyCode == Keys.S)
            {
                e.SuppressKeyPress = true;
                SaveCurrentFile(false);
            }
            else if (e.Control && e.KeyCode == Keys.E && btnExport.Enabled)
            {
                e.SuppressKeyPress = true;
                OpenExportModal();
            }
            else if (e.Control && e.KeyCode == Keys.Z && !(ActiveControl is TextBox))
            {
                e.SuppressKeyPress = true;
                PerformUndo();
            }
            else if (e.Control && e.KeyCode == Keys.Y && !(ActiveControl is TextBox))
            {
                e.SuppressKeyPress = true;
                PerformRedo();
            }
            else if (e.KeyCode == Keys.F11)
            {
                e.SuppressKeyPress = true;
                ToggleFullscreen();
            }
        }

        private void ToggleFullscreen()
        {
            if (!isFullscreen)
            {
                savedBorderStyle = FormBorderStyle;
                savedWindowState = WindowState;
                FormBorderStyle = FormBorderStyle.None;
                WindowState = FormWindowState.Maximized;
                isFullscreen = true;
            }
            else
            {
                FormBorderStyle = savedBorderStyle;
                WindowState = savedWindowState;
                isFullscreen = false;
            }
        }

        private void MainForm_DragEnter(object sender, DragEventArgs e)
        {
            if (e.Data.GetDataPresent(DataFormats.FileDrop))
                e.Effect = DragDropEffects.Copy;
        }

        private void MainForm_DragDrop(object sender, DragEventArgs e)
        {
            string[] files = e.Data.GetData(DataFormats.FileDrop) as string[];
            if (files != null && files.Length > 0 && File.Exists(files[0]))
            {
                if (ConfirmDiscardUnsaved())
                    LoadFileIntoApp(files[0]);
            }
        }

        private void MainForm_FormClosing(object sender, FormClosingEventArgs e)
        {
            if (!isDirty) return;

            string msg = modifiedIndices.Count > 0
                ? string.Format("{0} ligne(s) modifiée(s) n'ont pas encore été enregistrées.\nVoulez-vous enregistrer vos modifications avant de quitter ?", modifiedIndices.Count)
                : "Des modifications non enregistrées sont en cours.\nVoulez-vous enregistrer vos modifications avant de quitter ?";

            DialogResult choice = MessageBox.Show(msg, "Modifications non enregistrées",
                MessageBoxButtons.YesNoCancel, MessageBoxIcon.Warning);

            if (choice == DialogResult.Cancel)
            {
                e.Cancel = true;
            }
            else if (choice == DialogResult.Yes)
            {
                SaveCurrentFile(false);
                if (isDirty) e.Cancel = true;
            }
        }

        private void SetStatus(string msg)
        {
            lblStatus.Text = msg;
        }

        #endregion
    }
}
