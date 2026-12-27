//! Native Lipos `MenuBar` for Demen Office (`Tệp`, `Chèn`, `Xem`, `Lưu trữ`).

use dw_doc::{DemenExportFormat, StoragePolicy};
use lipos::widgets::{Menu, MenuBar, MenuItem};

use crate::state::{DocViewMode, UiState};
use crate::templates::{DocTemplate, InsertBlockKind};
use crate::theme::AppearancePreset;

fn primary_shortcut(suffix: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("Cmd+{suffix}")
    } else {
        format!("Ctrl+{suffix}")
    }
}

fn redo_shortcut() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+Shift+Z"
    } else {
        "Ctrl+Y"
    }
}

pub fn view(state: &UiState) -> MenuBar {
    let file_menu = build_file_menu(state);
    let insert_menu = build_insert_menu(state);
    let view_menu = build_view_menu(state);
    let storage_menu = build_storage_menu(state);

    MenuBar::new([file_menu, insert_menu, view_menu, storage_menu])
}

fn build_file_menu(state: &UiState) -> Menu {
    let mut template_sub = Menu::new("Tài liệu mới từ mẫu");
    for tpl in DocTemplate::ALL {
        let st = state.clone();
        template_sub = template_sub.item(MenuItem::new(tpl.title()).on_activated(move || {
            st.new_tab_from_template(tpl);
        }));
    }

    let mut export_sub = Menu::new("Xuất ra định dạng khác");
    for fmt in DemenExportFormat::ALL {
        let st = state.clone();
        export_sub = export_sub.item(
            MenuItem::new(format!("{} (.{})…", fmt.label(), fmt.extension())).on_activated(
                move || {
                    st.doc_export_format.set(fmt);
                    st.pick_export_file();
                },
            ),
        );
    }

    let s_new = state.clone();
    let s_open = state.clone();
    let s_save = state.clone();
    let s_save_as = state.clone();
    let s_import = state.clone();
    let s_close = state.clone();
    let s_quit = state.clone();
    let s_undo = state.clone();
    let s_redo = state.clone();
    let s_find = state.clone();
    let s_edit_blk = state.clone();
    let s_interop = state.clone();

    Menu::new("&Tệp")
        .item(
            MenuItem::new("Tạo tài liệu trống")
                .shortcut(primary_shortcut("N"))
                .on_activated(move || s_new.new_tab_from_template(DocTemplate::Blank)),
        )
        .submenu(template_sub)
        .separator()
        .item(
            MenuItem::new("Mở .demen…")
                .shortcut(primary_shortcut("O"))
                .on_activated(move || s_open.pick_open_file()),
        )
        .item(
            MenuItem::new("Nhập Word / Excel / PowerPoint / CSV…")
                .shortcut(primary_shortcut("I"))
                .on_activated(move || s_import.pick_import_file()),
        )
        .separator()
        .item(
            MenuItem::new("Lưu")
                .shortcut(primary_shortcut("S"))
                .on_activated(move || s_save.save_current()),
        )
        .item(
            MenuItem::new("Lưu thành…")
                .shortcut(primary_shortcut("Shift+S"))
                .on_activated(move || s_save_as.pick_save_file()),
        )
        .submenu(export_sub)
        .separator()
        .item(
            MenuItem::new("Hoàn tác")
                .shortcut(primary_shortcut("Z"))
                .enabled(state.can_undo.map(|b| *b))
                .on_activated(move || s_undo.undo()),
        )
        .item(
            MenuItem::new("Làm lại")
                .shortcut(redo_shortcut())
                .enabled(state.can_redo.map(|b| *b))
                .on_activated(move || s_redo.redo()),
        )
        .item(
            MenuItem::new("Tìm & Thay thế…")
                .shortcut(primary_shortcut("F"))
                .on_activated(move || s_find.open_search_bar()),
        )
        .item(
            MenuItem::new("Sửa khối đang chọn")
                .shortcut(primary_shortcut("E"))
                .on_activated(move || s_edit_blk.edit_selected_block()),
        )
        .item(
            MenuItem::new("Bảng dán/chép Excel · Word…")
                .shortcut(primary_shortcut("Shift+V"))
                .on_activated(move || s_interop.show_interop_drawer.update(|v| *v = !*v)),
        )
        .separator()
        .item(
            MenuItem::new("Đóng thẻ hiện tại")
                .shortcut(primary_shortcut("W"))
                .on_activated(move || {
                    let id = *s_close.active_tab_id.get();
                    s_close.request_close_tab(id);
                }),
        )
        .item(
            MenuItem::new("Thoát Demen")
                .shortcut(primary_shortcut("Q"))
                .on_activated(move || s_quit.request_quit_app()),
        )
}

