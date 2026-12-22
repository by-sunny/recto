use crate::actions::{
    CloseTab, CopySelection, FirstPage, FitPage, FitWidth, GoToPage, LastPage, NewWindow, NextPage,
    OpenFile, Present, PreviousPage, Print, Quit, ReopenTab, SelectAllText, ShowContinuous,
    ShowInfo, ShowSettings, ShowShortcuts, ShowSinglePage, ShowTwoPages, ShowTwoPagesWithCover,
    ToggleFullScreen, ToggleSidebar, TurnLeft, TurnRight, ZoomIn, ZoomOut,
};
use crate::app::edit_actions::{Redo, Save, SaveAs, SaveCopy, Undo};
use gpui::{App, Menu, MenuItem, OsAction, SystemMenuType};
use recto_i18n::Texts;

fn menus(texts: Texts) -> Vec<Menu> {
    let item = MenuItem::separator;
    vec![
        Menu::new("Recto").items([
            MenuItem::action(texts.settings_open(), ShowSettings),
            item(),
            MenuItem::os_submenu(texts.menu_services(), SystemMenuType::Services),
            item(),
            MenuItem::action(texts.menu_quit(), Quit),
        ]),
        Menu::new(texts.menu_file()).items([
            MenuItem::action(texts.file_open(), OpenFile),
            MenuItem::action(texts.file_new_window(), NewWindow),
            item(),
            MenuItem::action(texts.file_save(), Save),
            MenuItem::action(texts.file_save_as(), SaveAs),
            MenuItem::action(texts.file_save_copy(), SaveCopy),
            item(),
            MenuItem::action(texts.print_open(), Print),
            item(),
            MenuItem::action(texts.file_close_tab(), CloseTab),
            MenuItem::action(texts.file_reopen_tab(), ReopenTab),
            item(),
            MenuItem::action(texts.info_open(), ShowInfo),
        ]),
        Menu::new(texts.menu_edit()).items([
            MenuItem::os_action(texts.edit_undo(), Undo, OsAction::Undo),
            MenuItem::os_action(texts.edit_redo(), Redo, OsAction::Redo),
            item(),
            MenuItem::os_action(texts.text_copy(), CopySelection, OsAction::Copy),
            MenuItem::os_action(texts.text_select_all(), SelectAllText, OsAction::SelectAll),
        ]),
        Menu::new(texts.menu_view()).items([
            MenuItem::action(texts.view_zoom_in(), ZoomIn),
            MenuItem::action(texts.view_zoom_out(), ZoomOut),
            MenuItem::action(texts.view_fit_width(), FitWidth),
            MenuItem::action(texts.view_fit_page(), FitPage),
            item(),
            MenuItem::action(texts.view_continuous(), ShowContinuous),
            MenuItem::action(texts.view_single_page(), ShowSinglePage),
            MenuItem::action(texts.view_two_pages(), ShowTwoPages),
            MenuItem::action(texts.view_two_pages_cover(), ShowTwoPagesWithCover),
            item(),
            MenuItem::action(texts.view_rotate_left(), TurnLeft),
            MenuItem::action(texts.view_rotate_right(), TurnRight),
            item(),
            MenuItem::action(texts.sidebar_show(), ToggleSidebar),
            MenuItem::action(texts.view_presentation(), Present),
            MenuItem::action(texts.view_full_screen(), ToggleFullScreen),
        ]),
        Menu::new(texts.menu_go()).items([
            MenuItem::action(texts.page_next(), NextPage),
            MenuItem::action(texts.page_previous(), PreviousPage),
            MenuItem::action(texts.page_first(), FirstPage),
            MenuItem::action(texts.page_last(), LastPage),
            item(),
            MenuItem::action(texts.page_go_to(), GoToPage),
        ]),
        Menu::new(texts.menu_help())
            .items([MenuItem::action(texts.shortcuts_title(), ShowShortcuts)]),
    ]
}

pub fn show(texts: Texts, cx: &App) {
    if cfg!(target_os = "macos") {
        cx.set_menus(menus(texts));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use recto_i18n::Language;

    #[test]
    fn every_menu_has_a_name_and_entries() {
        for language in Language::ALL {
            for menu in menus(Texts::new(language)) {
                assert!(!menu.name.is_empty() && !menu.items.is_empty());
            }
        }
    }
}
