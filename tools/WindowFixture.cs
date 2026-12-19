using System.Windows.Forms;
class WindowFixture {
    [System.STAThread]
    static void Main(string[] args) {
        var window = new Form { Text = "Dirizher QA", Width = 180, Height = 110 };
        if (args.Length != 0 && args[0] == "save")
            window.FormClosing += (sender, e) => { e.Cancel = true; };
        Application.Run(window);
    }
}
