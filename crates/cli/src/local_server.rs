//! User-invoked foreground launcher. Never callable from the web API or from
//! a project task. No model discovery, shell, download, provider or profile IO.
use crate::{Error, Result, args::LocalServer};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const BAD_PATH: Error =
    Error::Usage("Güvendiğin llama-server ve GGUF dosyalarının tam yerel yollarını gir.");
fn regular(path: &Path) -> Result<PathBuf> {
    if !path.is_absolute() || !fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return Err(BAD_PATH);
    }
    let path = path.canonicalize().map_err(|_| BAD_PATH)?;
    if !path.is_file() {
        return Err(BAD_PATH);
    }
    Ok(path)
}
impl LocalServer {
    pub(crate) fn validate(&self) -> Result {
        if !self
            .alias
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
            || self.alias.len() > 96
            || !self
                .alias
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || !(1024..=65535).contains(&self.port)
            || !(2..=3600).contains(&self.idle)
            || !matches!(self.context, 512 | 1024 | 2048 | 4096 | 8192)
            || !matches!(self.kind.as_str(), "chat" | "bge_m3" | "qwen3")
        {
            return Err(Error::Usage(
                "Model adı, tür, 1024–65535 portu, 512–8192 bağlamı veya 2–3600 saniye uyku süresini kontrol et.",
            ));
        }
        Ok(())
    }

    fn command(&self) -> Result<Command> {
        self.validate()?;
        let exe = regular(&self.server)?;
        let model = regular(&self.model)?;
        let name = if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        };
        if exe.file_name().and_then(|x| x.to_str()) != Some(name)
            || !model
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
        {
            return Err(BAD_PATH);
        }
        let mut magic = [0u8; 4];
        fs::File::open(&model)?
            .read_exact(&mut magic)
            .map_err(|_| BAD_PATH)?;
        if &magic != b"GGUF" {
            return Err(BAD_PATH);
        }
        let mut child = Command::new(&exe);
        child
            .env_clear()
            .current_dir(exe.parent().ok_or(BAD_PATH)?)
            .stdin(Stdio::null());
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            child.env("SystemRoot", root);
        }
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        child
            .env("MALLOC_TRIM_THRESHOLD_", "131072")
            .env("MALLOC_MMAP_THRESHOLD_", "131072")
            .env("MALLOC_ARENA_MAX", "2");
        child
            .args([
                "--offline",
                "--no-ui",
                "--no-ui-mcp-proxy",
                "--no-agent",
                "--no-slots",
                "--no-cache-prompt",
                "--cache-ram",
                "0",
                "--log-disable",
                "--no-context-shift",
                "--threads-http",
                "2",
                "-t",
                "2",
                "-np",
                "1",
                "-ngl",
                "0",
                "--host",
                "127.0.0.1",
            ])
            .arg("--port")
            .arg(self.port.to_string())
            .arg("--sleep-idle-seconds")
            .arg(self.idle.to_string())
            .arg("--model")
            .arg(&model)
            .arg("--alias")
            .arg(&self.alias)
            .arg("-c")
            .arg(self.context.to_string());
        if self.kind == "chat" {
            child.args(["-b", "128", "-ub", "128"]);
        } else {
            let pool = if self.kind == "qwen3" { "last" } else { "cls" };
            child.args(["--embedding", "--pooling", pool, "-b", "512", "-ub", "512"]);
        }
        Ok(child)
    }

    pub(crate) fn run(&self) -> Result {
        let mut child = self.command()?;
        let failed = Error::Unavailable(
            "Yerel sunucu çalıştırılamadı. Dosyaları ve llama.cpp sürümünü kontrol et.",
        );
        eprintln!(
            "{} · 127.0.0.1:{} · {} saniye sonra uyku · Ctrl+C ile durdur",
            self.alias, self.port, self.idle
        );
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // Replace this process. No resident launcher or shell on Unix.
            let _ = child.exec();
            Err(failed)
        }
        #[cfg(not(unix))]
        if child.status().map_err(|_| Error::Io)?.success() {
            Ok(())
        } else {
            Err(failed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, LocalServer) {
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join(if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        });
        let model = dir.path().join("example weights.gguf");
        fs::write(&server, []).unwrap();
        fs::write(&model, b"GGUF").unwrap();
        (
            dir,
            LocalServer {
                server,
                model,
                alias: "my-model".into(),
                kind: "chat".into(),
                port: 8082,
                idle: 15,
                context: 1024,
            },
        )
    }
    #[test]
    fn strict_flags_no_secrets_no_custom_host() {
        let (_dir, mut s) = setup();
        for kind in ["chat", "qwen3", "bge_m3"] {
            s.kind = kind.into();
            let cmd = s.command().unwrap();
            let args: Vec<_> = cmd.get_args().map(|a| a.to_string_lossy()).collect();
            assert!(args.windows(2).any(|v| v == ["--host", "127.0.0.1"]));
            assert!(args.iter().any(|v| v == "--offline"));
            assert_eq!(args.iter().any(|v| v == "--embedding"), kind != "chat");
            assert!(
                cmd.get_envs()
                    .all(|(k, _)| k.to_string_lossy().starts_with("MALLOC_") || k == "SystemRoot")
            );
        }
        for bad in ["", "--help", "a b", "A;B", "$(cmd)"] {
            s.alias = bad.into();
            assert!(s.validate().is_err());
        }
    }
    #[test]
    fn rejects_other_executables_and_wrong_weights() {
        let (_dir, mut s) = setup();
        fs::write(&s.model, b"text").unwrap();
        assert!(s.command().is_err());
        fs::write(&s.model, b"GGUF").unwrap();
        s.server = s.model.clone();
        assert!(s.command().is_err());
        s.idle = 0;
        assert!(s.validate().is_err());
        s.idle = 3;
        s.port = 80;
        assert!(s.validate().is_err());
    }
}
