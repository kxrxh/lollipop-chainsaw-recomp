use crate::files;
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallStep {
    GameTools = 1,
    GameFiles,
    BuildTools,
    BuildGame,
    Shaders,
}

impl InstallStep {
    pub const COUNT: u8 = Self::Shaders as u8;
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub step: Option<InstallStep>,
    pub activity: String,
    pub status: String,
    pub percent: i32,
}
pub type Reporter = Arc<dyn Fn(Progress) + Send + Sync>;
pub struct Package {
    pub name: &'static str,
    pub url: &'static str,
    pub hash: &'static str,
    pub file: &'static str,
}
pub struct Tools {
    pub report: Reporter,
    step: Option<InstallStep>,
    pub env: BTreeMap<OsString, OsString>,
    log: Arc<Mutex<fs::File>>,
}
impl Tools {
    pub fn new(report: Reporter, log: &Path) -> Result<Self> {
        files::atomic_write(log, b"")?;
        Ok(Self {
            report,
            step: None,
            env: BTreeMap::new(),
            log: Arc::new(Mutex::new(fs::OpenOptions::new().append(true).open(log)?)),
        })
    }
    // A tool can send many updates. Keep the installation step on every one,
    // including the messages from its stdout and stderr readers.
    pub(crate) fn begin_step(&mut self, step: InstallStep, activity: &str, description: &str) {
        self.step = Some(step);
        let status = format!(
            "Step {} of {} / {description}",
            step as u8,
            InstallStep::COUNT
        );
        self.report(activity, &status, -1);
    }

