use crate::config::AppConfig;
use crate::preferences;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{gio, Box, CssProvider, Orientation, SearchEntry};
use libadwaita::{Application, ApplicationWindow, ViewStack};
use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

thread_local! {
    // Single application-level CSS provider whose body is rewritten whenever
    // the scale changes.
    // Text-based grid items (emoji, kaomoji, symbols) are scaled with an `em`
    // font-size, so 1.0 leaves the theme defaults untouched.
    static SCALE_CSS_PROVIDER: CssProvider = CssProvider::new();
    static SCALE_CSS_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

fn scale_css(scale: f64) -> String {
    format!(
        ".emoji-btn, .emoji-btn-small, .kaomoji-btn {{ font-size: {scale}em; }}\n.emoji-page gridview, .gif-page gridview {{ border-spacing: 2px; }}\n.emoji-page gridview > child, .gif-page gridview > child {{ padding: 1px; }}\n.emoji-page gridview button.emoji-btn {{ min-width: 1.6em; min-height: 1.6em; padding: 3px; }}\n.emoji-page gridview button.kaomoji-btn {{ min-height: 1.6em; padding: 3px 6px; }}\n.gif-page gridview button.gif-btn {{ min-width: 0; min-height: 0; padding: 2px; }}\n.carmenta-drag-grip {{ background-color: currentColor; border-radius: 3px; }}"
    )
}

/// Install (once) and update the application-wide CSS provider that scales the
/// text-based grid items.
///
/// Safe to call repeatedly: the provider is added to the display only the first
/// time, later calls just rewrite its contents so a resident window re-invoked
/// with a different `--scale` restyles live.
fn apply_scale_css(scale: f64) {
    SCALE_CSS_PROVIDER.with(|provider| {
        provider.load_from_data(&scale_css(scale));
        SCALE_CSS_INSTALLED.with(|installed| {
            if !installed.get() {
                if let Some(display) = gtk4::gdk::Display::default() {
                    gtk4::style_context_add_provider_for_display(
                        &display,
                        provider,
                        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
                    );
                    installed.set(true);
                }
            }
        });
    });
}

/// Whether the keyboard focus is inside the search box.
///
/// Entry delegates focus to inner text widget,
/// so focused widget is descendant rather than the `SearchEntry` itself.
fn search_has_focus(search_entry: &SearchEntry) -> bool {
    let Some(root) = search_entry.root() else {
        return false;
    };
    let Some(focus) = gtk4::prelude::RootExt::focus(&root) else {
        return false;
    };
    &focus == search_entry.upcast_ref::<gtk4::Widget>() || focus.is_ancestor(search_entry)
}

fn apply_scale(scale: f64) {
    crate::set_scale(scale);
    apply_scale_css(scale);
    crate::ui::gif_grid::apply_scale(scale);
}

fn remember_window_size(window: &ApplicationWindow) {
    if !preferences::get().remember_size || !window.is_visible()
        || window.is_maximized() || window.is_fullscreen()
    {
        return;
    }
    let (width, height) = window.default_size();
    if width >= 280 && height >= 320 {
        preferences::update(|p| {
            p.width = width;
            p.height = height;
        });
    }
}

#[derive(Clone)]
struct SettingsControls {
    zoom: gtk4::SpinButton,
    close: gtk4::CheckButton,
    remember_size: gtk4::CheckButton,
    remember_tab: gtk4::CheckButton,
    syncing: Rc<Cell<bool>>,
}

impl SettingsControls {
    fn new() -> Self {
        let zoom = gtk4::SpinButton::with_range(50.0, 400.0, 10.0);
        zoom.set_snap_to_ticks(false);
        zoom.set_numeric(true);
        zoom.set_digits(0);
        Self {
            zoom,
            close: gtk4::CheckButton::with_label("Close after selection"),
            remember_size: gtk4::CheckButton::with_label("Remember window size"),
            remember_tab: gtk4::CheckButton::with_label("Remember last selected tab"),
            syncing: Rc::new(Cell::new(false)),
        }
    }

    fn sync(&self) {
        self.syncing.set(true);
        let p = preferences::get();
        self.zoom.set_value(crate::scale() * 100.0);
        self.close.set_active(crate::close_on_select());
        self.remember_size.set_active(p.remember_size);
        self.remember_tab.set_active(p.remember_tab);
        self.syncing.set(false);
    }

    fn connect(&self, window: &ApplicationWindow, last_browse: Rc<RefCell<String>>) {
        let syncing = self.syncing.clone();
        self.zoom.connect_value_changed(move |spin| {
            if !syncing.get() {
                let scale = spin.value() / 100.0;
                preferences::update(|p| p.scale = scale);
                apply_scale(scale);
            }
        });
        let syncing = self.syncing.clone();
        self.close.connect_toggled(move |button| {
            if !syncing.get() {
                let close = button.is_active();
                preferences::update(|p| p.close_on_select = close);
                crate::set_close_on_select(close);
            }
        });
        let syncing = self.syncing.clone();
        let window = window.downgrade();
        self.remember_size.connect_toggled(move |button| {
            if !syncing.get() {
                preferences::update(|p| p.remember_size = button.is_active());
                if let Some(window) = window.upgrade() {
                    remember_window_size(&window);
                }
            }
        });
        let syncing = self.syncing.clone();
        self.remember_tab.connect_toggled(move |button| {
            if !syncing.get() {
                preferences::update(|p| {
                    p.remember_tab = button.is_active();
                    if p.remember_tab {
                        p.tab = last_browse.borrow().clone();
                    }
                });
            }
        });
    }
}

pub struct CarmentaWindow {
    pub window: ApplicationWindow,
    search_entry: SearchEntry,
    stack: ViewStack,
    settings: SettingsControls,
    gifs_enabled: bool,
}

impl CarmentaWindow {
    pub fn new(app: &Application, config: &AppConfig) -> Self {
        // Scale must be set before the grids are built:
        // GIF grid reads the global scale when creating its picture widgets
        apply_scale(config.scale);
        crate::set_close_on_select(config.close_on_select);
        crate::set_vim(config.vim);

        // Extend the existing menu in place with native GTK controls.
        let settings = SettingsControls::new();
        settings.sync();
        let popover = gtk4::Popover::new();
        let menu_content = Box::new(Orientation::Vertical, 6);
        menu_content.set_margin_top(8);
        menu_content.set_margin_bottom(8);
        menu_content.set_margin_start(8);
        menu_content.set_margin_end(8);
        let zoom_row = Box::new(Orientation::Horizontal, 12);
        let zoom_label = gtk4::Label::new(Some("Zoom (%)"));
        zoom_label.set_hexpand(true);
        zoom_label.set_xalign(0.0);
        zoom_row.append(&zoom_label);
        zoom_row.append(&settings.zoom);
        menu_content.append(&zoom_row);
        menu_content.append(&settings.remember_size);
        menu_content.append(&settings.remember_tab);
        menu_content.append(&settings.close);
        let reset = gtk4::Button::with_label("Reset to defaults");
        menu_content.append(&reset);
        menu_content.append(&gtk4::Separator::new(Orientation::Horizontal));
        for (label, action) in [("About Carmenta", "app.about"), ("Quit", "app.quit")] {
            let button = gtk4::Button::with_label(label);
            button.add_css_class("flat");
            button.set_action_name(Some(action));
            let popover_weak = popover.downgrade();
            button.connect_clicked(move |_| {
                if let Some(popover) = popover_weak.upgrade() {
                    popover.popdown();
                }
            });
            menu_content.append(&button);
        }
        popover.set_child(Some(&menu_content));

        // Actions (App Scope)
        if !app.has_action("about") {
            let action_about = gio::SimpleAction::new("about", None);
            action_about.connect_activate(|_, _| {
                let _ = gio::AppInfo::launch_default_for_uri(
                    "https://github.com/szymonwilczek/carmenta",
                    None::<&gio::AppLaunchContext>,
                );
            });
            app.add_action(&action_about);
        }

        if !app.has_action("quit") {
            let action_quit = gio::SimpleAction::new("quit", None);
            let app_weak = app.downgrade();
            action_quit.connect_activate(move |_, _| {
                if let Some(a) = app_weak.upgrade() {
                    crate::app::request_quit(a.upcast_ref());
                }
            });
            app.add_action(&action_quit);
        }

        // Top Bar Layout (Search + Menu)
        let top_bar = Box::new(Orientation::Horizontal, 6);
        top_bar.set_margin_top(4);
        top_bar.set_margin_bottom(12);
        top_bar.set_margin_start(12);
        top_bar.set_margin_end(12);

        // Search Bar
        let search_entry = SearchEntry::builder()
            .placeholder_text("Search...")
            .hexpand(true) // available width
            .build();

        // Menu Button
        let menu_button = gtk4::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .popover(&popover)
            .valign(gtk4::Align::Center)
            .build();

        top_bar.append(&search_entry);
        top_bar.append(&menu_button);

        // Main Layout
        let content = Box::new(Orientation::Vertical, 0);
        let drag_handle = gtk4::WindowHandle::new();
        drag_handle.set_size_request(-1, 16);
        drag_handle.set_hexpand(true);
        drag_handle.set_cursor_from_name(Some("grab"));

        let grip_row = Box::new(Orientation::Vertical, 0);
        grip_row.set_valign(gtk4::Align::Center);

        let grip = Box::new(Orientation::Horizontal, 0);
        grip.add_css_class("carmenta-drag-grip");
        grip.set_size_request(40, 4);
        grip.set_halign(gtk4::Align::Center);
        grip.set_valign(gtk4::Align::Center);
        grip.set_opacity(0.35);
        grip.set_can_target(false);

        grip_row.append(&grip);
        drag_handle.set_child(Some(&grip_row));
        content.append(&drag_handle);
        content.append(&top_bar);

        let stack = libadwaita::ViewStack::new();

        let emoji_page = crate::ui::emoji_grid::create_emoji_grid(&search_entry);
        let page = stack.add_titled(&emoji_page, Some("emoji"), "Emoji");
        page.set_icon_name(Some("face-smile-symbolic"));

        let kaomoji_page = crate::ui::kaomoji_grid::create_kaomoji_grid(&search_entry);
        let page = stack.add_titled(&kaomoji_page, Some("kaomoji"), "Kaomoji");
        page.set_icon_name(Some("face-wink-symbolic"));

        let symbols_page = crate::ui::symbols_grid::create_symbols_grid(&search_entry);
        let page = stack.add_titled(&symbols_page, Some("symbols"), "Symbols");
        page.set_icon_name(Some("preferences-desktop-font-symbolic"));

        if config.gifs_enabled() {
            let gif_page = crate::ui::gif_grid::create_gif_grid(&search_entry);
            let page = stack.add_titled(&gif_page, Some("gifs"), "GIFs");
            page.set_icon_name(Some("emblem-photos-symbolic"));
        }

        // Merged cross-tab search results:
        // page has no title, so the bottom view switcher doesnt list it;
        // its shown only while a query is active
        //
        // `last_browse` remembers which real tab the user was on, so results
        // can prioritise it and restore it when the query is cleared
        let initial_tab = preferences::get().browse_tab(config.gifs_enabled()).to_owned();
        stack.set_visible_child_name(&initial_tab);
        let last_browse = Rc::new(RefCell::new(initial_tab));
        let results_page = crate::ui::search::create_search_results_grid(
            &search_entry,
            &stack,
            last_browse.clone(),
        );
        stack
            .add(&results_page)
            .set_name(Some(crate::ui::search::RESULTS_PAGE));

        stack.connect_visible_child_notify(glib::clone!(
            #[strong]
            last_browse,
            move |stack| {
                if let Some(name) = stack.visible_child_name() {
                    if name != crate::ui::search::RESULTS_PAGE {
                        *last_browse.borrow_mut() = name.to_string();
                        if preferences::get().remember_tab {
                            preferences::update(|p| p.tab = name.to_string());
                        }
                    }
                }
            }
        ));

        // View Switcher (Bottom Bar)
        let view_switcher = libadwaita::ViewSwitcherBar::builder()
            .stack(&stack)
            .reveal(true)
            .build();

        // Assemble Window Content
        let main_box = Box::new(Orientation::Vertical, 0);
        main_box.append(&content); // Search
        let expanded_stack = stack.clone();
        expanded_stack.set_vexpand(true);
        main_box.append(&expanded_stack); // Content
        main_box.append(&view_switcher); // Tabs

        let window = ApplicationWindow::builder()
            .application(app)
            .title("Carmenta")
            .content(&main_box)
            .default_width(config.width)
            .default_height(config.height)
            .modal(false) // non-modal to interact with other apps
            .decorated(true)
            .build();

        settings.connect(&window, last_browse.clone());
        {
            let window = window.downgrade();
            let stack = stack.downgrade();
            let entry = search_entry.downgrade();
            let settings = settings.clone();
            reset.connect_clicked(move |_| {
                preferences::update(|p| *p = preferences::Preferences::default());
                let p = preferences::get();
                apply_scale(p.scale);
                crate::set_close_on_select(p.close_on_select);
                if let Some(window) = window.upgrade() {
                    window.set_default_size(p.width, p.height);
                }
                if let Some(entry) = entry.upgrade() {
                    entry.set_text("");
                }
                if let Some(stack) = stack.upgrade() {
                    stack.set_visible_child_name("emoji");
                }
                settings.sync();
            });
        }

        // pin window to stay on top - but wait for window to be mapped!
        window.connect_map(move |_| {
            crate::dbus::DBusClient::pin_window(true);
        });

        // Closing the window dismisses the picker but keeps the process
        // resident: unpin, hide, and stop the default destroy so re-invocation
        // re-shows this same warm window.
        window.connect_close_request(move |win| {
            remember_window_size(win);
            crate::dbus::DBusClient::pin_window(false);
            win.set_visible(false);
            glib::Propagation::Stop
        });

        let focus_loss_checker: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
        window.connect_is_active_notify(glib::clone!(
            #[strong]
            focus_loss_checker,
            move |win| {
                if win.is_active() {
                    if let Some(source_id) = focus_loss_checker.borrow_mut().take() {
                        source_id.remove();
                    }
                    return;
                }

                if focus_loss_checker.borrow().is_some() {
                    return;
                }

                let win_weak = win.downgrade();
                let focus_loss_checker_for_timer = focus_loss_checker.clone();
                let checker =
                    glib::timeout_add_local(std::time::Duration::from_millis(120), move || {
                        let Some(w) = win_weak.upgrade() else {
                            *focus_loss_checker_for_timer.borrow_mut() = None;
                            return glib::ControlFlow::Break;
                        };

                        if w.is_active() {
                            *focus_loss_checker_for_timer.borrow_mut() = None;
                            return glib::ControlFlow::Break;
                        }

                        let is_inserting = crate::app::IS_INSERTING.with(|f| *f.borrow());
                        if is_inserting {
                            return glib::ControlFlow::Continue;
                        }

                        // Focus lost: dismiss (hide), keep process resident.
                        crate::app::hide_default();
                        *focus_loss_checker_for_timer.borrow_mut() = None;
                        glib::ControlFlow::Break
                    });

                *focus_loss_checker.borrow_mut() = Some(checker);
            }
        ));

        // Escape dismisses the picker (hide, stay resident), except while the
        // search box has the focus:
        // there it only leaves the box, so stray Escape after typing doesnt
        // throw the whole picker away.
        // Second Escape then dismisses.
        let key_controller = gtk4::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let search_entry_for_keys = search_entry.clone();
        let popover_weak = popover.downgrade();
        key_controller.connect_key_pressed(move |_, key, _, modifier| {
            if key == gtk4::gdk::Key::Escape {
                if popover_weak.upgrade().is_some_and(|p| p.is_mapped()) {
                    return glib::Propagation::Proceed;
                }
                if search_has_focus(&search_entry_for_keys) {
                    if let Some(root) = search_entry_for_keys.root() {
                        gtk4::prelude::RootExt::set_focus(&root, None::<&gtk4::Widget>);
                    }
                    return glib::Propagation::Stop;
                }
                crate::app::hide_default();
                return glib::Propagation::Stop;
            }
            if modifier.contains(gtk4::gdk::ModifierType::CONTROL_MASK)
                && (key == gtk4::gdk::Key::f || key == gtk4::gdk::Key::F)
            {
                search_entry_for_keys.grab_focus();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(key_controller);

        // Vim-style hjkl navigation
        // Always installed
        // inert unless --vim
        crate::ui::vim::install(&window, &search_entry, &menu_button, &stack);

        Self {
            window,
            search_entry,
            stack,
            settings,
            gifs_enabled: config.gifs_enabled(),
        }
    }

    pub fn capture_size(&self) {
        remember_window_size(&self.window);
    }

    pub fn apply_config(&self, config: &AppConfig) {
        self.window.set_default_size(config.width, config.height);
        apply_scale(config.scale);
        crate::set_close_on_select(config.close_on_select);
        crate::set_vim(config.vim);
        self.settings.sync();
    }

    /// Show (or re-show) the picker: present, clear any previous query, and
    /// focus the search box so the user can type immediately.
    pub fn show(&self) {
        self.search_entry.set_text("");
        let p = preferences::get();
        self.stack.set_visible_child_name(p.browse_tab(self.gifs_enabled));
        self.window.present();
        self.search_entry.grab_focus();
    }

    /// Dismiss the picker without destroying it (keeps the process resident).
    pub fn hide(&self) {
        remember_window_size(&self.window);
        crate::dbus::DBusClient::pin_window(false);
        self.window.set_visible(false);
    }

    pub fn destroy(self) {
        remember_window_size(&self.window);
        crate::dbus::DBusClient::pin_window(false);
        self.window.destroy();
    }

    /// Warm the window's rendering resources without showing it, so the first
    /// real invocation is instant.
    pub fn prewarm(&self) {
        // Realize (create the surface + GL resources) without mapping, so no
        // window flashes on screen at login while still cutting first-show cost.
        gtk4::prelude::WidgetExt::realize(&self.window);
    }
}
