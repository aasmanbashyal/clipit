# Windows Sandbox checks

Test the portable executable, installer and MSIX package on a clean
Windows desktop with networking, clipboard sharing and vGPU disabled.
Use Windows 11 Pro or Enterprise with Windows Sandbox enabled. The MSIX
checks need the Windows SDK's `signtool.exe`. The temporary signing
certificate is trusted only inside the sandbox.

From the repository root, supply either a GitHub Actions run ID (requires
`gh`) or a folder containing the extracted Windows artifacts.

```powershell
.\tests\windows\run.ps1 -RunId 123456789
.\tests\windows\run.ps1 -Artifacts D:\ci-artifacts -Only rec -NoSign
```

The expected directories are `clipit-windows-x86_64`,
`clipit-windows-installer` and `clipit-windows-msix`.

- `-Only` runs a single group. See [run.ps1](run.ps1) for the group names.
- `-Old` and `-OldMsix` add upgrade checks using prior Clipit packages.
- `-QrPng` supplies a QR image encoding `https://github.com/aasmanbashyal/clipit`.
- `-NoLaunch` prepares the sandbox without starting it.

Read `%TEMP%\clipit-sandbox\out\results.txt` after `DONE` appears.
The harness replaces its work directory on each run. If you override
`-Work`, use a dedicated scratch directory.
