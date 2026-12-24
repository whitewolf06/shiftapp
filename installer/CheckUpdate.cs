// Windows .NET Framework. Runs only from the Start menu, never on a timer.
using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using System.Windows.Forms;

internal static class CheckUpdate
{
    private const string Releases = "https://github.com/whitewolf06/shiftapp/releases";
    private const string Api = "https://api.github.com/repos/whitewolf06/shiftapp/releases?per_page=30";
    public class Asset
    {
        public string name { get; set; }
        public string browser_download_url { get; set; }
        public string digest { get; set; }
        public long size { get; set; }
    }
    public class Release
    {
        public bool draft { get; set; }
        public string tag_name { get; set; }
        public Asset[] assets { get; set; }
    }

    internal static Asset Select(Release[] releases, Version installed, out Version newest)
    {
        newest = installed;
        Asset found = null;
        foreach (Release release in releases)
        {
            if (release.draft || !Regex.IsMatch(release.tag_name ?? "", @"^v\d+\.\d+\.\d+\z"))
                continue;
            Version v;
            if (!Version.TryParse(release.tag_name.Substring(1), out v) || v <= newest)
                continue;
            string name = "ShiftApp-" + v + "-Setup-x64.exe";
            foreach (Asset asset in release.assets ?? new Asset[0])
            {
                if (asset.name != name) continue;
                string url = Releases + "/download/v" + v + "/" + name;
                if (asset.browser_download_url != url || asset.size <= 0 || asset.size > 150 * 1024 * 1024 ||
                    !Regex.IsMatch(asset.digest ?? "", @"^sha256:[a-fA-F0-9]{64}\z"))
                    throw new InvalidDataException();
                newest = v;
                found = asset;
            }
        }
        return found;
    }

    private static HttpWebResponse Open(string url)
    {
        var req = (HttpWebRequest)WebRequest.Create(url);
        req.UserAgent = "ShiftApp-Update";
        req.Timeout = req.ReadWriteTimeout = 30000;
        var response = (HttpWebResponse)req.GetResponse();
        if (response.ResponseUri.Scheme != "https") {
            response.Dispose();
            throw new InvalidDataException();
        }
        return response;
    }

    internal static void Verify(Stream input, Stream target, Asset asset)
    {
        var buffer = new byte[65536];
        int count;
        while ((count = input.Read(buffer, 0, buffer.Length)) > 0) {
            if (target.Position + count > asset.size) throw new InvalidDataException();
            target.Write(buffer, 0, count);
        }
        if (target.Length != asset.size) throw new InvalidDataException();
        target.Position = 0;
        using (var sha = SHA256.Create()) {
            string digest = "sha256:" + BitConverter.ToString(sha.ComputeHash(target)).Replace("-", "");
            if (!String.Equals(digest, asset.digest, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException();
        }
    }

    private static bool Ask(string message)
    {
        return MessageBox.Show(message, "ShiftApp", MessageBoxButtons.YesNo, MessageBoxIcon.Question,
            MessageBoxDefaultButton.Button2) == DialogResult.Yes;
    }

    [STAThread]
    public static int Main(string[] args)
    {
        bool probe = args.Length == 1 && args[0] == "--check-only";
        Application.EnableVisualStyles();
        try {
            ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12;
            var version = Assembly.GetExecutingAssembly().GetName().Version;
            var current = new Version(version.Major, version.Minor, version.Build);
            Release[] releases;
            using (var response = Open(Api))
            using (var reader = new StreamReader(response.GetResponseStream()))
                releases = new JavaScriptSerializer().Deserialize<Release[]>(reader.ReadToEnd());
            Version newest;
            Asset asset = Select(releases, current, out newest);
            if (probe) return asset == null ? 0 : 10;
            if (asset == null) {
                MessageBox.Show("Установлена версия " + current + ". Новых сборок нет.", "ShiftApp");
                return 0;
            }
            if (!Ask("Установлена версия " + current + ". На GitHub доступна " + newest +
                ". Скачать установщик и запустить его после проверки SHA-256?")) return 0;
            string folder = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "ShiftApp", "Updates");
            Directory.CreateDirectory(folder);
            string path = Path.Combine(folder, asset.name);
            string temp = path + "." + Guid.NewGuid().ToString("N");
            try {
                using (var response = Open(asset.browser_download_url))
                using (var file = new FileStream(temp, FileMode.CreateNew, FileAccess.ReadWrite, FileShare.None))
                    Verify(response.GetResponseStream(), file, asset);
                if (File.Exists(path)) File.Delete(path);
                File.Move(temp, path);
                Process.Start(new ProcessStartInfo(path) { UseShellExecute = true, WorkingDirectory = folder });
            } finally {
                if (File.Exists(temp)) File.Delete(temp);
            }
            return 0;
        } catch (Exception) {
            if (!probe && Ask("Не удалось получить или проверить обновление. Открыть страницу релизов на GitHub?"))
                Process.Start(Releases);
            return 1;
        }
    }
}
