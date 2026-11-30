#![cfg_attr(not(test), allow(dead_code))]
//! The signed definition repository fixture: offline, online, definitions and
//! policy keys and a `tough` editor publishing into a temporary directory.
//! Core tests and the qualification listing harness share it; it is never
//! compiled into a release build.

use std::{
    collections::HashMap,
    fs,
    num::NonZeroU64,
    path::{Path, PathBuf},
};

use aws_lc_rs::{rand::SystemRandom, signature::Ed25519KeyPair};
use jiff::Timestamp;
use reqwest::Url;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tough::{
    TargetName,
    editor::{RepositoryEditor, signed::PathExists, signed::SignedRole},
    key_source::{KeySource, LocalKeySource},
    schema::{KeyHolder, PathPattern, PathSet, RoleKeys, RoleType, Root, Target},
};

pub(crate) fn nz(value: u64) -> NonZeroU64 {
    NonZeroU64::new(value).unwrap()
}

pub(crate) fn later() -> Timestamp {
    Timestamp::now()
        .checked_add(std::time::Duration::from_secs(86_400))
        .unwrap()
}

#[derive(Clone)]
pub(crate) struct Key(pub(crate) PathBuf);

impl Key {
    pub(crate) fn new(directory: &Path) -> Self {
        let document = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let file = tempfile::NamedTempFile::new_in(directory).unwrap();
        let (_, path) = file.keep().unwrap();
        fs::write(&path, document.as_ref()).unwrap();
        Self(path)
    }

    pub(crate) fn source(&self) -> Box<dyn KeySource> {
        Box::new(LocalKeySource {
            path: self.0.clone(),
        })
    }
}

pub(crate) struct RepositoryFixture {
    pub(crate) _directory: TempDir,
    pub(crate) offline: [Key; 3],
    pub(crate) online: Key,
    pub(crate) definitions: Key,
    pub(crate) separated_roles: Option<[Key; 3]>,
    pub(crate) root_path: PathBuf,
    pub(crate) source: PathBuf,
    pub(crate) metadata: PathBuf,
    pub(crate) targets: PathBuf,
}

