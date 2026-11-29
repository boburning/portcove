//! Qualification-only windows exercise the existing command/origin guards.
//! No additional capability or privileged command is granted to these windows.

use std::sync::atomic::{AtomicBool, Ordering};

static MAIN_FIXTURE_NAVIGATION: AtomicBool = AtomicBool::new(false);

fn take_fixture_navigation(
    label: &str,
    url: &tauri::Url,
    fixture: &tauri::Url,
    armed: &AtomicBool,
) -> bool {
    label == "main" && url == fixture && armed.swap(false, Ordering::SeqCst)
}

pub fn take_main_fixture_navigation(label: &str, url: &tauri::Url) -> bool {
    fixture_url().ok().flatten().is_some_and(|fixture| {
        take_fixture_navigation(label, url, &fixture, &MAIN_FIXTURE_NAVIGATION)
    })
}

fn fixture_url() -> Result<Option<tauri::Url>, String> {
    let Some(value) = std::env::var_os("PORTCOVE_WEBVIEW_BOUNDARY_FIXTURE_URL") else {
        return Ok(None);
    };
    let url = tauri::Url::parse(&value.to_string_lossy()).map_err(|error| error.to_string())?;
    if url.scheme() != "http"
        || url.host_str() != Some("127.0.0.1")
        || url.port().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Boundary fixture requires an explicit loopback HTTP port".into());
    }
    Ok(Some(url))
}

pub fn validate_fixture() -> Result<(), String> {
    fixture_url().map(|_| ())
}

pub async fn create_boundary_windows<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<(), String> {
    let url = fixture_url()?.ok_or("boundary fixture is inactive")?;
    on_main_thread(app, move |app| {
        create_owner(app)?;
        crate::webview_environment::build_window(
            app,
            tauri::WebviewWindowBuilder::new(
                app,
                "boundary-remote",
                tauri::WebviewUrl::External(url),
            )
            .title("Portcove owned remote boundary fixture"),
        )?;
        Ok(())
    })
    .await
}

/// WebView2 environments are created on the main thread, as for the main window.
async fn on_main_thread<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    create: impl FnOnce(&tauri::AppHandle<R>) -> tauri::Result<()> + Send + 'static,
) -> Result<(), String> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = sender.send(create(&handle).map_err(|error| error.to_string()));
    })
    .map_err(|error| error.to_string())?;
    receiver
        .await
        .map_err(|_| "fixture window creation was interrupted".to_owned())?
}

fn create_owner<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> tauri::Result<()> {
    crate::webview_environment::build_window(
        app,
        tauri::WebviewWindowBuilder::new(
            app,
            "boundary-secondary",
            tauri::WebviewUrl::App("index.html".into()),
        )
        .use_https_scheme(
            app.config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main")
                .is_some_and(|window| window.use_https_scheme),
        )
        .title("Portcove owned secondary boundary fixture"),
    )?;
    Ok(())
}

// Only the guarded main window can request these synthetic fixture operations.
// No core operation, filesystem payload, or production command is exposed.
pub fn queue_boundary_reply<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    callback: tauri::ipc::JavaScriptChannelId,
) -> Result<(), String> {
    use tauri::Manager;
    let owner = app
        .get_webview_window("boundary-secondary")
        .ok_or("owned boundary fixture is absent")?;
    callback
        .channel_on::<_, String>(owner.as_ref().clone())
        .send(format!("PORTCOVE_SYNTHETIC_QUEUE:{}", "Q".repeat(65536)))
        .map_err(|error| error.to_string())
}

pub async fn recreate_boundary_owner<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<(), String> {
    use tauri::Manager;
    if app.get_webview_window("boundary-secondary").is_some() {
        return Err("close the existing owned fixture first".into());
    }
    on_main_thread(app, |app| create_owner(app)).await
}

pub fn handles(command: &str) -> bool {
    matches!(
        command,
        "create_boundary_windows"
            | "queue_boundary_reply"
            | "recreate_boundary_owner"
            | "arm_boundary_main_navigation"
    )
}

pub fn dispatch<R: tauri::Runtime>(invoke: tauri::ipc::Invoke<R>) -> bool {
    if std::env::var_os("PORTCOVE_WEBVIEW_BOUNDARY_FIXTURE_URL").is_none() {
        invoke.resolver.reject("boundary fixture is inactive");
        return true;
    }
    use tauri::Manager;
    let command = invoke.message.command().to_owned();
    let app = invoke.message.webview_ref().app_handle().clone();
    if command == "arm_boundary_main_navigation" {
        let result = fixture_url().and_then(|fixture| {
            fixture.ok_or("boundary fixture is inactive")?;
            MAIN_FIXTURE_NAVIGATION.store(true, Ordering::SeqCst);
            Ok(())
        });
        invoke.resolver.respond(result.map_err(Into::into));
    } else if command == "queue_boundary_reply" {
        let callback = match invoke.message.payload() {
            tauri::ipc::InvokeBody::Json(value) => value
                .get("callback")
                .and_then(serde_json::Value::as_str)
                .ok_or("fixed fixture callback is required")
                .and_then(|value| value.parse::<tauri::ipc::JavaScriptChannelId>()),
            _ => Err("fixed fixture requires a JSON callback"),
        };
        invoke.resolver.respond(
            callback
                .map_err(str::to_owned)
                .and_then(|callback| queue_boundary_reply(app, callback))
                .map_err(Into::into),
        );
    } else {
        tauri::async_runtime::spawn(async move {
            let result = match command.as_str() {
                "create_boundary_windows" => create_boundary_windows(app).await,
                "recreate_boundary_owner" => recreate_boundary_owner(app).await,
                _ => Err("unknown boundary fixture operation".into()),
            };
            invoke.resolver.respond(result.map_err(Into::into));
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_fixture_navigation_requires_exact_target_and_consumes_one_arm() {
        let fixture = tauri::Url::parse("http://127.0.0.1:34567/untrusted").unwrap();
        let armed = AtomicBool::new(false);
        assert!(!take_fixture_navigation("main", &fixture, &fixture, &armed));
        armed.store(true, Ordering::SeqCst);
        assert!(!take_fixture_navigation(
            "secondary",
            &fixture,
            &fixture,
            &armed
        ));
        for other in [
            "http://127.0.0.1:34568/untrusted",
            "http://127.0.0.1:34567/other",
            "https://127.0.0.1:34567/untrusted",
        ] {
            assert!(!take_fixture_navigation(
                "main",
                &tauri::Url::parse(other).unwrap(),
                &fixture,
                &armed
            ));
        }
        assert!(take_fixture_navigation("main", &fixture, &fixture, &armed));
        assert!(!take_fixture_navigation("main", &fixture, &fixture, &armed));
    }
}
