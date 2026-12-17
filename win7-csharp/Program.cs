using System;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace AppControleWin7
{
    internal static class Program
    {
        [DllImport("user32.dll")]
        private static extern bool SetProcessDPIAware();

        [STAThread]
        private static void Main(string[] args)
        {
            try
            {
                if (Environment.OSVersion.Version.Major >= 6)
                    SetProcessDPIAware();
            }
            catch { }

            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);

            string initialFile = (args != null && args.Length > 0) ? args[0] : null;
            Application.Run(new MainForm(initialFile));
        }
    }
}
