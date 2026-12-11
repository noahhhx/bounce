//! The `PipeWire` side: a null sink that Soloist plays into, and the client
//! config that Soloist needs to use `PipeWire` at all.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use tokio::time::timeout;

use super::{process, PORT_WAIT};

const CLIENT_CONF: &str = "client.conf";

/// Soloist scales its own stream by the Spotify volume, which would apply it
/// twice, because the hub applies it again downstream. This pins the stream
/// at unity. The rule has to match `application.name`, not the binary.
const UNITY_RULE: &str = "stream.rules = [
  {
    matches = [ { application.name = \"Spotify\" } ]
    actions = {
      update-props = {
        channelmix.min-volume = 1.0
        channelmix.max-volume = 1.0
      }
    }
  }
]
";

/// Where a base `client.conf` may be, best first. NixOS keeps it in the
/// store, so the first two let a host say where.
#[must_use]
pub fn search_dirs(explicit: Option<&Path>, env: Option<OsString>) -> Vec<PathBuf> {
    explicit
        .map(Path::to_path_buf)
        .into_iter()
        .chain(env.map(PathBuf::from))
        .chain(["/etc/pipewire", "/usr/share/pipewire"].map(PathBuf::from))
        .collect()
}

/// Builds `dir` as a `PIPEWIRE_CONFIG_DIR` for Soloist: the unity-gain rule
/// and a copy of the first base `client.conf` in `search`.
///
/// # Errors
///
/// If no `client.conf` is found, naming the paths looked in, or on a file
/// error.
pub fn prepare_config_dir(dir: &Path, search: &[PathBuf]) -> io::Result<()> {
    let base = search
        .iter()
        .map(|dir| dir.join(CLIENT_CONF))
        .find(|conf| conf.is_file())
        .ok_or_else(|| {
            let looked = search
                .iter()
                .map(|dir| dir.join(CLIENT_CONF).display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no PipeWire {CLIENT_CONF} in {looked}; pass --pipewire-conf-dir"),
            )
        })?;
    let rules = dir.join("client.conf.d");
    std::fs::create_dir_all(&rules).map_err(at(&rules))?;
    let unity = rules.join("50-bounce-unity.conf");
    std::fs::write(&unity, UNITY_RULE).map_err(at(&unity))?;
    let copy = dir.join(CLIENT_CONF);
    let conf = std::fs::read(&base).map_err(at(&base))?;
    std::fs::write(&copy, conf).map_err(at(&copy))?;
    Ok(())
}

fn at(path: &Path) -> impl FnOnce(io::Error) -> io::Error + '_ {
    move |e| io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// Creates the null sink unless `PipeWire` already has it. The sink outlives
/// the server, so a restart finds it.
///
/// # Errors
///
/// If `pw-cli` is missing or fails.
pub async fn ensure_sink(sink: &str, description: &str) -> io::Result<()> {
    let nodes = timeout(
        PORT_WAIT,
        process::command("pw-cli").args(["ls", "Node"]).output(),
    )
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pw-cli ls Node timed out"))??;
    if !nodes.status.success() {
        return Err(io::Error::other(format!(
            "pw-cli ls Node: {}",
            nodes.status
        )));
    }
    if String::from_utf8_lossy(&nodes.stdout).contains(&format!("node.name = \"{sink}\"")) {
        return Ok(());
    }
    let description = description.replace('\\', "\\\\").replace('"', "\\\"");
    let created = timeout(
        PORT_WAIT,
        process::command("pw-cli")
            .args(["create-node", "adapter"])
            .arg(format!(
                "{{ factory.name=support.null-audio-sink node.name={sink} \
                 node.description=\"{description}\" media.class=Audio/Sink \
                 audio.position=[ FL FR ] object.linger=true }}"
            ))
            .output(),
    )
    .await
    .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "pw-cli create-node timed out"))??;
    if created.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "pw-cli create-node {sink}: {}",
            String::from_utf8_lossy(&created.stderr).trim()
        )))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("bounce-pipewire-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn searches_the_flag_then_the_environment_then_the_system() {
        let dirs = search_dirs(Some(Path::new("/flag")), Some("/env".into()));
        assert_eq!(
            dirs,
            ["/flag", "/env", "/etc/pipewire", "/usr/share/pipewire"].map(PathBuf::from)
        );
        assert_eq!(
            search_dirs(None, None),
            ["/etc/pipewire", "/usr/share/pipewire"].map(PathBuf::from)
        );
    }

    #[test]
    fn the_config_dir_holds_the_first_base_conf_and_the_unity_rule() {
        let root = scratch("found");
        let (first, second) = (root.join("first"), root.join("second"));
        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::write(second.join(CLIENT_CONF), "second").unwrap();
        let out = root.join("out");

        prepare_config_dir(&out, &[first.clone(), second.clone()]).unwrap();
        assert_eq!(fs::read_to_string(out.join(CLIENT_CONF)).unwrap(), "second");

        fs::write(first.join(CLIENT_CONF), "first").unwrap();
        prepare_config_dir(&out, &[first, second]).unwrap();
        assert_eq!(fs::read_to_string(out.join(CLIENT_CONF)).unwrap(), "first");
        let rule = fs::read_to_string(out.join("client.conf.d/50-bounce-unity.conf")).unwrap();
        assert!(rule.contains("application.name = \"Spotify\""));
        assert!(rule.contains("channelmix.min-volume = 1.0"));
        assert!(rule.contains("channelmix.max-volume = 1.0"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn preparing_again_works_when_the_base_conf_is_read_only() {
        use std::os::unix::fs::PermissionsExt;

        let root = scratch("again");
        let base = root.join("base");
        fs::create_dir_all(&base).unwrap();
        fs::write(base.join(CLIENT_CONF), "store").unwrap();
        fs::set_permissions(base.join(CLIENT_CONF), fs::Permissions::from_mode(0o444)).unwrap();
        let out = root.join("out");

        prepare_config_dir(&out, std::slice::from_ref(&base)).unwrap();
        prepare_config_dir(&out, &[base]).unwrap();
        assert_eq!(fs::read_to_string(out.join(CLIENT_CONF)).unwrap(), "store");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_missing_base_conf_names_every_path_looked_in() {
        let root = scratch("missing");
        let error = prepare_config_dir(&root.join("out"), &["/nope/a".into(), "/nope/b".into()])
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        let message = error.to_string();
        assert!(message.contains("/nope/a/client.conf"), "{message}");
        assert!(message.contains("/nope/b/client.conf"), "{message}");
        assert!(!root.join("out").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
