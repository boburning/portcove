//! Hosted Windows observation for recovery when the native credential store is unavailable.

#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::{env, fs, path::PathBuf};

    assert_eq!(env::var("RUNNER_ENVIRONMENT")?, "github-hosted");
    assert_eq!(env::var("GITHUB_JOB")?, "windows_recovery_secure_store");
    let scratch = fs::canonicalize(env::var_os("RUNNER_TEMP").ok_or("missing runner temp")?)?;
    let root = PathBuf::from(env::var_os("PORTCOVE_RECOVERY_STORE_ROOT").ok_or("missing fixture")?);
    let root = fs::canonicalize(root)?;
    assert_eq!(root.parent(), Some(scratch.as_path()));
    assert!(
        root.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("recovery-store-")
    );
    match env::args().nth(1).as_deref() {
        Some("prepare") => prepare(&root),
        Some("observe") => observe(&root),
        _ => Err("expected prepare or observe".into()),
    }
}

#[cfg(windows)]
fn prepare(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    use std::fs;

    use portcove_core::{Library, PortcoveService};

    assert!(fs::read_dir(root)?.next().is_none());
    let source = root.join("library");
    let bundle = root.join("bundle");
    let destination = root.join("restored");
    let service = PortcoveService::new(Library::open(&source)?)?;
    let saves = source.join("user");
    fs::create_dir_all(&saves)?;
    fs::write(saves.join("progress.bin"), b"owned recovery fixture")?;
    let plan = service.plan_library_recovery_bundle(&bundle)?;
    let source_id = service.library().identity()?;
    drop(service);
    let created =
        PortcoveService::create_library_recovery_bundle(&source, &bundle, &plan.plan_sha256)?;
    let review = PortcoveService::plan_library_recovery_restore(&bundle, &destination)?;
    assert_eq!(review.bundle.source_library_id, source_id);
    assert_eq!(review.bundle.receipt_sha256, created.receipt_sha256);
    fs::write(root.join("review.json"), serde_json::to_vec(&review)?)?;
    Ok(())
}

#[cfg(windows)]
fn observe(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    use std::fs;

    use portcove_core::{LibraryRecoveryRestorePlan, MutationState, PortcoveService};

    let bundle = root.join("bundle");
    let destination = root.join("restored");
    let review: LibraryRecoveryRestorePlan =
        serde_json::from_slice(&fs::read(root.join("review.json"))?)?;
    assert!(same_file::is_same_file(&review.bundle.path, &bundle)?);
    assert_eq!(review.destination_root.file_name(), destination.file_name());
    assert!(same_file::is_same_file(
        review.destination_root.parent().unwrap(),
        root
    )?);
    assert!(!destination.exists());
    let before = snapshot(root)?;

    {
        let login = network_logon::Login::start()?;
        let inspected = PortcoveService::inspect_library_recovery_bundle(&bundle).unwrap_err();
        let presentation = inspected.report().presentation;
        assert_eq!(presentation.presentation_key, "credential_store_locked");
        assert_eq!(presentation.mutation_state, MutationState::NoChanges);
        assert!(
            inspected
                .message
                .contains("Windows ERROR_NO_SUCH_LOGON_SESSION")
        );

        let refused = PortcoveService::restore_library_recovery_bundle(
            &bundle,
            &destination,
            &review.plan_sha256,
        )
        .unwrap_err();
        assert_eq!(
            refused.report().presentation.presentation_key,
            "credential_store_locked"
        );
        assert!(
            refused
                .message
                .contains("Windows ERROR_NO_SUCH_LOGON_SESSION")
        );
        drop(login);
    }
    assert!(!destination.exists());
    assert_eq!(snapshot(root)?, before);

    let verified = PortcoveService::inspect_library_recovery_bundle(&bundle)?;
    assert_eq!(verified.bundle_id, review.bundle.bundle_id);
    assert_eq!(verified.source_library_id, review.bundle.source_library_id);
    assert_eq!(verified.receipt_sha256, review.bundle.receipt_sha256);
    assert!(!destination.exists());
    let report = serde_json::json!({
        "outcome": "recovery_secure_store_denial_verified",
        "inspection_mutation": "no_changes",
        "denied_restore_destination_created": false,
        "fixture_bytes_unchanged": true,
        "explicit_inspection_after_revert": true,
    });
    println!("{report}");
    Ok(())
}

#[cfg(not(windows))]
fn main() -> Result<(), &'static str> {
    Err("this credential store observation requires hosted Windows")
}

#[cfg(windows)]
fn snapshot(
    root: &std::path::Path,
) -> std::io::Result<std::collections::BTreeMap<std::path::PathBuf, Option<Vec<u8>>>> {
    use std::{collections::BTreeMap, fs};
    let mut contents = BTreeMap::new();
    let mut directories = vec![root.to_owned()];
    while let Some(directory) = directories.pop() {
        for child in fs::read_dir(directory)? {
            let child = child?;
            let kind = child.file_type()?;
            let path = child.path();
            if kind.is_dir() {
                contents.insert(path.clone(), None);
                directories.push(path);
            } else {
                assert!(kind.is_file(), "unexpected fixture entry");
                contents.insert(path.clone(), Some(fs::read(path)?));
            }
        }
    }
    Ok(contents)
}

#[cfg(windows)]
mod network_logon {
    use std::{
        env,
        ffi::OsStr,
        io,
        os::windows::{
            ffi::OsStrExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        ptr,
    };
    use windows_sys::Win32::Security::{
        ImpersonateLoggedOnUser, LOGON32_LOGON_NETWORK, LOGON32_PROVIDER_DEFAULT, LogonUserW,
        RevertToSelf,
    };

    pub(super) struct Login {
        _token: OwnedHandle,
    }

    impl Login {
        pub(super) fn start() -> io::Result<Self> {
            let user = env::var("PORTCOVE_RECOVERY_STORE_ACCOUNT")
                .map_err(|_| io::Error::other("missing disposable account"))?;
            assert!(user.starts_with("pcrs-") && user.len() == 15);
            let password = env::var_os("PORTCOVE_RECOVERY_STORE_PASSWORD")
                .ok_or_else(|| io::Error::other("missing disposable account password"))?;
            let name = wide(OsStr::new(&user));
            let domain = wide(OsStr::new("."));
            let mut password = wide(&password);
            let mut raw = ptr::null_mut();
            // SAFETY: These buffers are terminated and live for the call. The
            // output is a new token only on success.
            let opened = unsafe {
                LogonUserW(
                    name.as_ptr(),
                    domain.as_ptr(),
                    password.as_ptr(),
                    LOGON32_LOGON_NETWORK,
                    LOGON32_PROVIDER_DEFAULT,
                    &mut raw,
                )
            };
            let error = if opened == 0 {
                Some(io::Error::last_os_error())
            } else {
                None
            };
            password.fill(0);
            if let Some(error) = error {
                return Err(error);
            }
            // SAFETY: A successful LogonUserW transfers ownership of this handle.
            let token = unsafe { OwnedHandle::from_raw_handle(raw) };
            // SAFETY: The network logon token is valid; Login reverts this
            // thread before the token closes, including during unwinding.
            if unsafe { ImpersonateLoggedOnUser(token.as_raw_handle()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { _token: token })
        }
    }

    impl Drop for Login {
        fn drop(&mut self) {
            // SAFETY: Revert the synchronous thread that owns this scope.
            if unsafe { RevertToSelf() } == 0 {
                std::process::abort();
            }
        }
    }

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain([0]).collect()
    }
}
