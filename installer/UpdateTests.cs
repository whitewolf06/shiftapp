using System;
using System.IO;

internal static class UpdateTests
{
    private static void Reject(Action action)
    {
        try { action(); }
        catch (InvalidDataException) { return; }
        throw new Exception("Invalid release accepted");
    }

    private static void Verify(CheckUpdate.Asset asset)
    {
        using (var input = new MemoryStream(new byte[] { 97, 98, 99 }))
        using (var output = new MemoryStream())
            CheckUpdate.Verify(input, output, asset);
    }

    public static void Main()
    {
        var asset = new CheckUpdate.Asset {
            name = "ShiftApp-0.20.0-Setup-x64.exe",
            browser_download_url = "https://github.com/whitewolf06/shiftapp/releases/download/v0.20.0/ShiftApp-0.20.0-Setup-x64.exe",
            size = 3, digest = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        };
        var release = new CheckUpdate.Release { tag_name = "v0.20.0", assets = new[] { asset } };
        var list = new[] { release };
        var current = new Version("0.20.0");
        var old = new Version("0.19.1");
        Version next;
        if (CheckUpdate.Select(list, old, out next) != asset || next != current) throw new Exception("Update missed");
        if (CheckUpdate.Select(list, current, out next) != null) throw new Exception("Reinstall offered");
        release.draft = true;
        if (CheckUpdate.Select(list, old, out next) != null) throw new Exception("Draft offered");
        release.draft = false;
        asset.browser_download_url = "https://example.org/file.exe";
        Reject(() => CheckUpdate.Select(list, old, out next));
        Verify(asset);
        asset.size = 4;
        Reject(() => Verify(asset));
        asset.size = 2;
        Reject(() => Verify(asset));
        asset.size = 3;
        asset.digest = "sha256:" + new string('0', 64);
        Reject(() => Verify(asset));
        Console.WriteLine("OK: update selection, URL, size and SHA-256");
    }
}