    pub fn report(&self, activity: &str, status: &str, percent: i32) {
        (self.report)(Progress {
            step: self.step,
            activity: activity.into(),
            status: status.into(),
            percent,
        });
    }
    pub(crate) fn log(&self, line: &str) -> Result<()> {
        let mut log = self
            .log
            .lock()
            .map_err(|_| anyhow::anyhow!("The setup log is unavailable."))?;
        writeln!(log, "{line}")?;
        log.flush()?;
        Ok(())
    }
    pub fn run(
        &self,
        program: &Path,
        directory: &Path,
        args: &[String],
        activity: &str,
    ) -> Result<String> {
        self.run_polled(program, directory, args, activity, true, || Ok(()))
    }
    pub fn run_polled(
        &self,
        program: &Path,
        directory: &Path,
        args: &[String],
        activity: &str,
        report_output: bool,
        mut poll: impl FnMut() -> Result<()>,
    ) -> Result<String> {
        self.log(&format!("{} {args:?}", program.display()))?;
        if report_output {
            self.report(activity, "Waiting for tool output...", -1);
        }
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(directory)
            .envs(&self.env)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .spawn()
            .with_context(|| format!("Could not start {}", program.display()))?;
        let stdout = child.stdout.take().context("Missing process output")?;
        let stderr = child.stderr.take().context("Missing process errors")?;
        let (status, output) = std::thread::scope(|scope| -> Result<_> {
            let consume = |input: Box<dyn Read + Send>| -> Result<String> {
                let mut output = String::new();
                let mut input = BufReader::new(input);
                let mut bytes = Vec::new();
                loop {
                    bytes.clear();
                    if input.read_until(b'\n', &mut bytes)? == 0 {
                        break;
                    }
                    let decoded = String::from_utf8_lossy(&bytes);
                    let line = decoded.trim_end_matches(['\r', '\n']);
                    self.log(line)?;
                    if output.len() < 4 * 1024 * 1024 {
                        output.push_str(line);
                        output.push('\n');
                    }
                    let percent = line
                        .strip_prefix('[')
                        .and_then(|s| s.split_once(']'))
                        .and_then(|(s, _)| s.split_once('/'))
                        .and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?)))
                        .filter(|(_, b)| *b > 0)
                        .map(|(a, b)| (100 * a / b).min(100) as i32)
                        .unwrap_or(-1);
                    if report_output {
                        self.report(activity, line, percent);
                    }
                }
                Ok(output)
            };
            let out = scope.spawn(move || consume(Box::new(stdout)));
            let err = scope.spawn(move || consume(Box::new(stderr)));
            let status = loop {
                if let Err(error) = poll() {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(error);
                }
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                std::thread::sleep(Duration::from_millis(100));
            };
            let output = out
                .join()
                .map_err(|_| anyhow::anyhow!("Could not read tool output."))??
                + &err
                    .join()
                    .map_err(|_| anyhow::anyhow!("Could not read tool errors."))??;
            Ok((status, output))
        })?;
        ensure!(
            status.success(),
            "{} failed (code {}). Open the setup log for details, then retry.",
            program.display(),
            status.code().unwrap_or(-1)
        );
        Ok(output.trim().into())
    }
    pub fn download(&self, url: &str, path: &Path, name: &str) -> Result<()> {
        files::no_links(path)?;
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(25))
            .timeout(Duration::from_secs(30))
            .user_agent("LollipopChainsawRecomp-Launcher")
            .build()?;
        let mut offset = fs::metadata(path).map_or(0, |m| m.len());
        let mut full_size = None;
        loop {
            let mut request = client.get(url);
            if offset > 0 {
                request = request.header("Range", format!("bytes={offset}-"));
            }
            let mut response = request.send()?;
            if response.status() == reqwest::StatusCode::RANGE_NOT_SATISFIABLE
                && offset > 0
                && full_size.is_none()
            {
                offset = 0;
                continue;
            }
            let segment_end = if response.status() == reqwest::StatusCode::PARTIAL_CONTENT {
                let range = response
                    .headers()
                    .get("Content-Range")
                    .and_then(|v| v.to_str().ok())
                    .context("The download server returned an invalid resume range.")?;
                let range = range
                    .strip_prefix("bytes ")
                    .and_then(|r| r.split_once('/'))
                    .context("Invalid download range")?;
                let (start, end) = range.0.split_once('-').context("Invalid download range")?;
                let start: u64 = start.parse()?;
                let end: u64 = end.parse()?;
                let total: u64 = range.1.parse()?;
                ensure!(
                    start == offset
                        && end >= start
                        && end < total
                        && full_size.is_none_or(|size| size == total)
                        && response.content_length() == Some(end - start + 1),
                    "The download server returned an invalid resume range."
                );
                full_size = Some(total);
                Some(end + 1)
            } else if response.status() == reqwest::StatusCode::OK {
                offset = 0;
                full_size = response.content_length();
                full_size
            } else {
                response.error_for_status()?;
                bail!("Unexpected download response.");
            };
            let mut output = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .append(offset > 0)
                .truncate(offset == 0)
                .open(path)?;
            let watch = Instant::now();
            let mut last = Instant::now();
            let mut received = offset;
            let mut buffer = [0; 65536];
            loop {
                let count = response.read(&mut buffer)?;
                if count == 0 {
                    break;
                }
                output.write_all(&buffer[..count])?;
                received += count as u64;
                if last.elapsed() < Duration::from_millis(200) && Some(received) != full_size {
                    continue;
                }
                last = Instant::now();
                let status = format!(
                    "{:.1} MiB{}  |  {:.1} MiB/s",
                    received as f64 / 1048576.0,
                    full_size
                        .map(|n| format!(" / {:.1} MiB", n as f64 / 1048576.0))
                        .unwrap_or_default(),
                    (received - offset) as f64 / watch.elapsed().as_secs_f64().max(0.1) / 1048576.0
                );
                self.report(
                    &format!("Downloading {name}"),
                    &status,
                    full_size
                        .filter(|n| *n > 0)
                        .map_or(-1, |n| (100 * received / n).min(100) as i32),
                );
            }
            ensure!(
                segment_end.is_none_or(|n| n == received),
                "Download interrupted. Retry to resume {name}."
            );
            if full_size.is_none_or(|size| size == received) {
                return Ok(());
            }
            // A server can cap the returned range even for an open-ended request.
            offset = received;
        }
    }
    pub fn get(&self, package: &Package, cache: &Path, contents: Option<&[u8]>) -> Result<PathBuf> {
        self.get_package(
            package.name,
            package.url,
            package.hash,
            package.file,
            cache,
            contents,
        )
    }
    pub fn get_package(
        &self,
        name: &str,
        url: &str,
        hash: &str,
        file: &str,
        cache: &Path,
        contents: Option<&[u8]>,
    ) -> Result<PathBuf> {
        ensure!(
            hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid package digest."
        );
        files::no_links(cache)?;
        fs::create_dir_all(cache)?;
        let relative = files::safe_relative(file)?;
        let folder = cache.join(format!("{name}-{}", &hash[..12]));
        let program = folder.join(&relative);
        files::no_links(&program)?;
        let direct = url.ends_with(".exe")
            || (name == "Launcher" && url.ends_with(crate::releases::LAUNCHER_ASSET));
        if program.is_file() && (!direct || files::hash_file(&program)? == hash) {
            self.report(name, "Using cached tools", 100);
            return Ok(program);
        }
        let stage = tempfile::tempdir_in(cache)?;
        let download = folder.with_extension("download");
        if let Some(bytes) = contents {
            files::atomic_write(&download, bytes)?;
        } else if !download.is_file() || files::hash_file(&download)? != hash {
            self.download(url, &download, name)?;
        }
        self.report(&format!("Verifying {name}"), "Checking SHA-256", -1);
        if files::hash_file(&download)? != hash {
            fs::remove_file(&download)?;
            bail!("The {name} download failed its integrity check.");
        }
        self.report(
            &format!("Unpacking {name}"),
            "Extracting verified download",
            -1,
        );
        if direct {
            fs::copy(&download, stage.path().join(&relative))?;
        } else if [".zip", ".vsix", ".nupkg"]
            .iter()
            .any(|ext| url.ends_with(ext))
        {
            files::extract_zip_reader(fs::File::open(&download)?, stage.path())?;
        } else if url.ends_with(".tar.gz") {
            files::extract_tar_gz(&download, stage.path())?;
        } else {
            bail!("Unsupported package format: {name}");
        }
        ensure!(
            stage.path().join(&relative).is_file(),
            "The {name} download is incomplete."
        );
        if folder.exists() {
            fs::rename(
                &folder,
                cache.join(format!("incomplete-{}", uuid::Uuid::new_v4().simple())),
            )?;
        }
        files::move_directory(stage.path(), &folder)?;
        fs::remove_file(download)?;
        Ok(program)
    }
}