fn build_insert_menu(state: &UiState) -> Menu {
    let mut menu = Menu::new("&Chèn");
    for kind in InsertBlockKind::ALL {
        let st = state.clone();
        menu =
            menu.item(MenuItem::new(kind.menu_label()).on_activated(move || st.insert_block(kind)));
    }
    let s_img = state.clone();
    menu.separator().item(
        MenuItem::new("Chèn ảnh vào .demen ZIP (PNG/JPG/WebP/SVG)…")
            .shortcut(primary_shortcut("Shift+P"))
            .on_activated(move || s_img.pick_insert_image()),
    )
}

fn build_view_menu(state: &UiState) -> Menu {
    let s_doc = state.clone();
    let s_split = state.clone();
    let s_src = state.clone();
    let s_slides = state.clone();
    let s_outline = state.clone();
    let s_recent = state.clone();
    let s_cmd = state.clone();

    let mut design_sub = Menu::new("Giao diện (Design)");
    for preset in AppearancePreset::ALL {
        let st = state.clone();
        design_sub = design_sub.item(
            MenuItem::new(preset.label())
                .checked(state.appearance.map(move |cur| *cur == preset))
                .on_activated(move || st.set_appearance(preset)),
        );
    }

    Menu::new("&Xem")
        .item(
            MenuItem::new("Chế độ Tài liệu (Trang biên tập + Bảng lưới)")
                .shortcut(primary_shortcut("1"))
                .checked(state.doc_view_mode.map(|m| *m == DocViewMode::Document))
                .on_activated(move || s_doc.doc_view_mode.set(DocViewMode::Document)),
        )
        .item(
            MenuItem::new("Chế độ Chia đôi (Mã nguồn | Tài liệu)")
                .shortcut(primary_shortcut("2"))
                .checked(state.doc_view_mode.map(|m| *m == DocViewMode::Split))
                .on_activated(move || s_split.doc_view_mode.set(DocViewMode::Split)),
        )
        .item(
            MenuItem::new("Chế độ Mã nguồn .demen")
                .shortcut(primary_shortcut("3"))
                .checked(state.doc_view_mode.map(|m| *m == DocViewMode::Source))
                .on_activated(move || s_src.doc_view_mode.set(DocViewMode::Source)),
        )
        .item(
            MenuItem::new("Trình chiếu Slide 16:9 (Toàn màn hình)")
                .shortcut("F5")
                .checked(state.slide_presentation_fullscreen.map(|b| *b))
                .on_activated(move || s_slides.enter_slide_fullscreen()),
        )
        .separator()
        .item(
            MenuItem::new("Hiện / Ẩn Mục lục")
                .shortcut(primary_shortcut("B"))
                .checked(state.show_outline.map(|b| *b))
                .on_activated(move || s_outline.toggle_outline()),
        )
        .item(
            MenuItem::new("Bảng lệnh nhanh…")
                .shortcut(primary_shortcut("K"))
                .on_activated(move || s_cmd.open_command_palette()),
        )
        .item(
            MenuItem::new("Thư viện Mẫu & Tệp gần đây")
                .checked(state.show_recent_drawer.map(|b| *b))
                .on_activated(move || s_recent.show_recent_drawer.update(|v| *v = !*v)),
        )
        .submenu(design_sub)
}

fn build_storage_menu(state: &UiState) -> Menu {
    let s_auto = state.clone();
    let s_plain = state.clone();
    let s_zip = state.clone();

    Menu::new("&Lưu trữ")
        .item(
            MenuItem::new("Tự động nén khi ≥ 512 KB (Khuyên dùng)")
                .checked(
                    state
                        .doc_storage_policy
                        .map(|p| matches!(p, StoragePolicy::Auto { .. })),
                )
                .on_activated(move || s_auto.set_storage_policy(StoragePolicy::default())),
        )
        .item(
            MenuItem::new("Luôn lưu UTF-8 thuần (dễ đọc, thân thiện Git)")
                .checked(
                    state
                        .doc_storage_policy
                        .map(|p| matches!(p, StoragePolicy::PlainText)),
                )
                .on_activated(move || s_plain.set_storage_policy(StoragePolicy::PlainText)),
        )
        .item(
            MenuItem::new("Luôn nén ZIP (gọn dung lượng)")
                .checked(
                    state
                        .doc_storage_policy
                        .map(|p| matches!(p, StoragePolicy::AlwaysCompressed)),
                )
                .on_activated(move || s_zip.set_storage_policy(StoragePolicy::AlwaysCompressed)),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lipos::shortcuts::KeyCombo;

    #[test]
    fn platform_menu_shortcuts_parse_cleanly() {
        for suffix in [
            "N", "O", "I", "S", "Shift+S", "Z", "F", "E", "Shift+V", "W", "Q", "K", "Shift+P", "1",
            "2", "3", "B",
        ] {
            let combo = primary_shortcut(suffix);
            assert!(
                KeyCombo::parse(&combo).is_some(),
                "failed to parse shortcut: {combo}"
            );
        }
        assert!(KeyCombo::parse(redo_shortcut()).is_some());
        assert!(KeyCombo::parse("F5").is_some());
    }
}
