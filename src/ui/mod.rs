//! Slim fixture `utils.UI`: browser automation on Playwright.
//!
//! Method names and the `(identifier, findBy)` arguments are the same as the
//! Java fixture. The "driver" argument is the `$driver` object returned by
//! `initialize`.

mod bridge;
mod selector;
mod session;

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use playwright_rs::{
    GotoOptions, Locator, ScreenshotOptions, SelectOption, WaitForOptions, WaitForState, WaitUntil,
};
use rust_slim::{
    ClassPath, Constructor, ConstructorError, ExecuteMethodError, FromSlimValue, IntoSlimValue,
    SlimFixture, SlimObject, SlimValue, fixture,
};

use crate::runtime::block_on;
use bridge::RemoteDriver;
pub use selector::selector;
use selector::{css_quoted_attribute_value, require_safe_css_attribute_name};
use serde_json::json;
pub use session::{DialogAction, Session};

thread_local! {
    /// Like the static fields of the Java fixture, these survive from one
    /// `|Script|UI|` table to the next.
    static BASE_URL: RefCell<String> = const { RefCell::new(String::new()) };
    static TABLE: RefCell<Option<Locator>> = const { RefCell::new(None) };
}

fn session(driver: &SlimObject) -> Result<&Session, String> {
    driver.downcast_ref::<Session>().ok_or_else(|| {
        format!(
            "{} is not a driver returned by initialize",
            driver.display_value()
        )
    })
}

fn remote(driver: &SlimObject) -> Option<&RemoteDriver> {
    driver.downcast_ref::<RemoteDriver>()
}

fn remote_unit(
    driver: &SlimObject,
    method: &str,
    args: serde_json::Value,
) -> Option<Result<(), String>> {
    remote(driver).map(|remote| remote.call_unit(method, args))
}

fn remote_string(
    driver: &SlimObject,
    method: &str,
    args: serde_json::Value,
) -> Option<Result<String, String>> {
    remote(driver).map(|remote| remote.call_string(method, args))
}

fn remote_bool(
    driver: &SlimObject,
    method: &str,
    args: serde_json::Value,
) -> Option<Result<bool, String>> {
    remote(driver).map(|remote| remote.call_bool(method, args))
}

thread_local! {
    static REMOTE: RefCell<Option<RemoteDriver>> = const { RefCell::new(None) };
}

fn active_remote() -> Option<RemoteDriver> {
    REMOTE.with(|remote| remote.borrow().clone())
}

pub(crate) use bridge::trusted_host;

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn idle() -> GotoOptions {
    GotoOptions::new().wait_until(WaitUntil::NetworkIdle)
}

fn wait_until_idle(driver: &SlimObject) -> Result<(), String> {
    block_on(
        session(driver)?
            .page
            .wait_for_load_state(Some(WaitUntil::NetworkIdle)),
    )
    .map_err(err)
}

fn locator(identifier: &str, find_by: &str, driver: &SlimObject) -> Result<Locator, String> {
    tracing::info!("Finding element {identifier} by {find_by}");
    Ok(session(driver)?
        .page
        .locator(selector(identifier, find_by)?))
}

fn first(identifier: &str, find_by: &str, driver: &SlimObject) -> Result<Locator, String> {
    Ok(locator(identifier, find_by, driver)?.first())
}

fn parse_int(value: &str) -> Result<i32, String> {
    value
        .trim()
        .parse()
        .map_err(|e| format!("Invalid number '{value}': {e}"))
}

fn seconds_to_ms(time_out: &str) -> Result<f64, String> {
    Ok(f64::from(parse_int(time_out)?) * 1000.0)
}

fn table() -> Result<Locator, String> {
    TABLE
        .with(|table| table.borrow().clone())
        .ok_or_else(|| "No table selected; call getTable first".to_string())
}

fn cells(row: &Locator) -> Locator {
    row.locator("td,th")
}

