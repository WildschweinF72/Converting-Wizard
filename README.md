# Converting Wizard

Offline converter for images, audio and video on Windows. Drop files in, pick a format, press `Convert`. ffmpeg does the work and nothing leaves the machine.

## Use

1. Drop files or whole folders on the window, or click the drop area.
2. Pick the format and the quality.
3. Press `Convert`, `open folder` shows the result.

Results are written next to the source file, or into the folder you pick.

## Install

`Converting-Wizard-<version>-Setup.exe` from the [releases](https://github.com/WildschweinF72/Converting-Wizard/releases) installs the app with a bundled `ffmpeg.exe`.

`converting-wizard-<version>-win64-portable.zip` is the same without an installer.

The releases also carry `converting-wizard-<version>-linux.tar.gz`, `-macos-arm64.tar.gz` and `-macos-x64.tar.gz`. They contain the app only, so `ffmpeg` has to be installed and on `PATH` or in `FFMPEG_PATH`. The Linux window needs the usual winit libraries (`libxkbcommon`, `libwayland`, `libx11`, `libgl1`), and the macOS binaries are unsigned.

## Formats

Input: every image, audio and video file the bundled ffmpeg can read.

Output: `png jpg webp avif bmp tiff gif mp3 m4a ogg opus flac wav mp4 mkv webm mov avi`

`100` is the best quality, `0` the smallest file. Video to a still image takes the first frame.

## License

MIT
