use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Image,
    Audio,
    Video,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Image, Kind::Audio, Kind::Video];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Image => "images",
            Kind::Audio => "audio",
            Kind::Video => "video",
        }
    }

    pub fn from_path(path: &Path) -> Option<Kind> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        let extension = extension.as_str();
        if IMAGE.contains(&extension) {
            return Some(Kind::Image);
        }
        if AUDIO.contains(&extension) {
            return Some(Kind::Audio);
        }
        if VIDEO.contains(&extension) {
            return Some(Kind::Video);
        }
        None
    }
}

const IMAGE: [&str; 20] = [
    "png", "jpg", "jpeg", "jpe", "webp", "avif", "bmp", "dib", "tif", "tiff", "gif", "heic",
    "heif", "jxl", "tga", "dds", "hdr", "exr", "ppm", "ico",
];

const AUDIO: [&str; 18] = [
    "mp3", "wav", "wave", "flac", "ogg", "oga", "opus", "m4a", "aac", "wma", "aiff", "aif", "alac",
    "ape", "mka", "ac3", "dts", "au",
];

const VIDEO: [&str; 22] = [
    "mp4", "m4v", "mkv", "mov", "qt", "avi", "webm", "wmv", "flv", "mpg", "mpeg", "ts", "m2ts",
    "mts", "3gp", "3g2", "ogv", "vob", "asf", "f4v", "rm", "rmvb",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Png,
    Jpg,
    Webp,
    Avif,
    Bmp,
    Tiff,
    Gif,
    Mp3,
    M4a,
    Ogg,
    Opus,
    Flac,
    Wav,
    Mp4,
    Mkv,
    Webm,
    Mov,
    Avi,
}

impl Target {
    pub const ALL: [Target; 18] = [
        Target::Png,
        Target::Jpg,
        Target::Webp,
        Target::Avif,
        Target::Bmp,
        Target::Tiff,
        Target::Gif,
        Target::Mp3,
        Target::M4a,
        Target::Ogg,
        Target::Opus,
        Target::Flac,
        Target::Wav,
        Target::Mp4,
        Target::Mkv,
        Target::Webm,
        Target::Mov,
        Target::Avi,
    ];

    pub fn extension(self) -> &'static str {
        match self {
            Target::Png => "png",
            Target::Jpg => "jpg",
            Target::Webp => "webp",
            Target::Avif => "avif",
            Target::Bmp => "bmp",
            Target::Tiff => "tiff",
            Target::Gif => "gif",
            Target::Mp3 => "mp3",
            Target::M4a => "m4a",
            Target::Ogg => "ogg",
            Target::Opus => "opus",
            Target::Flac => "flac",
            Target::Wav => "wav",
            Target::Mp4 => "mp4",
            Target::Mkv => "mkv",
            Target::Webm => "webm",
            Target::Mov => "mov",
            Target::Avi => "avi",
        }
    }

    pub fn kind(self) -> Kind {
        match self {
            Target::Png
            | Target::Jpg
            | Target::Webp
            | Target::Avif
            | Target::Bmp
            | Target::Tiff
            | Target::Gif => Kind::Image,
            Target::Mp3 | Target::M4a | Target::Ogg | Target::Opus | Target::Flac | Target::Wav => {
                Kind::Audio
            }
            Target::Mp4 | Target::Mkv | Target::Webm | Target::Mov | Target::Avi => Kind::Video,
        }
    }

    pub fn encode_args(self, quality: u8) -> Vec<String> {
        let mut args = Vec::with_capacity(14);
        let q = quality.min(100);
        match self {
            Target::Png => pairs(&mut args, &["-c:v", "png", "-compression_level", "9"]),
            Target::Jpg => {
                pairs(&mut args, &["-c:v", "mjpeg"]);
                pair(&mut args, "-q:v", scale(q, 31, 2));
                pairs(&mut args, &["-pix_fmt", "yuvj420p"]);
            }
            Target::Webp => {
                pairs(&mut args, &["-c:v", "libwebp"]);
                pair(&mut args, "-quality", q);
                pairs(&mut args, &["-compression_level", "6"]);
            }
            Target::Avif => {
                pairs(&mut args, &["-c:v", "libaom-av1"]);
                pair(&mut args, "-crf", scale(q, 63, 0));
                pairs(
                    &mut args,
                    &[
                        "-cpu-used",
                        "6",
                        "-still-picture",
                        "1",
                        "-pix_fmt",
                        "yuv420p",
                    ],
                );
            }
            Target::Bmp => pairs(&mut args, &["-c:v", "bmp"]),
            Target::Tiff => pairs(&mut args, &["-c:v", "tiff", "-compression_algo", "deflate"]),
            Target::Gif => pairs(&mut args, &["-c:v", "gif", "-loop", "0"]),
            Target::Mp3 => {
                pairs(&mut args, &["-c:a", "libmp3lame"]);
                pair(&mut args, "-q:a", scale(q, 9, 0));
            }
            Target::M4a => {
                pairs(&mut args, &["-c:a", "aac"]);
                pair(&mut args, "-b:a", format!("{}k", kbps(q, 96, 256)));
            }
            Target::Ogg => {
                pairs(&mut args, &["-c:a", "libvorbis"]);
                pair(&mut args, "-q:a", ((q + 5) / 10).min(10));
            }
            Target::Opus => {
                pairs(&mut args, &["-c:a", "libopus"]);
                pair(&mut args, "-b:a", format!("{}k", kbps(q, 48, 256)));
            }
            Target::Flac => pairs(&mut args, &["-c:a", "flac", "-compression_level", "8"]),
            Target::Wav => pairs(&mut args, &["-c:a", "pcm_s16le"]),
            Target::Mp4 | Target::Mkv | Target::Mov => {
                pairs(&mut args, &["-c:v", "libx264", "-preset", "medium"]);
                pair(&mut args, "-crf", scale(q, 32, 16));
                pairs(&mut args, EVEN);
                pairs(&mut args, &["-c:a", "aac", "-b:a", "160k"]);
                if self != Target::Mkv {
                    pairs(&mut args, &["-movflags", "+faststart"]);
                }
            }
            Target::Webm => {
                pairs(&mut args, &["-c:v", "libvpx-vp9"]);
                pair(&mut args, "-crf", scale(q, 45, 15));
                pairs(&mut args, &["-b:v", "0", "-row-mt", "1"]);
                pairs(&mut args, EVEN);
                pairs(&mut args, &["-c:a", "libopus", "-b:a", "128k"]);
            }
            Target::Avi => pairs(
                &mut args,
                &[
                    "-c:v",
                    "mpeg4",
                    "-q:v",
                    "4",
                    "-c:a",
                    "libmp3lame",
                    "-q:a",
                    "4",
                ],
            ),
        }
        args
    }
}

