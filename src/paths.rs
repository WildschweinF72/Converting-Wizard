use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use crate::target::Target;

pub fn file_name(input: &Path, target: Target) -> OsString {
    let stem = input
        .file_stem()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| OsStr::new("output"));
    let mut name = stem.to_os_string();
    name.push(".");
    name.push(target.extension());
    name
}

pub fn resolve(input: &Path, folder: Option<&Path>, target: Target, multiple: bool) -> PathBuf {
    match folder {
        Some(folder) if multiple || is_folder(folder) => folder.join(file_name(input, target)),
        Some(file) => file.to_path_buf(),
        None => input.with_extension(target.extension()),
    }
}

fn is_folder(path: &Path) -> bool {
    if path.is_dir() || path.extension().is_none() {
        return true;
    }
    let text = path.as_os_str().to_string_lossy();
    text.ends_with('\\') || text.ends_with('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_outputs_after_the_input() {
        assert_eq!(
            resolve(Path::new("a.mov"), None, Target::Mp4, false),
            Path::new("a.mp4")
        );
        assert_eq!(
            resolve(Path::new("media/a.mov"), None, Target::Wav, false),
            Path::new("media/a.wav")
        );
    }

    #[test]
    fn treats_a_destination_without_extension_as_a_folder() {
        let output = resolve(
            Path::new("a.mov"),
            Some(Path::new("out")),
            Target::Jpg,
            false,
        );
        assert_eq!(output, Path::new("out/a.jpg"));
        let trailing = resolve(
            Path::new("a.mov"),
            Some(Path::new("out/")),
            Target::Mp3,
            false,
        );
        assert_eq!(trailing, Path::new("out/a.mp3"));
    }

    #[test]
    fn keeps_an_explicit_file_for_one_input() {
        let output = resolve(
            Path::new("a.mov"),
            Some(Path::new("final.mp4")),
            Target::Webm,
            false,
        );
        assert_eq!(output, Path::new("final.mp4"));
    }

    #[test]
    fn always_appends_the_target_extension() {
        assert_eq!(file_name(Path::new("photo.jpeg"), Target::Png), "photo.png");
        assert_eq!(
            file_name(Path::new("no_extension"), Target::Gif),
            "no_extension.gif"
        );
    }
}
