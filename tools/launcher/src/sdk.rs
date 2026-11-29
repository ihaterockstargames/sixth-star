//! NVIDIA's and AMD's own files for DLSS and FSR 3 frame generation, fetched
//! when the user asks (a button), from the vendors' own GitHub releases, at
//! the versions the runtime was made for, and kept only when Windows finds
//! the vendor's signature on them. Nothing of theirs is in this repository.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sdk {
    /// NVIDIA Streamline: DLSS upscaling and frame generation.
    Streamline,
    /// AMD FidelityFX: FSR 3 frame generation.
    FidelityFx,
}

/// The Streamline release the runtime's Streamline interface follows.
const STREAMLINE: &str = "v2.14.16";
/// The FidelityFX SDK release whose signed DLLs the runtime loads.
const FIDELITYFX: &str = "v2.4.0";

impl Sdk {
    pub fn name(self) -> &'static str {
        match self {
            Sdk::Streamline => "NVIDIA Streamline",
            Sdk::FidelityFx => "AMD FidelityFX",
        }
    }
}

/// A path for a PowerShell single-quoted string.
fn quoted(p: &Path) -> String {
    format!("'{}'", p.display().to_string().replace('\'', "''"))
}

/// Downloads `sdk` into `to` and gives the folder the runtime is to be
/// pointed at.
pub fn fetch(sdk: Sdk, to: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(to).map_err(|e| format!("making {}: {e}", to.display()))?;
    let (script, dir) = match sdk {
        Sdk::Streamline => {
            let folder = to.join(format!("streamline-sdk-{STREAMLINE}"));
            let zip = to.join(format!("streamline-sdk-{STREAMLINE}.zip"));
            let bin = folder.join("bin").join("x64");
            let script = format!(
                "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
                 Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/NVIDIA-RTX/Streamline/releases/download/{STREAMLINE}/streamline-sdk-{STREAMLINE}.zip' -OutFile {zip}; \
                 Expand-Archive -Force -LiteralPath {zip} -DestinationPath {folder}; Remove-Item -LiteralPath {zip}; \
                 foreach ($f in 'sl.interposer.dll','sl.dlss.dll','nvngx_dlss.dll') {{ \
                   $s = Get-AuthenticodeSignature -LiteralPath (Join-Path {bin} $f); \
                   if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notmatch 'NVIDIA') {{ Remove-Item -Recurse -Force -LiteralPath {folder}; throw \"$f is not signed by NVIDIA\" }} }}",
                zip = quoted(&zip),
                folder = quoted(&folder),
                bin = quoted(&bin),
            );
            (script, bin)
        }
        Sdk::FidelityFx => {
            let folder = to.join(format!("fidelityfx-{FIDELITYFX}"));
            let script = format!(
                "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; \
                 New-Item -ItemType Directory -Force -Path {folder} | Out-Null; \
                 foreach ($f in 'amd_fidelityfx_loader_dx12.dll','amd_fidelityfx_framegeneration_dx12.dll') {{ \
                   $out = Join-Path {folder} $f; \
                   Invoke-WebRequest -UseBasicParsing -Uri ('https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/{FIDELITYFX}/Kits/FidelityFX/signedbin/' + $f) -OutFile $out; \
                   $s = Get-AuthenticodeSignature -LiteralPath $out; \
                   if ($s.Status -ne 'Valid' -or $s.SignerCertificate.Subject -notmatch 'Advanced Micro Devices') {{ Remove-Item -Recurse -Force -LiteralPath {folder}; throw \"$f is not signed by AMD\" }} }}",
                folder = quoted(&folder),
            );
            (script, folder)
        }
    };
    let mut command = std::process::Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let out = command.output().map_err(|e| format!("PowerShell could not start: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        let line = said.lines().find(|l| !l.trim().is_empty()).unwrap_or("the download failed").trim();
        return Err(line.to_owned());
    }
    Ok(dir)
}

#[cfg(test)]
mod tests {
    #[test]
    fn paths_with_quotes_are_quoted_for_powershell() {
        assert_eq!(super::quoted(std::path::Path::new(r"C:\a'b")), r"'C:\a''b'");
    }

    /// The download itself, from AMD's GitHub (30 MB): `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn fetches_and_checks_fidelityfx() {
        let to = std::env::temp_dir().join("sixth-star-sdk-test");
        let dir = super::fetch(super::Sdk::FidelityFx, &to).unwrap();
        assert!(dir.join("amd_fidelityfx_framegeneration_dx12.dll").is_file());
        let _ = std::fs::remove_dir_all(&to);
    }
}
