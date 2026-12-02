use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use crate::target::{Kind, Target};

pub struct Tool {
    path: PathBuf,
}

pub struct Conversion {
    pub input: PathBuf,
    pub output: PathBuf,
    pub target: Target,
    pub source: Option<Kind>,
    pub quality: u8,
}

pub enum Status {
    Done { bytes: u64, seconds: f64 },
    Skipped(String),
    Failed(String),
}

impl Tool {
    pub fn find() -> Result<Tool, String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(path) = std::env::var_os("FFMPEG_PATH") {
            candidates.push(path.into());
        }
        if let Ok(current) = std::env::current_exe() {
            if let Some(folder) = current.parent() {
                candidates.push(folder.join("ffmpeg.exe"));
                candidates.push(folder.join("ffmpeg"));
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            for folder in std::env::split_paths(&path) {
                candidates.push(folder.join("ffmpeg.exe"));
                candidates.push(folder.join("ffmpeg"));
            }
        }
        for path in candidates {
            if path.is_file() {
                return Ok(Tool { path });
            }
        }
        Err("ffmpeg not found, put ffmpeg.exe next to the app or set FFMPEG_PATH".to_string())
    }
}

pub fn convert(tool: &Tool, item: &Conversion, force: bool) -> Status {
    if !item.input.is_file() {
        return Status::Failed("input file is gone".to_string());
    }
    if item.output.exists() && !force {
        return Status::Skipped("target already exists".to_string());
    }
    if let Some(folder) = item.output.parent() {
        if !folder.as_os_str().is_empty() && !folder.is_dir() {
            if let Err(error) = std::fs::create_dir_all(folder) {
                return Status::Failed(format!("cannot create {}: {error}", folder.display()));
            }
        }
    }
    let temporary = temporary_path(&item.output, item.target.extension());
    let started = Instant::now();
    let finished = Command::new(&tool.path)
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-y")
        .arg("-i")
        .arg(&item.input)
        .args(mapping(item))
        .args(item.target.encode_args(item.quality))
        .arg(&temporary)
        .stdin(Stdio::null())
        .output();
    let output = match finished {
        Ok(output) => output,
        Err(error) => return Status::Failed(format!("cannot start ffmpeg: {error}")),
    };
    if !output.status.success() {
        let _ = std::fs::remove_file(&temporary);
        let message = String::from_utf8_lossy(&output.stderr);
        let message = message
            .lines()
            .last()
            .unwrap_or("ffmpeg failed")
            .trim()
            .to_string();
        return Status::Failed(if message.is_empty() {
            "ffmpeg failed".to_string()
        } else {
            message
        });
    }
    if !temporary.is_file() {
        return Status::Failed("ffmpeg produced no output".to_string());
    }
    let bytes = std::fs::metadata(&temporary)
        .map(|data| data.len())
        .unwrap_or(0);
    if item.output.exists() && std::fs::remove_file(&item.output).is_err() {
        return Status::Failed(format!("cannot replace {}", item.output.display()));
    }
    if let Err(error) = std::fs::rename(&temporary, &item.output) {
        return Status::Failed(format!("cannot write {}: {error}", item.output.display()));
    }
    Status::Done {
        bytes,
        seconds: started.elapsed().as_secs_f64(),
    }
}

pub const THUMB: usize = 96;

pub fn thumbnail(tool: &Tool, input: &Path) -> Option<Vec<u8>> {
    let filter = format!(
        "scale={THUMB}:{THUMB}:force_original_aspect_ratio=decrease,pad={THUMB}:{THUMB}:-1:-1:color=0x00000000"
    );
    let output = Command::new(&tool.path)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"])
        .arg("-i")
        .arg(input)
        .args(["-frames:v", "1"])
        .arg("-vf")
        .arg(filter)
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.len() != THUMB * THUMB * 4 {
        return None;
    }
    Some(output.stdout)
}

const GIF: &str =
    "[0:v]fps=12,scale=480:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse";

fn mapping(item: &Conversion) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::with_capacity(8);
    if item.target == Target::Gif && item.source == Some(Kind::Video) {
        args.push("-filter_complex".into());
        args.push(GIF.into());
        return args;
    }
    let values: &[&str] = match item.target.kind() {
        Kind::Image if item.source == Some(Kind::Video) => {
            &["-map", "0:v:0", "-frames:v", "1", "-update", "1"]
        }
        Kind::Image => &["-map", "0:v:0"],
        Kind::Audio => &["-map", "0:a:0", "-vn"],
        Kind::Video => &["-map", "0:v:0", "-map", "0:a:0?", "-sn", "-dn"],
    };
    args.extend(values.iter().map(|value| OsString::from(*value)));
    args
}

fn temporary_path(output: &Path, extension: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let stem = output
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "output".to_string());
    output.with_file_name(format!(
        ".{stem}.{}.{id}.part.{extension}",
        std::process::id()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(input: PathBuf, output: PathBuf) -> Conversion {
        Conversion {
            input,
            output,
            target: Target::Mp4,
            source: Some(Kind::Video),
            quality: 80,
        }
    }

    #[test]
    fn temporary_files_keep_the_target_extension() {
        let temporary = temporary_path(Path::new("dir/clip.mp4"), "mp4");
        assert_eq!(
            temporary.extension().and_then(|value| value.to_str()),
            Some("mp4")
        );
        assert_eq!(temporary.parent(), Some(Path::new("dir")));
    }

    #[test]
    fn thumbnails_need_a_readable_source() {
        let tool = Tool {
            path: PathBuf::from("ffmpeg"),
        };
        assert!(thumbnail(&tool, Path::new("this-file-does-not-exist.png")).is_none());
    }

    #[test]
    fn missing_inputs_fail_cleanly() {
        let tool = Tool {
            path: PathBuf::from("ffmpeg"),
        };
        let item = sample(
            PathBuf::from("this-file-does-not-exist.mov"),
            PathBuf::from("never.mp4"),
        );
        assert!(
            matches!(convert(&tool, &item, true), Status::Failed(message) if message.contains("gone"))
        );
    }

    #[test]
    fn existing_targets_are_skipped_without_force() {
        let root = std::env::temp_dir().join(format!("wiz-skip-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&root);
        let input = root.join("in.png");
        let output = root.join("out.webp");
        let _ = std::fs::write(&input, b"x");
        let _ = std::fs::write(&output, b"x");
        let tool = Tool {
            path: PathBuf::from("ffmpeg"),
        };
        let item = sample(input, output);
        assert!(matches!(convert(&tool, &item, false), Status::Skipped(_)));
        let _ = std::fs::remove_dir_all(&root);
    }
}
