use crate::tools::{InstallStep, Progress};

// RecompLauncher has one progress bar for the entire prepare command. A completed
// download or shader pass is only part of a step. Keep those counts in the text.
#[derive(Default)]
pub(super) struct Preparation {
    percent: i32,
    last: String,
}

impl Preparation {
    pub(super) fn update(&mut self, event: &Progress) -> Option<String> {
        // Only the caller knows when the marker has been written successfully.
        if matches!(
            event.activity.as_str(),
            "Installation complete" | "Needs attention"
        ) {
            return None;
        }
        let mut text = activity(event);
        let mut percent = 0;
        if let Some(step) = event.step {
            let number = step as i32;
            text = format!("Step {number}/{} · {text}", InstallStep::COUNT);
            percent = (number - 1) * 100;
            // Only the final, counted operation of each step can advance its
            // share of the bar. Other tools can each report 0 through 100.
            if matches!(
                (step, event.activity.as_str()),
                (InstallStep::BuildGame, "Building the game")
                    | (InstallStep::Shaders, "Creating graphics pipelines")
            ) {
                percent += event.percent.clamp(0, 100);
            }
            percent /= i32::from(InstallStep::COUNT);
        } else if event.activity == "Creating graphics pipelines" {
            // An up-to-date installation only refreshes its shaders.
            percent = event.percent;
        }
        self.percent = self.percent.max(percent.min(99));
        let text = text.replace(['\r', '\n'], " ");
        let line = format!("progress {} {text}", f64::from(self.percent) / 100.0);
        if line == self.last {
            return None;
        }
        self.last.clone_from(&line);
        Some(line)
    }
}