fn sleep_seconds(seconds: i64) {
    std::thread::sleep(Duration::from_secs(seconds.max(0) as u64));
}

/// The `utils.UI` methods with one Rust method per Slim name.
#[derive(Default)]
pub struct UiCore;

#[fixture("utils.UI")]
impl UiCore {
    // ------------------------------------------------------------ browser

    pub fn set_base_url(&self, base_url: String) {
        BASE_URL.with(|url| *url.borrow_mut() = base_url);
    }

    /// Starts a browser and returns the `$driver` object.
    pub fn initialize(&self, browser: String, locale: String) -> Result<SlimObject, String> {
        if let Some(remote) = RemoteDriver::from_env() {
            remote.call_unit(
                "initialize",
                json!({ "browser": browser, "locale": locale }),
            )?;
            REMOTE.with(|current| *current.borrow_mut() = Some(remote.clone()));
            return Ok(SlimObject::new(remote, format!("driver({browser})")));
        }
        REMOTE.with(|current| *current.borrow_mut() = None);
        let session = Session::start(&browser, &locale)?;
        Ok(SlimObject::new(session, format!("driver({browser})")))
    }

    /// Opens `page_url`, relative to the base URL unless it contains "http".
    pub fn launch_browser(&self, page_url: String, driver: SlimObject) -> Result<(), String> {
        let url = BASE_URL.with(|base| {
            let mut base = base.borrow_mut();
            if base.is_empty() || page_url.contains("http") {
                *base = page_url.clone();
            } else if !base.ends_with('/') && !page_url.starts_with('/') {
                *base = format!("{base}/{page_url}");
            } else {
                *base = format!("{base}{page_url}");
            }
            base.clone()
        });
        tracing::info!("Setting URL: {url}");
        if let Some(result) = remote_unit(&driver, "launchBrowser", json!({ "url": url })) {
            return result;
        }
        let page = &session(&driver)?.page;
        block_on(page.goto(&url, idle())).map(|_| ()).map_err(err)
    }

    pub fn close_browser(&self, driver: SlimObject) {
        if remote(&driver).is_some() {
            if let Some(Err(e)) = remote_unit(&driver, "closeBrowser", json!({})) {
                tracing::error!("Error in closing browser: {e}");
            } else {
                tracing::info!("Closing browser.");
            }
            REMOTE.with(|current| *current.borrow_mut() = None);
            return;
        }
        match session(&driver).and_then(Session::close) {
            Ok(()) => tracing::info!("Closing browser."),
            Err(e) => tracing::error!("Error in closing browser: {e}"),
        }
    }

    pub fn clear_driver(&self, driver: SlimObject) {
        self.close_browser(driver);
    }

    // ------------------------------------------------------------ actions

