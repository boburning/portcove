//! Creation-time WebView2 environment options Portcove sets on Windows.
//!
//! Wry creates a default WebView2 environment unless it is given one, and the
//! default leaves `IsCustomCrashReportingEnabled` false. With that default,
//! WebView2 runtime crash dumps follow the operating system's diagnostic-data
//! consent and can be sent to Microsoft. Portcove sets the documented option to
//! `true`, which stops WebView2 from uploading those crash reports; Portcove
//! does not collect or upload them either.
//!
//! Every webview that shares the user data folder must be created with the
//! same environment options, or WebView2 refuses the second environment. Every
//! Portcove window is therefore built through [`build_window`], which creates
//! the environment with [`environment_options`]. The rest of the options repeat
//! Wry's own defaults for this configuration so that nothing else changes:
//! Wry's default browser arguments (including its existing SmartScreen and
//! mini-menu feature switches), the user's UI language, the default scroll bar
//! and disabled browser extensions.
//!
//! This option does not control the other diagnostic data the WebView2 runtime
//! sends under Windows' own settings, runtime updates through Microsoft Edge
//! Update, or operating-system traffic. See `docs/PRIVACY.md`.

use tauri::{Manager, Runtime, WebviewWindow, WebviewWindowBuilder};

/// Wry 0.57's own default `AdditionalBrowserArguments` when none are supplied
/// and neither autoplay nor a proxy is configured. A custom environment
/// replaces Wry's defaults, so they are repeated here unchanged.
#[cfg(windows)]
pub(crate) const WRY_DEFAULT_BROWSER_ARGUMENTS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

/// Takes the configured main window out of Tauri's automatic creation, so
/// that setup can create it with Portcove's WebView2 environment. The reviewed
/// configuration in `tauri.conf.json` still declares the window and its
/// options; only the moment of creation moves.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn defer_main_window(
    config: &mut tauri::Config,
) -> Option<tauri::utils::config::WindowConfig> {
    let window = config
        .app
        .windows
        .iter_mut()
        .find(|window| window.label == crate::transport::MAIN_WINDOW_LABEL && window.create)?;
    let deferred = window.clone();
    window.create = false;
    Some(deferred)
}

/// Builds a window with the shared WebView2 environment on Windows. Must run
/// on the main thread, like Tauri's own creation of configured windows.
#[cfg_attr(
    not(any(windows, feature = "native-compatibility-qualification")),
    allow(dead_code)
)]
pub(crate) fn build_window<'a, R: Runtime, M: Manager<R>>(
    manager: &'a M,
    builder: WebviewWindowBuilder<'a, R, M>,
) -> tauri::Result<WebviewWindow<R>> {
    #[cfg(windows)]
    {
        // Tauri chooses the same folder when none is given; naming it here keeps
        // the environment and Tauri's web context on one folder.
        let data_directory = manager.path().app_local_data_dir()?;
        std::fs::create_dir_all(&data_directory)?;
        let environment = webview2::create_environment(&data_directory)
            .map_err(|error| tauri::Error::Io(std::io::Error::other(error)))?;
        let window = builder
            .data_directory(data_directory)
            .with_environment(environment)
            .build()?;
        tracing::info!(
            operation_id = "webview-environment",
            custom_crash_reporting = true,
            "created webview with Portcove's WebView2 environment"
        );
        Ok(window)
    }
    #[cfg(not(windows))]
    {
        let _ = manager;
        builder.build()
    }
}

/// Creates the deferred main window from its reviewed configuration.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn create_main_window<R: Runtime>(
    app: &tauri::AppHandle<R>,
    config: &tauri::utils::config::WindowConfig,
) -> tauri::Result<WebviewWindow<R>> {
    build_window(app, WebviewWindowBuilder::from_config(app, config)?)
}

/// The values Portcove asks WebView2 to use. Kept separate from creation so the
/// Windows unit test can read them back through the COM option interfaces.
#[cfg(windows)]
pub(crate) mod webview2 {
    use std::{marker::PhantomData, path::Path, rc::Rc, sync::mpsc};

