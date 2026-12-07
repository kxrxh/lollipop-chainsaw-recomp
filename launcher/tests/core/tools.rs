use super::temp_dir;
use std::{fs, io::Write};

#[test]
fn log_reset_preserves_hard_linked_files() {
    let temp = temp_dir();
    let save = temp.path().join("save");
    let log = temp.path().join("launcher.log");
    fs::write(&save, "player data").unwrap();
    fs::hard_link(&save, &log).unwrap();
    let _tools = lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &log).unwrap();
    assert_eq!(fs::read_to_string(save).unwrap(), "player data");
    assert_eq!(fs::metadata(log).unwrap().len(), 0);
}

#[test]
fn corrupted_cached_executable_is_replaced_with_verified_bytes() {
    let temp = temp_dir();
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    let bytes = b"verified payload";
    let hash = lollipop_launcher::files::hash(bytes);
    let fetch = || {
        tools
            .get_package(
                "Launcher",
                "https://example.invalid/update.exe",
                &hash,
                "update.exe",
                temp.path(),
                Some(bytes),
            )
            .unwrap()
    };
    let program = fetch();
    fs::write(&program, "corrupt").unwrap();
    assert_eq!(fs::read(fetch()).unwrap(), bytes);
}

#[test]
fn background_process_output_stays_in_the_log_without_replacing_progress() {
    const CHILD: &str = "LOLLIPOP_TEST_QUIET_PROCESS_CHILD";
    if std::env::var_os(CHILD).is_some() {
        println!("GPU startup diagnostic");
        return;
    }
    for report_output in [false, true] {
        let temp = temp_dir();
        let log = temp.path().join("launcher.log");
        let reports = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let observed = reports.clone();
        let mut tools = lollipop_launcher::tools::Tools::new(
            std::sync::Arc::new(move |progress| observed.lock().unwrap().push(progress)),
            &log,
        )
        .unwrap();
        tools.env.insert(CHILD.into(), "1".into());
        tools.report("Preparing shaders", "4 of 10", 40);
        let output = tools
            .run_polled(
                &std::env::current_exe().unwrap(),
                temp.path(),
                &[
                    "--exact".into(),
                    "tools::background_process_output_stays_in_the_log_without_replacing_progress"
                        .into(),
                    "--nocapture".into(),
                ],
                "Preparing shaders",
                report_output,
                || Ok(()),
            )
            .unwrap();
        assert!(output.contains("GPU startup diagnostic"));
        assert!(
            fs::read_to_string(log)
                .unwrap()
                .contains("GPU startup diagnostic")
        );
        let reports = reports.lock().unwrap();
        if report_output {
            assert!(
                reports
                    .iter()
                    .any(|report| report.status.contains("GPU startup diagnostic"))
            );
        } else {
            assert_eq!(reports.len(), 1);
            assert_eq!(reports[0].status, "4 of 10");
        }
    }
}

#[test]
#[cfg(unix)]
fn tool_output_handles_non_utf8_and_preserves_argument_boundaries() {
    let temp = temp_dir();
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    let output = tools
        .run(
            std::path::Path::new("/bin/sh"),
            temp.path(),
            &[
                "-c".into(),
                "printf '\\377\\n'; printf '%s' \"$1\"".into(),
                "test".into(),
                "a path [with spaces] and 'quotes'".into(),
            ],
            "Checking process output",
        )
        .unwrap();
    assert!(output.contains("a path [with spaces] and 'quotes'"));
}

#[test]
#[cfg(unix)]
fn cached_tool_links_are_rejected_before_execution_or_download() {
    use std::os::unix::fs::symlink;
    let temp = temp_dir();
    let cache = temp.path().join("cache");
    let outside = temp.path().join("outside");
    fs::create_dir_all(&cache).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("tool.exe"), "outside executable").unwrap();
    let hash = lollipop_launcher::files::hash(b"verified payload");
    symlink(&outside, cache.join(format!("Tool-{}", &hash[..12]))).unwrap();
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    assert!(
        tools
            .get_package(
                "Tool",
                "https://example.invalid/tool.exe",
                &hash,
                "tool.exe",
                &cache,
                Some(b"verified payload")
            )
            .is_err()
    );
}

#[test]
fn resumable_download_checks_range_and_keeps_verified_bytes() {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut headers = String::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            headers.push_str(&line);
        }
        assert!(headers.to_ascii_lowercase().contains("range: bytes=4-"));
        stream.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 4\r\nContent-Range: bytes 4-7/8\r\nConnection: close\r\n\r\nefgh").unwrap();
    });
    let temp = temp_dir();
    let file = temp.path().join("download");
    fs::write(&file, "abcd").unwrap();
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    tools
        .download(&format!("http://{address}/asset"), &file, "fixture")
        .unwrap();
    server.join().unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "abcdefgh");
}
