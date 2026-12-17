using System;
using System.Drawing;
using System.Windows.Forms;

namespace AppControleWin7
{
    public enum ExportActionKind
    {
        None,
        Pdf,
        PrintPreview,
        Excel,
        Csv
    }

    public class ExportDialog : Form
    {
        private TextBox txtTitre;
        private TextBox txtDrt;
        private TextBox txtPoste;
        private TextBox txtOrd;
        private CheckBox chkTotals;
        private CheckBox chkObs;

        public ExportOptions Options { get; private set; }
        public ExportActionKind ChosenAction { get; private set; }

        public ExportDialog(ExportOptions currentOptions, bool darkMode)
        {
            Options = currentOptions != null ? new ExportOptions
            {
                Titre = currentOptions.Titre,
                DirectionRegionale = currentOptions.DirectionRegionale,
                PosteComptable = currentOptions.PosteComptable,
                Ordonnateur = currentOptions.Ordonnateur,
                IncludeTotals = currentOptions.IncludeTotals,
                IncludeObservations = currentOptions.IncludeObservations
            } : new ExportOptions();

            ChosenAction = ExportActionKind.None;

            Text = "Exporter — Modèle Officiel (A4 Paysage)";
            FormBorderStyle = FormBorderStyle.FixedDialog;
            MaximizeBox = false;
            MinimizeBox = false;
            StartPosition = FormStartPosition.CenterParent;
            ClientSize = new Size(520, 355);
            Font = new Font("Segoe UI", 9.5f);

            Color bg = darkMode ? Color.FromArgb(30, 34, 42) : Color.White;
            Color fg = darkMode ? Color.FromArgb(236, 240, 246) : Color.FromArgb(24, 32, 46);
            Color inputBg = darkMode ? Color.FromArgb(42, 48, 60) : Color.White;
            BackColor = bg;
            ForeColor = fg;

            int y = 16;
            Label lblHeader = new Label
            {
                Text = "En-tête officiel bilingue (Français + Arabe RTL)",
                Font = new Font("Segoe UI", 10.5f, FontStyle.Bold),
                Location = new Point(18, y),
                Size = new Size(480, 24),
                ForeColor = fg
            };
            Controls.Add(lblHeader);
            y += 34;

            txtTitre = AddLabeledField("Titre du document :", Options.Titre, ref y, inputBg, fg);
            txtDrt = AddLabeledField("Direction Régionale du Trésor à :", Options.DirectionRegionale, ref y, inputBg, fg);
            txtPoste = AddLabeledField("Poste Comptable :", Options.PosteComptable, ref y, inputBg, fg);
            txtOrd = AddLabeledField("Ordonnateur :", Options.Ordonnateur, ref y, inputBg, fg);

            chkTotals = new CheckBox
            {
                Text = "Inclure la ligne TOTAL (Net & Rendement)",
                Checked = Options.IncludeTotals,
                Location = new Point(18, y + 4),
                Size = new Size(480, 22),
                ForeColor = fg
            };
            Controls.Add(chkTotals);
            y += 28;

            chkObs = new CheckBox
            {
                Text = "Inclure les anomalies détectées dans la colonne Observation",
                Checked = Options.IncludeObservations,
                Location = new Point(18, y + 2),
                Size = new Size(480, 22),
                ForeColor = fg
            };
            Controls.Add(chkObs);
            y += 38;

            Panel btnBar = new Panel
            {
                Location = new Point(18, y),
                Size = new Size(484, 78),
                BackColor = bg
            };

            Button btnPdf = MakeActionButton("Exporter PDF", Color.FromArgb(198, 40, 40), new Point(0, 0), new Size(155, 34));
            btnPdf.Click += delegate { CommitAndClose(ExportActionKind.Pdf); };

            Button btnExcel = MakeActionButton("Exporter Excel (.xlsx)", Color.FromArgb(27, 118, 60), new Point(164, 0), new Size(165, 34));
            btnExcel.Click += delegate { CommitAndClose(ExportActionKind.Excel); };

            Button btnCsv = MakeActionButton("Rapport CSV", Color.FromArgb(37, 99, 235), new Point(338, 0), new Size(146, 34));
            btnCsv.Click += delegate { CommitAndClose(ExportActionKind.Csv); };

            Button btnPreview = MakeActionButton("Imprimer / Aperçu A4", Color.FromArgb(71, 85, 105), new Point(0, 42), new Size(235, 32));
            btnPreview.Click += delegate { CommitAndClose(ExportActionKind.PrintPreview); };

            Button btnCancel = new Button
            {
                Text = "Annuler",
                Location = new Point(364, 42),
                Size = new Size(120, 32),
                FlatStyle = FlatStyle.Flat,
                BackColor = darkMode ? Color.FromArgb(52, 58, 70) : Color.FromArgb(238, 241, 246),
                ForeColor = fg,
                DialogResult = DialogResult.Cancel
            };
            btnCancel.FlatAppearance.BorderSize = 0;

            btnBar.Controls.AddRange(new Control[] { btnPdf, btnExcel, btnCsv, btnPreview, btnCancel });
            Controls.Add(btnBar);

            CancelButton = btnCancel;
        }

        private TextBox AddLabeledField(string label, string value, ref int y, Color inputBg, Color fg)
        {
            Label lbl = new Label
            {
                Text = label,
                Location = new Point(18, y + 3),
                Size = new Size(210, 22),
                ForeColor = fg
            };
            TextBox tb = new TextBox
            {
                Text = value ?? string.Empty,
                Location = new Point(232, y),
                Size = new Size(270, 24),
                BackColor = inputBg,
                ForeColor = fg
            };
            Controls.Add(lbl);
            Controls.Add(tb);
            y += 32;
            return tb;
        }

        private static Button MakeActionButton(string text, Color backColor, Point loc, Size size)
        {
            Button b = new Button
            {
                Text = text,
                Location = loc,
                Size = size,
                FlatStyle = FlatStyle.Flat,
                BackColor = backColor,
                ForeColor = Color.White,
                Font = new Font("Segoe UI", 9.2f, FontStyle.Bold),
                Cursor = Cursors.Hand
            };
            b.FlatAppearance.BorderSize = 0;
            return b;
        }

        private void CommitAndClose(ExportActionKind kind)
        {
            Options.Titre = txtTitre.Text.Trim();
            Options.DirectionRegionale = txtDrt.Text.Trim();
            Options.PosteComptable = txtPoste.Text.Trim();
            Options.Ordonnateur = txtOrd.Text.Trim();
            Options.IncludeTotals = chkTotals.Checked;
            Options.IncludeObservations = chkObs.Checked;
            ChosenAction = kind;
            DialogResult = DialogResult.OK;
            Close();
        }
    }
}