    use webview2_com::{
        CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler,
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_SCROLLBAR_STYLE_DEFAULT, CreateCoreWebView2EnvironmentWithOptions,
            ICoreWebView2Environment, ICoreWebView2EnvironmentOptions,
        },
    };
    use windows::{
        Win32::{
            Foundation::{E_POINTER, E_UNEXPECTED},
            Globalization::{
                GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES,
                MAX_LOCALE_NAME,
            },
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        },
        core::{HSTRING, PCWSTR},
    };

    use super::WRY_DEFAULT_BROWSER_ARGUMENTS;

    /// Owns a COM initialization on the thread that creates and uses WebView2.
    pub(crate) struct UiThreadApartment(PhantomData<Rc<()>>);

    impl UiThreadApartment {
        pub(crate) fn enter() -> windows::core::Result<Self> {
            // Both S_OK and S_FALSE acquire one initialization to release.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
            Ok(Self(PhantomData))
        }
    }

    impl Drop for UiThreadApartment {
        fn drop(&mut self) {
            // The guard cannot move to another thread.
            unsafe { CoUninitialize() };
        }
    }

    fn user_language() -> String {
        // Same lookup as Wry's default environment.
        let mut language = [0; MAX_LOCALE_NAME as usize];
        let length = unsafe {
            LCIDToLocaleName(
                u32::from(GetUserDefaultUILanguage()),
                Some(&mut language),
                LOCALE_ALLOW_NEUTRAL_NAMES,
            )
        };
        let length = usize::try_from(length)
            .unwrap_or_default()
            .saturating_sub(1);
        String::from_utf16_lossy(&language[..length.min(language.len())])
    }

    pub(crate) fn environment_options() -> CoreWebView2EnvironmentOptions {
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe {
            options.set_additional_browser_arguments(WRY_DEFAULT_BROWSER_ARGUMENTS.to_owned());
            options.set_are_browser_extensions_enabled(false);
            options.set_language(user_language());
            options.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_DEFAULT);
            // Documented: true stops WebView2 from sending crash reports to
            // Microsoft. Crash dumps stay in the user data folder's local
            // Crashpad directory; Portcove neither reads nor uploads them.
            options.set_is_custom_crash_reporting_enabled(true);
        }
        options
    }

    pub(crate) fn create_environment(
        data_directory: &Path,
    ) -> Result<ICoreWebView2Environment, String> {
        let options = ICoreWebView2EnvironmentOptions::from(environment_options());
        let folder = HSTRING::from(data_directory.as_os_str());
        let (sender, receiver) = mpsc::channel();
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &folder,
                &options,
                &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                    move |error_code, environment| {
                        let result = error_code.and_then(|()| {
                            environment.ok_or_else(|| windows::core::Error::from(E_POINTER))
                        });
                        sender
                            .send(result)
                            .map_err(|_| windows::core::Error::from(E_UNEXPECTED))
                    },
                )),
            )
            .map_err(|error| format!("could not start the WebView2 environment: {error}"))?;
        }
        webview2_com::wait_with_pump(receiver)
            .map_err(|error| format!("could not wait for the WebView2 environment: {error:?}"))?
            .map_err(|error| format!("could not create the WebView2 environment: {error}"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2EnvironmentOptions3, ICoreWebView2EnvironmentOptions6,
        };
        use windows::Win32::{
            Foundation::CO_E_NOTINITIALIZED,
            System::Com::{
                APTTYPE, APTTYPE_MAINSTA, APTTYPE_STA, APTTYPEQUALIFIER, CoGetApartmentType,
            },
        };
        use windows::core::{BOOL, Interface, PWSTR};

        #[test]
        fn ui_apartment_initializes_a_fresh_thread_and_balances_nested_entries() {
            std::thread::spawn(|| {
                let apartment_type = || {
                    let mut apartment = APTTYPE::default();
                    let mut qualifier = APTTYPEQUALIFIER::default();
                    unsafe { CoGetApartmentType(&mut apartment, &mut qualifier) }?;
                    Ok::<_, windows::core::Error>(apartment)
                };
                assert_eq!(apartment_type().unwrap_err().code(), CO_E_NOTINITIALIZED);

                let apartment = UiThreadApartment::enter().unwrap();
                let nested_apartment = UiThreadApartment::enter().unwrap();
                drop(nested_apartment);
                assert!(matches!(
                    apartment_type().unwrap(),
                    APTTYPE_STA | APTTYPE_MAINSTA
                ));

                drop(apartment);
                assert_eq!(apartment_type().unwrap_err().code(), CO_E_NOTINITIALIZED);
            })
            .join()
            .unwrap();
        }

        #[test]
        fn the_options_reaching_environment_creation_disable_webview2_crash_uploads() {
            // Read through the same COM interfaces CreateCoreWebView2EnvironmentWithOptions uses.
            let options = ICoreWebView2EnvironmentOptions::from(environment_options());
            let third: ICoreWebView2EnvironmentOptions3 = options.cast().unwrap();
            let mut custom = BOOL::default();
            unsafe { third.IsCustomCrashReportingEnabled(&mut custom) }.unwrap();
            assert!(custom.as_bool());

            let mut arguments = PWSTR::null();
            unsafe { options.AdditionalBrowserArguments(&mut arguments) }.unwrap();
            assert_eq!(
                webview2_com::take_pwstr(arguments),
                WRY_DEFAULT_BROWSER_ARGUMENTS
            );
            let sixth: ICoreWebView2EnvironmentOptions6 = options.cast().unwrap();
            let mut extensions = BOOL::default();
            unsafe { sixth.AreBrowserExtensionsEnabled(&mut extensions) }.unwrap();
            assert!(!extensions.as_bool());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configured() -> tauri::Config {
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap()
    }

    #[test]
    fn the_main_window_is_deferred_once_with_its_reviewed_configuration() {
        let mut config = configured();
        let reviewed = config.app.windows[0].clone();
        let deferred = defer_main_window(&mut config).expect("main window is configured");
        assert_eq!(deferred.label, crate::transport::MAIN_WINDOW_LABEL);
        assert!(deferred.create);
        assert_eq!(deferred.title, reviewed.title);
        assert_eq!(deferred.width, reviewed.width);
        assert!(
            !config.app.windows[0].create,
            "Tauri must not also create it"
        );
        assert!(defer_main_window(&mut config).is_none());
    }

    #[test]
    fn configured_options_a_custom_environment_would_ignore_are_absent() {
        // Wry applies these only to an environment it creates itself. A future
        // configuration that needs them must add them to `environment_options`.
        for window in &configured().app.windows {
            assert!(window.additional_browser_args.is_none(), "{}", window.label);
            assert!(window.proxy_url.is_none(), "{}", window.label);
            assert!(!window.browser_extensions_enabled, "{}", window.label);
            assert_eq!(
                window.scroll_bar_style,
                tauri::utils::config::ScrollBarStyle::Default,
                "{}",
                window.label
            );
        }
    }

    #[test]
    fn every_production_window_is_built_with_the_shared_environment() {
        // A second environment with different options would fail on Windows,
        // and one with Wry's defaults would re-enable WebView2 crash uploads.
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut unshared = Vec::new();
        for entry in std::fs::read_dir(source).unwrap() {
            let path = entry.unwrap().path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if !name.ends_with(".rs") || name == "webview_environment.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let builders = text.matches("WebviewWindowBuilder::").count()
                + text.matches("WebviewBuilder::").count();
            if builders > text.matches("build_window(").count() {
                unshared.push(name.to_owned());
            }
        }
        assert!(
            unshared.is_empty(),
            "build windows through webview_environment::build_window: {unshared:?}"
        );
    }
}