    pub fn click(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "click",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.click(None)).map_err(err)?;
        wait_until_idle(&driver)
    }

    pub fn click_all(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "clickAll",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        let all = locator(&element_identifier, &find_by, &driver)?;
        block_on(async {
            for i in 0..all.count().await.map_err(err)? {
                all.nth(i as i32).click(None).await.map_err(err)?;
            }
            Ok::<(), String>(())
        })?;
        wait_until_idle(&driver)
    }

    pub fn click_by_index(
        &self,
        element_identifier: String,
        find_by: String,
        index: i32,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "clickByIndex",
            json!({ "identifier": element_identifier, "findBy": find_by, "index": index }),
        ) {
            return result;
        }
        block_on(
            locator(&element_identifier, &find_by, &driver)?
                .nth(index)
                .click(None),
        )
        .map_err(err)?;
        wait_until_idle(&driver)
    }

    pub fn mouse_hover(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "mouseHover",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.hover(None)).map_err(err)
    }

    pub fn mouse_click(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "mouseClick",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        let element = first(&element_identifier, &find_by, &driver)?;
        block_on(async {
            element.hover(None).await.map_err(err)?;
            element.click(None).await.map_err(err)
        })?;
        wait_until_idle(&driver)
    }

    /// Fills the first matching element. The 5-argument form with a position
    /// is dispatched by [`Ui`].
    pub fn send_keys(
        &self,
        element_identifier: String,
        find_by: String,
        text: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "sendKeys",
            json!({ "identifier": element_identifier, "findBy": find_by, "text": text }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.fill(&text, None)).map_err(err)
    }

    /// Presses a key combination on the element, e.g. Control+A, Enter, Tab.
    pub fn send_control_key(
        &self,
        element_identifier: String,
        find_by: String,
        key: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "sendControlKey",
            json!({ "identifier": element_identifier, "findBy": find_by, "key": key }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.press(&key, None)).map_err(err)
    }

    pub fn press_key(&self, key: String, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "pressKey", json!({ "key": key })) {
            return result;
        }
        let page = &session(&driver)?.page;
        block_on(page.keyboard().press(&key, None)).map_err(err)
    }

    pub fn clear_value(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "clearValue",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.clear(None)).map_err(err)
    }

    pub fn select_dropdown_value(
        &self,
        element_identifier: String,
        find_by: String,
        value: String,
        driver: SlimObject,
    ) -> Result<bool, String> {
        if let Some(result) = remote_bool(
            &driver,
            "selectDropdownValue",
            json!({ "identifier": element_identifier, "findBy": find_by, "value": value }),
        ) {
            return result;
        }
        let select = first(&element_identifier, &find_by, &driver)?;
        match block_on(select.select_option(SelectOption::Label(value.clone()), None)) {
            Ok(_) => Ok(true),
            Err(e) => {
                tracing::error!("Could not select {value}: {e}");
                Ok(false)
            }
        }
    }

    pub fn select_dropdown_value_by_index(
        &self,
        element_identifier: String,
        find_by: String,
        index: usize,
        driver: SlimObject,
    ) -> Result<bool, String> {
        if let Some(result) = remote_bool(
            &driver,
            "selectDropdownValueByIndex",
            json!({ "identifier": element_identifier, "findBy": find_by, "index": index }),
        ) {
            return result;
        }
        let select = first(&element_identifier, &find_by, &driver)?;
        match block_on(select.select_option(SelectOption::Index(index), None)) {
            Ok(_) => Ok(true),
            Err(e) => {
                tracing::error!("Could not select index {index}: {e}");
                Ok(false)
            }
        }
    }

    // --------------------------------------------------------------- read

    pub fn get_text(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "getText",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.inner_text()).map_err(err)
    }

    pub fn get_value(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "getValue",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.input_value(None)).map_err(err)
    }

    pub fn get_values(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "getValues",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        let texts = block_on(locator(&element_identifier, &find_by, &driver)?.all_inner_texts())
            .map_err(err)?;
        Ok(texts.join(","))
    }

    pub fn get_count_of_elements(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<usize, String> {
        if let Some(remote) = remote(&driver) {
            return remote
                .call_string(
                    "getCountOfElements",
                    json!({ "identifier": element_identifier, "findBy": find_by }),
                )?
                .parse()
                .map_err(|error| format!("Invalid count: {error}"));
        }
        block_on(locator(&element_identifier, &find_by, &driver)?.count()).map_err(err)
    }

    pub fn get_element_attribute(
        &self,
        element_identifier: String,
        find_by: String,
        attribute: String,
        driver: SlimObject,
    ) -> Result<Option<String>, String> {
        if let Some(remote) = remote(&driver) {
            let value = remote.call(
                "getElementAttribute",
                json!({ "identifier": element_identifier, "findBy": find_by, "attribute": attribute }),
            )?;
            return Ok(value.as_str().map(str::to_string));
        }
        block_on(first(&element_identifier, &find_by, &driver)?.get_attribute(&attribute))
            .map_err(err)
    }

    /// Note the argument order (findBy first), kept from the Java fixture.
    pub fn inner_html_code(
        &self,
        find_by: String,
        element: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "innerHtmlCode",
            json!({ "element": element, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element, &find_by, &driver)?.inner_html()).map_err(err)
    }

    pub fn get_list_contents_by_identifier(
        &self,
        element_identifier: String,
        find_by: String,
        separator: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "getListContentsByIdentifier",
            json!({ "identifier": element_identifier, "findBy": find_by, "separator": separator }),
        ) {
            return result;
        }
        let texts = block_on(locator(&element_identifier, &find_by, &driver)?.all_inner_texts())
            .map_err(err)?;
        Ok(texts.join(&separator))
    }

    pub fn get_page_title(&self, driver: SlimObject) -> Result<String, String> {
        if let Some(result) = remote_string(&driver, "getPageTitle", json!({})) {
            return result;
        }
        block_on(session(&driver)?.page.title()).map_err(err)
    }

    pub fn get_window_title(&self, driver: SlimObject) -> Result<String, String> {
        self.get_page_title(driver)
    }

    pub fn current_url(&self, driver: SlimObject) -> Result<String, String> {
        if let Some(result) = remote_string(&driver, "currentUrl", json!({})) {
            return result;
        }
        Ok(session(&driver)?.page.url())
    }

    pub fn is_element_present(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<bool, String> {
        if let Some(result) = remote_bool(
            &driver,
            "isElementPresent",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        Ok(block_on(locator(&element_identifier, &find_by, &driver)?.count()).map_err(err)? > 0)
    }

    pub fn is_element_displayed(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "isElementDisplayed",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.is_visible())
            .map(|v| v.to_string())
            .map_err(err)
    }

    pub fn is_element_enabled(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "isElementEnabled",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.is_enabled())
            .map(|v| v.to_string())
            .map_err(err)
    }

    pub fn is_element_selected(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "isElementSelected",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        block_on(first(&element_identifier, &find_by, &driver)?.is_checked())
            .map(|v| v.to_string())
            .map_err(err)
    }

    // ------------------------------------------------------------ dialogs

    /// `accept` (default) or `dismiss`: how the next dialogs are answered.
    /// Call it before the action that opens the dialog.
    pub fn set_dialog_action(&self, action: String, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "setDialogAction", json!({ "action": action })) {
            return result;
        }
        let action = match action.to_lowercase().as_str() {
            "accept" => DialogAction::Accept,
            "dismiss" => DialogAction::Dismiss,
            other => return Err(format!("Unsupported dialog action: {other}")),
        };
        session(&driver)?.dialogs().action = action;
        Ok(())
    }

    /// True when a dialog opened since the last accept/dismiss/promptAlert.
    pub fn is_alert_present(&self, driver: SlimObject) -> Result<bool, String> {
        if let Some(result) = remote_bool(&driver, "isAlertPresent", json!({})) {
            return result;
        }
        Ok(session(&driver)?.dialogs().last_message.is_some())
    }

    pub fn get_popup_message(&self, driver: SlimObject) -> Result<String, String> {
        if let Some(result) = remote_string(&driver, "getPopupMessage", json!({})) {
            return result;
        }
        Ok(session(&driver)?
            .dialogs()
            .last_message
            .clone()
            .unwrap_or_default())
    }

    /// Dialogs are answered when they open (see `setDialogAction`); this
    /// clears the recorded dialog.
    pub fn accept_alert(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "acceptAlert", json!({})) {
            return result;
        }
        session(&driver)?.dialogs().last_message = None;
        Ok(())
    }

    /// Text typed into the next prompt dialogs. Call it before the action that
    /// opens the prompt.
    pub fn prompt_alert(&self, text: String, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "promptAlert", json!({ "text": text })) {
            return result;
        }
        let mut dialogs = session(&driver)?.dialogs();
        dialogs.action = DialogAction::Accept;
        dialogs.prompt_text = Some(text);
        dialogs.last_message = None;
        Ok(())
    }

    /// Dialogs are answered when they open (see `setDialogAction`); this
    /// clears the recorded dialog.
    pub fn dismiss_alert(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "dismissAlert", json!({})) {
            return result;
        }
        session(&driver)?.dialogs().last_message = None;
        Ok(())
    }

    // --------------------------------------------------------- navigation

    pub fn wait(&self, seconds: i64) {
        sleep_seconds(seconds);
    }

    pub fn navigate_back(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "navigateBack", json!({})) {
            return result;
        }
        block_on(session(&driver)?.page.go_back(idle()))
            .map(|_| ())
            .map_err(err)
    }

    pub fn navigate_forward(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "navigateForward", json!({})) {
            return result;
        }
        block_on(session(&driver)?.page.go_forward(idle()))
            .map(|_| ())
            .map_err(err)
    }

    pub fn refresh(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "refresh", json!({})) {
            return result;
        }
        block_on(session(&driver)?.page.reload(idle()))
            .map(|_| ())
            .map_err(err)
    }

    pub fn navigate_to_url(&self, page_url: String, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "navigateToUrl", json!({ "url": page_url })) {
            return result;
        }
        block_on(session(&driver)?.page.goto(&page_url, idle()))
            .map(|_| ())
            .map_err(err)
    }

    pub fn delete_all_cookies(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "deleteAllCookies", json!({})) {
            return result;
        }
        block_on(session(&driver)?.context().clear_cookies(None)).map_err(err)
    }

    pub fn select_browser_tab(&self, tab_index: String, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "selectBrowserTab",
            json!({ "tabIndex": tab_index }),
        ) {
            return result;
        }
        let index = parse_int(&tab_index)?;
        let pages = session(&driver)?.context().pages();
        let page = usize::try_from(index)
            .ok()
            .and_then(|i| pages.get(i))
            .ok_or_else(|| format!("No browser tab {index}; {} open", pages.len()))?;
        block_on(page.bring_to_front()).map_err(err)
    }

    /// Playwright locators pierce frames through frame locators; this only
    /// checks that the frame exists so that old pages keep working.
    pub fn switch_to_frame(
        &self,
        element_identifier: String,
        find_by: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "switchToFrame",
            json!({ "identifier": element_identifier, "findBy": find_by }),
        ) {
            return result;
        }
        let frame = first(&element_identifier, &find_by, &driver)?;
        let options = WaitForOptions::builder()
            .state(WaitForState::Attached)
            .build();
        block_on(frame.wait_for(options)).map_err(err)?;
        tracing::info!(
            "Frame {element_identifier} found. Playwright pierces frames through frameLocator."
        );
        Ok(())
    }

    pub fn scroll_down(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "scrollDown", json!({})) {
            return result;
        }
        block_on(
            session(&driver)?
                .page
                .evaluate_expression("window.scrollTo(0, document.body.scrollHeight)"),
        )
        .map_err(err)
    }

    pub fn scroll_up(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "scrollUp", json!({})) {
            return result;
        }
        block_on(
            session(&driver)?
                .page
                .evaluate_expression("window.scrollTo(0, 0)"),
        )
        .map_err(err)
    }

    /// Submits the first form whose `action` attribute equals `action` and
    /// waits for the page it loads. Does nothing when no form matches.
    pub fn form_submit(&self, action: String, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "formSubmit", json!({ "action": action })) {
            return result;
        }
        let script = "action => { for (const form of document.querySelectorAll('form')) { if (form.getAttribute('action') === action) { form.submit(); return true; } } return false; }";
        let page = &session(&driver)?.page;
        block_on(async {
            let loaded = page
                .expect_event("load", Some(session::NAVIGATION_TIMEOUT_MS))
                .await
                .map_err(err)?;
            let submitted: bool = page.evaluate(script, action).await.map_err(err)?;
            if submitted {
                loaded.wait().await.map_err(err)?;
                page.wait_for_load_state(Some(WaitUntil::NetworkIdle))
                    .await
                    .map_err(err)?;
            }
            Ok(())
        })
    }

    /// Full-page PNG screenshot; `.png` is added when missing and missing
    /// folders are created.
    pub fn take_screenshot(&self, file_name: String, driver: SlimObject) -> Result<(), String> {
        if let Some(remote) = remote(&driver) {
            return remote.save_screenshot(&file_name);
        }
        let path = if file_name.ends_with(".png") {
            PathBuf::from(&file_name)
        } else {
            PathBuf::from(format!("{file_name}.png"))
        };
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let options = ScreenshotOptions::builder().full_page(true).build();
        block_on(session(&driver)?.page.screenshot_to_file(&path, options))
            .map(|_| ())
            .map_err(err)
    }

    // -------------------------------------------------------------- waits

    pub fn wait_for_element_to_be_displayed(
        &self,
        element_identifier: String,
        find_by: String,
        time_out: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "waitForElementToBeDisplayed",
            json!({ "identifier": element_identifier, "findBy": find_by, "timeOut": time_out }),
        ) {
            return result;
        }
        let options = WaitForOptions::builder()
            .state(WaitForState::Visible)
            .timeout(seconds_to_ms(&time_out)?)
            .build();
        block_on(first(&element_identifier, &find_by, &driver)?.wait_for(options)).map_err(err)
    }

    pub fn wait_for_element_to_be_clickable(
        &self,
        element_identifier: String,
        find_by: String,
        time_out: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        self.wait_for_element_to_be_displayed(element_identifier, find_by, time_out, driver)
    }

    /// Polls once a second; returns without error when the timeout passes.
    pub fn wait_for_element_to_be_enabled(
        &self,
        element_identifier: String,
        find_by: String,
        time_out: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "waitForElementToBeEnabled",
            json!({ "identifier": element_identifier, "findBy": find_by, "timeOut": time_out }),
        ) {
            return result;
        }
        let element = first(&element_identifier, &find_by, &driver)?;
        let end = Instant::now() + Duration::from_millis(seconds_to_ms(&time_out)? as u64);
        while !block_on(element.is_enabled()).unwrap_or(false) && Instant::now() < end {
            sleep_seconds(1);
        }
        Ok(())
    }

    pub fn wait_for_element_to_disappear(
        &self,
        element_identifier: String,
        find_by: String,
        time_out: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "waitForElementToDisappear",
            json!({ "identifier": element_identifier, "findBy": find_by, "timeOut": time_out }),
        ) {
            return result;
        }
        let options = WaitForOptions::builder()
            .state(WaitForState::Hidden)
            .timeout(seconds_to_ms(&time_out)?)
            .build();
        block_on(first(&element_identifier, &find_by, &driver)?.wait_for(options)).map_err(err)
    }

    /// "true" when the element's text contains `text` before the timeout, else "false".
    pub fn wait_for_text_to_be_present_in_element(
        &self,
        element_identifier: String,
        find_by: String,
        text: String,
        time_out: String,
        driver: SlimObject,
    ) -> Result<String, String> {
        if let Some(result) = remote_string(
            &driver,
            "waitForTextToBePresentInElement",
            json!({
                "identifier": element_identifier,
                "findBy": find_by,
                "text": text,
                "timeOut": time_out
            }),
        ) {
            return result;
        }
        let element = first(&element_identifier, &find_by, &driver)?;
        let end = Instant::now() + Duration::from_millis(seconds_to_ms(&time_out)? as u64);
        while Instant::now() < end {
            if block_on(element.inner_text()).is_ok_and(|current| current.contains(&text)) {
                return Ok("true".into());
            }
            sleep_seconds(1);
        }
        Ok("false".into())
    }

    pub fn wait_for_page_load(&self, driver: SlimObject) -> Result<(), String> {
        if let Some(result) = remote_unit(&driver, "waitForPageLoad", json!({})) {
            return result;
        }
        block_on(
            session(&driver)?
                .page
                .wait_for_load_state(Some(WaitUntil::NetworkIdle)),
        )
        .map_err(err)
    }

    // ------------------------------------------------------------- tables

    /// Remembers the table with the given attribute for the table helpers below.
    pub fn get_table(
        &self,
        attribute_name: String,
        attribute_value: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "getTable",
            json!({ "attributeName": attribute_name, "attributeValue": attribute_value }),
        ) {
            return result;
        }
        let name = require_safe_css_attribute_name(&attribute_name)?;
        let selector = format!(
            "table[{name}=\"{}\"]",
            css_quoted_attribute_value(&attribute_value)
        );
        let located = session(&driver)?.page.locator(selector).first();
        TABLE.with(|table| *table.borrow_mut() = Some(located));
        Ok(())
    }

    pub fn get_table_row_count(&self) -> Result<String, String> {
        if let Some(remote) = active_remote() {
            return remote.call_string("getTableRowCount", json!({}));
        }
        Ok(block_on(table()?.locator("tr").count())
            .map_err(err)?
            .to_string())
    }

    pub fn get_table_column_count_in_row(
        &self,
        row_index: i32,
        _driver: SlimObject,
    ) -> Result<usize, String> {
        if let Some(remote) = active_remote() {
            return remote
                .call_string("getTableColumnCountInRow", json!({ "rowIndex": row_index }))?
                .parse()
                .map_err(|error| format!("Invalid count: {error}"));
        }
        block_on(cells(&table()?.locator("tr").nth(row_index)).count()).map_err(err)
    }

    pub fn get_table_cell_value(&self, row: String, col: String) -> Result<String, String> {
        if let Some(remote) = active_remote() {
            return remote.call_string("getTableCellValue", json!({ "row": row, "col": col }));
        }
        let cell = cells(&table()?.locator("tr").nth(parse_int(&row)?)).nth(parse_int(&col)?);
        block_on(cell.inner_text()).map_err(err)
    }

    pub fn get_table_column_values_in_row(
        &self,
        row_index: i32,
        separator: String,
    ) -> Result<String, String> {
        if let Some(remote) = active_remote() {
            return remote.call_string(
                "getTableColumnValuesInRow",
                json!({ "rowIndex": row_index, "separator": separator }),
            );
        }
        let texts = block_on(cells(&table()?.locator("tr").nth(row_index)).all_inner_texts())
            .map_err(err)?;
        Ok(texts.join(&separator))
    }

    pub fn get_header_values(&self, separator: String) -> Result<String, String> {
        if let Some(remote) = active_remote() {
            return remote.call_string("getHeaderValues", json!({ "separator": separator }));
        }
        Ok(block_on(table()?.locator("th").all_inner_texts())
            .map_err(err)?
            .join(&separator))
    }

    pub fn get_table_contents(&self, separator: String) -> Result<String, String> {
        if let Some(remote) = active_remote() {
            return remote.call_string("getTableContents", json!({ "separator": separator }));
        }
        let rows = table()?.locator("tr");
        block_on(async {
            let mut lines = Vec::new();
            for i in 0..rows.count().await.map_err(err)? {
                lines.push(
                    cells(&rows.nth(i as i32))
                        .all_inner_texts()
                        .await
                        .map_err(err)?
                        .join(&separator),
                );
            }
            Ok(lines.join("\n"))
        })
    }

    pub fn get_table_column_contents(
        &self,
        index: String,
        separator: String,
    ) -> Result<String, String> {
        if let Some(remote) = active_remote() {
            return remote.call_string(
                "getTableColumnContents",
                json!({ "index": index, "separator": separator }),
            );
        }
        let column = parse_int(&index)?;
        let rows = table()?.locator("tr");
        block_on(async {
            let mut values = Vec::new();
            for i in 0..rows.count().await.map_err(err)? {
                let row_cells = cells(&rows.nth(i as i32));
                if row_cells.count().await.map_err(err)? as i64 > i64::from(column) {
                    values.push(row_cells.nth(column).inner_text().await.map_err(err)?);
                }
            }
            Ok(values.join(&separator))
        })
    }

    pub fn click_element_in_table_cell(
        &self,
        row_index: String,
        column_index: String,
        element_identifier: String,
        find_by: String,
    ) -> Result<(), String> {
        if let Some(remote) = active_remote() {
            return remote.call_unit(
                "clickElementInTableCell",
                json!({
                    "rowIndex": row_index,
                    "columnIndex": column_index,
                    "elementIdentifier": element_identifier,
                    "findBy": find_by
                }),
            );
        }
        let cell = cells(&table()?.locator("tr").nth(parse_int(&row_index)?))
            .nth(parse_int(&column_index)?);
        block_on(
            cell.locator(selector(&element_identifier, &find_by)?)
                .first()
                .click(None),
        )
        .map_err(err)?;
        let page = table()?.page().map_err(err)?;
        block_on(page.wait_for_load_state(Some(WaitUntil::NetworkIdle))).map_err(err)
    }

    /// Index of the first row whose cell in `column_index` equals `value`, or "-1".
    pub fn get_table_row_index_by_cell_value(
        &self,
        column_index: String,
        value: String,
    ) -> Result<String, String> {
        if let Some(remote) = active_remote() {
            return remote.call_string(
                "getTableRowIndexByCellValue",
                json!({ "columnIndex": column_index, "value": value }),
            );
        }
        let column = parse_int(&column_index)?;
        let rows = table()?.locator("tr");
        block_on(async {
            for i in 0..rows.count().await.map_err(err)? {
                let row_cells = cells(&rows.nth(i as i32));
                if row_cells.count().await.map_err(err)? as i64 > i64::from(column)
                    && row_cells
                        .nth(column)
                        .inner_text()
                        .await
                        .map_err(err)?
                        .trim()
                        == value
                {
                    return Ok(i.to_string());
                }
            }
            Ok("-1".into())
        })
    }
}

