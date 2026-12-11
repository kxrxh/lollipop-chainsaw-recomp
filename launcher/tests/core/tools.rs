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

fn range_server(replies: &'static [(u64, &str)]) -> (String, std::thread::JoinHandle<()>) {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        for (start, response) in replies {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let headers = BufReader::new(&stream)
                .lines()
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            assert!(
                headers
                    .iter()
                    .any(|line| line.eq_ignore_ascii_case(&format!("range: bytes={start}-")))
            );
            stream.write_all(response.as_bytes()).unwrap();
        }
    });
    (format!("http://{address}/asset"), server)
}

#[test]
fn resumable_download_requests_each_segment_until_the_full_size_is_reached() {
    let (url, server) = range_server(&[
        (
            3,
            "HTTP/1.1 206 Partial Content\r\nContent-Length: 3\r\nContent-Range: bytes 3-5/9\r\nConnection: close\r\n\r\ndef",
        ),
        (
            6,
            "HTTP/1.1 206 Partial Content\r\nContent-Length: 3\r\nContent-Range: bytes 6-8/9\r\nConnection: close\r\n\r\nghi",
        ),
    ]);
    let temp = temp_dir();
    let file = temp.path().join("download");
    fs::write(&file, "abc").unwrap();
    let progress = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let reports = progress.clone();
    let tools = lollipop_launcher::tools::Tools::new(
        std::sync::Arc::new(move |report| reports.lock().unwrap().push(report.percent)),
        &temp.path().join("log"),
    )
    .unwrap();
    tools.download(&url, &file, "fixture").unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "abcdefghi");
    server.join().unwrap();
    assert_eq!(
        progress
            .lock()
            .unwrap()
            .iter()
            .filter(|&&p| p == 100)
            .count(),
        1
    );
}

#[test]
fn resume_truncates_on_a_full_response_and_preserves_partial_data_on_error() {
    let temp = temp_dir();
    let file = temp.path().join("download");
    let tools =
        lollipop_launcher::tools::Tools::new(std::sync::Arc::new(|_| {}), &temp.path().join("log"))
            .unwrap();
    fs::write(&file, "old").unwrap();
    let (url, server) = range_server(&[(
        3,
        "HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc",
    )]);
    tools.download(&url, &file, "fixture").unwrap();
    server.join().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "abc");

    let (url, server) = range_server(&[(
        3,
        "HTTP/1.1 206 Partial Content\r\nContent-Length: 3\r\nContent-Range: bytes 3-5/9\r\nConnection: close\r\n\r\nde",
    )]);
    assert!(tools.download(&url, &file, "fixture").is_err());
    server.join().unwrap();
    let partial = fs::read_to_string(file).unwrap();
    assert!(partial.starts_with("abc") && "abcde".starts_with(&partial));
}