impl RepositoryFixture {
    pub(crate) fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let offline = [
            Key::new(directory.path()),
            Key::new(directory.path()),
            Key::new(directory.path()),
        ];
        let online = Key::new(directory.path());
        let definitions = Key::new(directory.path());
        let root_path = directory.path().join("trusted-root.json");
        let source = directory.path().join("source");
        let metadata = directory.path().join("metadata");
        let targets = directory.path().join("targets");
        fs::create_dir(&source).unwrap();
        fs::create_dir(&metadata).unwrap();
        fs::create_dir(&targets).unwrap();
        Self {
            _directory: directory,
            offline,
            online,
            definitions,
            separated_roles: None,
            root_path,
            source,
            metadata,
            targets,
        }
    }

    pub(crate) async fn root(&self, consistent_snapshot: bool) -> Vec<u8> {
        self.root_with_protected_delegation(consistent_snapshot, false)
            .await
    }

    pub(crate) async fn root_with_protected_delegation(
        &self,
        consistent_snapshot: bool,
        protected_delegation: bool,
    ) -> Vec<u8> {
        let mut root = Root {
            spec_version: "1.0.0".into(),
            consistent_snapshot,
            version: nz(1),
            expires: later(),
            keys: HashMap::new(),
            roles: HashMap::new(),
            _extra: HashMap::new(),
        };
        let mut root_ids = Vec::new();
        for key in &self.offline {
            let public = key.source().as_sign().await.unwrap().tuf_key();
            let id = public.key_id().unwrap();
            root_ids.push(id.clone());
            root.keys.insert(id, public);
        }
        root.roles.insert(
            RoleType::Root,
            RoleKeys {
                keyids: root_ids.clone(),
                threshold: nz(2),
                _extra: HashMap::new(),
            },
        );
        let public = self.online.source().as_sign().await.unwrap().tuf_key();
        let id = public.key_id().unwrap();
        root.keys.insert(id.clone(), public);
        for (index, role) in [RoleType::Targets, RoleType::Snapshot, RoleType::Timestamp]
            .into_iter()
            .enumerate()
        {
            let role_id = if let Some(keys) = &self.separated_roles {
                let public = keys[index].source().as_sign().await.unwrap().tuf_key();
                let role_id = public.key_id().unwrap();
                root.keys.insert(role_id.clone(), public);
                role_id
            } else if protected_delegation && role == RoleType::Targets {
                root_ids[0].clone()
            } else {
                id.clone()
            };
            root.roles.insert(
                role,
                RoleKeys {
                    keyids: vec![role_id],
                    threshold: nz(1),
                    _extra: HashMap::new(),
                },
            );
        }
        if self.separated_roles.is_some() {
            root.keys.remove(&id);
        }
        let keys = self
            .offline
            .iter()
            .take(2)
            .map(Key::source)
            .collect::<Vec<_>>();
        let signed = SignedRole::new(
            root.clone(),
            &KeyHolder::Root(root),
            &keys,
            &SystemRandom::new(),
        )
        .await
        .unwrap();
        let bytes = signed.buffer().clone();
        fs::write(&self.root_path, &bytes).unwrap();
        bytes
    }

    pub(crate) async fn publish(
        &self,
        targets: &[(String, Vec<u8>)],
        consistent_snapshot: bool,
        role_paths: &[&str],
        expires: Timestamp,
    ) -> Vec<u8> {
        self.publish_with_policy(targets, consistent_snapshot, role_paths, expires, None)
            .await
    }

    pub(crate) async fn publish_with_policy(
        &self,
        targets: &[(String, Vec<u8>)],
        consistent_snapshot: bool,
        role_paths: &[&str],
        expires: Timestamp,
        policy: Option<(&Key, u64)>,
    ) -> Vec<u8> {
        let version = policy.map_or(1, |(_, version)| version);
        let root = if policy.is_some() && self.root_path.exists() {
            fs::read(&self.root_path).unwrap()
        } else if policy.is_some() {
            self.root_with_protected_delegation(consistent_snapshot, true)
                .await
        } else {
            self.root(consistent_snapshot).await
        };
        let delegation_key = if let Some(keys) = &self.separated_roles {
            &keys[0]
        } else if policy.is_some() {
            &self.offline[0]
        } else {
            &self.online
        };
        let mut inputs = Vec::new();
        for (name, bytes) in targets {
            let path = self.source.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            inputs.push((TargetName::new(name).unwrap(), path));
        }
        let paths = role_paths
            .iter()
            .map(|path| PathPattern::new(*path).unwrap())
            .collect();
        let mut editor = RepositoryEditor::new(&self.root_path).await.unwrap();
        editor
            .targets_version(nz(version))
            .unwrap()
            .targets_expires(expires)
            .unwrap()
            .snapshot_version(nz(version))
            .snapshot_expires(expires)
            .timestamp_version(nz(version))
            .timestamp_expires(expires)
            .delegate_role(
                "official-definitions",
                &[self.definitions.source()],
                PathSet::Paths(paths),
                true,
                nz(1),
                expires,
                nz(version),
            )
            .await
            .unwrap();
        if let Some((key, version)) = policy {
            // Policy validity is shorter than definition validity so runtime cache
            // tests can distinguish the two authenticated expiration boundaries.
            let policy_expires = expires
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap();
            editor
                .delegate_role(
                    super::publisher_policy::POLICY_ROLE,
                    &[key.source()],
                    PathSet::Paths(vec![
                        PathPattern::new(super::publisher_policy::POLICY_PATH).unwrap(),
                    ]),
                    true,
                    nz(1),
                    policy_expires,
                    nz(version),
                )
                .await
                .unwrap();
        }
        editor
            .sign_targets_editor(&[delegation_key.source()])
            .await
            .unwrap()
            .change_delegated_targets("official-definitions")
            .unwrap();
        for (name, path) in &inputs {
            if name.raw().starts_with("policy/") {
                continue;
            }
            editor
                .add_target(name.clone(), Target::from_path(path).await.unwrap())
                .unwrap();
        }
        editor
            .targets_version(nz(version))
            .unwrap()
            .targets_expires(expires)
            .unwrap()
            .sign_targets_editor(&[self.definitions.source()])
            .await
            .unwrap()
            .change_delegated_targets("targets")
            .unwrap();
        if let Some((key, version)) = policy {
            let policy_expires = expires
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap();
            editor
                .targets_version(nz(version))
                .unwrap()
                .targets_expires(expires)
                .unwrap()
                .sign_targets_editor(&[delegation_key.source()])
                .await
                .unwrap()
                .change_delegated_targets(super::publisher_policy::POLICY_ROLE)
                .unwrap();
            for (name, path) in &inputs {
                if name.raw().starts_with("policy/") {
                    editor
                        .add_target(name.clone(), Target::from_path(path).await.unwrap())
                        .unwrap();
                }
            }
            editor
                .targets_version(nz(version))
                .unwrap()
                .targets_expires(policy_expires)
                .unwrap()
                .sign_targets_editor(&[key.source()])
                .await
                .unwrap()
                .change_delegated_targets("targets")
                .unwrap();
        }
        editor
            .targets_version(nz(version))
            .unwrap()
            .targets_expires(expires)
            .unwrap();
        let mut signing_keys = vec![self.online.source()];
        if let Some(keys) = &self.separated_roles {
            signing_keys = keys.iter().map(Key::source).collect();
        }
        if policy.is_some() {
            signing_keys.push(delegation_key.source());
        }
        let signed = editor.sign(&signing_keys).await.unwrap();
        signed.write(&self.metadata).await.unwrap();
        for (name, path) in &inputs {
            signed
                .copy_target(
                    path,
                    &self.targets,
                    if policy.is_some() {
                        PathExists::Skip
                    } else {
                        PathExists::Fail
                    },
                    Some(name),
                )
                .await
                .unwrap();
        }
        root
    }

    pub(crate) fn metadata_url(&self) -> Url {
        Url::from_directory_path(&self.metadata).unwrap()
    }

    pub(crate) fn targets_url(&self) -> Url {
        Url::from_directory_path(&self.targets).unwrap()
    }

    pub(crate) fn published_target(&self, name: &str, bytes: &[u8], consistent: bool) -> PathBuf {
        if consistent {
            self.targets
                .join(format!("{}.{}", hex::encode(Sha256::digest(bytes)), name))
        } else {
            self.targets.join(name)
        }
    }
}