const EVEN: &[&str] = &[
    "-pix_fmt",
    "yuv420p",
    "-vf",
    "scale=trunc(iw/2)*2:trunc(ih/2)*2",
];

fn pair(args: &mut Vec<String>, flag: &str, value: impl ToString) {
    args.push(flag.to_string());
    args.push(value.to_string());
}

fn pairs(args: &mut Vec<String>, values: &[&str]) {
    args.extend(values.iter().map(|value| String::from(*value)));
}

fn scale(quality: u8, worst: i32, best: i32) -> i32 {
    let quality = quality.min(100) as i32;
    (worst - (quality * (worst - best) + 50) / 100).clamp(best, worst)
}

fn kbps(quality: u8, low: u32, high: u32) -> u32 {
    low + (high - low) * quality.min(100) as u32 / 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_source_kinds() {
        assert_eq!(Kind::from_path(Path::new("a.PNG")), Some(Kind::Image));
        assert_eq!(Kind::from_path(Path::new("b.mp4")), Some(Kind::Video));
        assert_eq!(Kind::from_path(Path::new("c.flac")), Some(Kind::Audio));
        assert_eq!(Kind::from_path(Path::new("d.txt")), None);
        assert_eq!(Kind::from_path(Path::new("e")), None);
    }

    #[test]
    fn extensions_round_trip() {
        for target in Target::ALL {
            assert_eq!(
                Kind::from_path(Path::new(&format!("x.{}", target.extension()))),
                Some(target.kind())
            );
        }
    }

    #[test]
    fn quality_stays_in_range() {
        for quality in 0..=100 {
            assert!((2..=31).contains(&scale(quality, 31, 2)));
            assert!((0..=63).contains(&scale(quality, 63, 0)));
            assert!((16..=32).contains(&scale(quality, 32, 16)));
            assert!((15..=45).contains(&scale(quality, 45, 15)));
            assert!((0..=9).contains(&scale(quality, 9, 0)));
            assert!((96..=256).contains(&kbps(quality, 96, 256)));
            assert!((48..=256).contains(&kbps(quality, 48, 256)));
        }
        assert_eq!(scale(100, 31, 2), 2);
        assert_eq!(scale(0, 31, 2), 31);
        assert_eq!(kbps(0, 96, 256), 96);
        assert_eq!(kbps(100, 96, 256), 256);
    }

    #[test]
    fn encoders_match_the_target_kind() {
        assert!(Target::Webp.encode_args(80).join(" ").contains("libwebp"));
        assert!(Target::Opus.encode_args(80).join(" ").contains("libopus"));
        let video = Target::Mp4.encode_args(80).join(" ");
        assert!(video.contains("libx264"));
        assert!(video.contains("+faststart"));
        assert!(Target::Mp3.encode_args(100).join(" ").contains("-q:a 0"));
    }
}
