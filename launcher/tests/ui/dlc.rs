use super::*;

#[test]
fn dlc_rows_show_details_and_keep_installed_packs_visible_with_candidates() {
    init_ui();
    let window = lollipop_launcher::ui::MainWindow::new().unwrap();
    window.set_page(2);
    window.set_ready(true);
    window.set_candidates(slint::ModelRc::new(slint::VecModel::from(vec![
        lollipop_launcher::ui::PackRow {
            name: "Candidate costume".into(),
            detail: "ZIP / Already installed".into(),
        },
    ])));
    window.set_installed_packs(slint::ModelRc::new(slint::VecModel::from(vec![
        lollipop_launcher::ui::PackRow {
            name: "Installed costume".into(),
            detail: "Installed pack details".into(),
        },
    ])));
    window.show().unwrap();
    for (width, height) in [(900.0, 640.0), (1200.0, 780.0), (1600.0, 1000.0)] {
        window
            .window()
            .set_size(slint::LogicalSize::new(width, height));
        window.window().take_snapshot().unwrap();
        let screenshots = Path::new(env!("CARGO_MANIFEST_DIR")).join("../out/launcher/screenshots");
        fs::create_dir_all(&screenshots).unwrap();
        save(
            &window,
            &screenshots.join(format!("dlc-details-{}.png", width as i32)),
        );
        for prefix in ["candidate", "installed"] {
            if height < 780.0 && prefix == "installed" {
                continue;
            }
            let title = i_slint_backend_testing::ElementHandle::find_by_element_id(
                &window,
                &format!("MainWindow::{prefix}-name"),
            )
            .next()
            .unwrap();
            let body = i_slint_backend_testing::ElementHandle::find_by_element_id(
                &window,
                &format!("MainWindow::{prefix}-detail"),
            )
            .next()
            .unwrap();
            assert!(body.size().height >= 13.0, "DLC details were collapsed");
            assert!(
                body.absolute_position().y >= title.absolute_position().y + title.size().height,
                "DLC title overlaps its details"
            );
            if height >= 780.0 {
                assert!(
                    body.absolute_position().y + body.size().height <= height - 132.0,
                    "Installed packs are hidden below the list"
                );
            }
        }
    }
    window.hide().unwrap();
}