// Show the useful part of tool output. Full paths, compiler commands and
// per-file progress bars remain in the launcher's setup log.
fn activity(event: &Progress) -> String {
    let name = event.activity.as_str();
    let status = event.status.trim();
    if name == "Extracting disc" {
        let file = status
            .rsplit(['\r', '\n'])
            .next()
            .and_then(|line| line.strip_prefix("extracting "))
            .filter(|path| !path.ends_with(':'))
            .and_then(|path| path.rsplit(['/', '\\']).next())
            .map(|file| file.rsplit_once(" (").map_or(file, |(name, _)| name))
            .filter(|file| !file.is_empty());
        return match file {
            Some(file) => format!("{name} · {}", file.chars().take(48).collect::<String>()),
            None => name.into(),
        };
    }
    if name == "Building the game" {
        if let Some((count, task)) = status.strip_prefix('[').and_then(|s| s.split_once("] "))
            && event.percent >= 0
        {
            let action = if task.starts_with("Linking ") {
                "Linking"
            } else {
                "Compiling"
            };
            return format!("{action} · {count}");
        }
        return "Compiling the game".into();
    }
    if name == "Complete" {
        return "Finishing shader preparation".into();
    }
    let name = match name {
        "Disc" => "disc extractor",
        "Downloading Disc" => "Downloading disc extractor",
        "Verifying Disc" => "Verifying disc extractor",
        "Unpacking Disc" => "Unpacking disc extractor",
        name => name,
    };
    if status == "Using cached tools" {
        return format!("Using cached {name}");
    }
    if name.starts_with("Downloading ") && event.percent >= 0 {
        return format!("{name} · {}%", event.percent);
    }
    if let Some((done, total)) = status.split_once(" of ")
        && let (Ok(done), Ok(total)) = (done.parse::<u64>(), total.parse::<u64>())
        && total > 0
    {
        return format!("{name} · {done} of {total}");
    }
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::Tools;
    use std::sync::{Arc, Mutex};

    fn event(step: Option<InstallStep>, activity: &str, status: &str, percent: i32) -> Progress {
        Progress {
            step,
            activity: activity.into(),
            status: status.into(),
            percent,
        }
    }

    #[test]
    fn tool_messages_keep_their_step_and_do_not_finish_setup() {
        let temp = tempfile::tempdir().unwrap();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let received = lines.clone();
        let progress = Mutex::new(Preparation::default());
        let mut tools = Tools::new(
            Arc::new(move |p| {
                if let Some(line) = progress.lock().unwrap().update(&p) {
                    received.lock().unwrap().push(line);
                }
            }),
            &temp.path().join("log"),
        )
        .unwrap();
        tools.begin_step(InstallStep::GameTools, "Preparing game tools", "Unpacking");
        tools.begin_step(InstallStep::GameFiles, "Checking game files", "Checking");
        tools.report("Downloading Disc", "0.2 MiB / 0.2 MiB", 100);
        tools.report(
            "Extracting disc",
            "old [20%]\rextracting C:\\game\\Menu (JP).xxx (1024 bytes) [100%]\r\n",
            -1,
        );
        tools.begin_step(InstallStep::BuildTools, "Preparing build tools", "Checking");
        tools.report(
            "Checking installed build tools",
            "C:\\Private\\compiler",
            -1,
        );
        tools.report("Checking installed build tools", "version 1.2.3", -1);
        tools.report("Build tools ready", "", 100);
        assert_eq!(
            *lines.lock().unwrap(),
            [
                "progress 0 Step 1/5 · Preparing game tools",
                "progress 0.2 Step 2/5 · Checking game files",
                "progress 0.2 Step 2/5 · Downloading disc extractor · 100%",
                "progress 0.2 Step 2/5 · Extracting disc · Menu (JP).xxx",
                "progress 0.4 Step 3/5 · Preparing build tools",
                "progress 0.4 Step 3/5 · Checking installed build tools",
                "progress 0.4 Step 3/5 · Build tools ready",
            ]
        );
    }

    #[test]
    fn compilation_and_shader_counts_are_local_to_their_tasks() {
        let mut p = Preparation::default();
        let build = Some(InstallStep::BuildGame);
        let shaders = Some(InstallStep::Shaders);
        for (sample, expected) in [
            (
                event(build, "Translating game code", "tool output", -1),
                "progress 0.6 Step 4/5 · Translating game code",
            ),
            (
                event(
                    build,
                    "Building the game",
                    "[3/6] Building CXX object foo/bar.obj",
                    50,
                ),
                "progress 0.7 Step 4/5 · Compiling · 3/6",
            ),
            (
                event(build, "Building the game", "warning", -1),
                "progress 0.7 Step 4/5 · Compiling the game",
            ),
            (
                event(
                    build,
                    "Building the game",
                    "[6/6] Linking CXX executable",
                    100,
                ),
                "progress 0.8 Step 4/5 · Linking · 6/6",
            ),
            (
                event(shaders, "Compiling shader variants", "12 of 12", 100),
                "progress 0.8 Step 5/5 · Compiling shader variants · 12 of 12",
            ),
            (
                event(shaders, "Creating graphics pipelines", "1 of 2", 50),
                "progress 0.9 Step 5/5 · Creating graphics pipelines · 1 of 2",
            ),
            (
                event(shaders, "Complete", "2 of 2", 100),
                "progress 0.9 Step 5/5 · Finishing shader preparation",
            ),
        ] {
            assert_eq!(p.update(&sample).unwrap(), expected);
        }
        assert!(
            p.update(&event(shaders, "Installation complete", "", 100))
                .is_none()
        );
        assert!(
            p.update(&event(shaders, "Needs attention", "failure", -1))
                .is_none()
        );
    }

    #[test]
    fn shader_only_refresh_does_not_claim_a_rebuild_or_early_success() {
        let mut p = Preparation::default();
        let sample = event(None, "Creating graphics pipelines", "20 of 20", 100);
        assert_eq!(
            p.update(&sample).unwrap(),
            "progress 0.99 Creating graphics pipelines · 20 of 20"
        );
    }
}