impl UiCore {
    /// `sendKeys;|identifier|findBy|position|text|$driver|`: fills the
    /// element at `position` among the matches.
    pub fn send_keys_at(
        &self,
        element_identifier: String,
        find_by: String,
        position: i32,
        text: String,
        driver: SlimObject,
    ) -> Result<(), String> {
        if let Some(result) = remote_unit(
            &driver,
            "sendKeysAt",
            json!({
                "identifier": element_identifier,
                "findBy": find_by,
                "position": position,
                "text": text
            }),
        ) {
            return result;
        }
        block_on(
            locator(&element_identifier, &find_by, &driver)?
                .nth(position)
                .fill(&text, None),
        )
        .map_err(err)
    }
}

/// The class registered as `utils.UI`. It adds the Java overloads that the
/// `#[fixture]` macro cannot express (one Rust method per name and arity).
#[derive(Default)]
pub struct Ui {
    core: UiCore,
}

impl ClassPath for Ui {
    fn class_path() -> String {
        "utils.UI".into()
    }
}

impl Constructor for Ui {
    fn construct(args: Vec<SlimValue>) -> Result<Self, ConstructorError> {
        if args.is_empty() {
            Ok(Ui::default())
        } else {
            Err(ConstructorError::NoConstructor)
        }
    }
}

impl SlimFixture for Ui {
    fn execute_method(
        &mut self,
        method: &str,
        args: Vec<SlimValue>,
    ) -> Result<SlimValue, ExecuteMethodError> {
        if method == "send_keys" && args.len() == 5 {
            let mut args = args.into_iter();
            let mut next = || args.next().expect("argument count checked");
            let identifier = String::from_slim_value(next())?;
            let find_by = String::from_slim_value(next())?;
            let position = i32::from_slim_value(next())?;
            let text = String::from_slim_value(next())?;
            let driver = SlimObject::from_slim_value(next())?;
            return self
                .core
                .send_keys_at(identifier, find_by, position, text, driver)
                .into_slim_value();
        }
        self.core.execute_method(method, args)
    }
}
