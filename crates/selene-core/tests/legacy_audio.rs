use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn jdk(name: &str) -> Command {
    let path = env::var_os("JAVA_HOME").map_or_else(
        || PathBuf::from(name),
        |home| PathBuf::from(home).join("bin").join(name),
    );
    Command::new(path)
}

#[test]
fn legacy_clients_use_local_sounds_and_keep_their_arguments() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let assets = dir.join("Test instance/resources");
    for (name, contents) in [
        ("sound/step/grass1.ogg", "step"),
        ("newsound/random/wood click.ogg", "custom"),
        ("newsound/random/empty.ogg", ""),
        ("newsound/random/bad,record.ogg", "extra"),
        ("newsound/random/click.ogg.part", "partial"),
        ("unknown/other.ogg", "other"),
    ] {
        let path = assets.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(assets.join("unknown"), assets.join("sound/linked")).unwrap();

    let helper = dir.join("selene-classic.jar");
    fs::write(
        &helper,
        include_bytes!(concat!(env!("OUT_DIR"), "/selene-classic.jar")),
    )
    .unwrap();
    let entry = dir.join("classpath.jar");
    fs::write(
        &entry,
        include_bytes!(concat!(env!("OUT_DIR"), "/classpath.jar")),
    )
    .unwrap();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let compile = jdk("javac")
        .args(["-proc:none", "-d"])
        .arg(dir)
        .arg(fixtures.join("Launch.java"))
        .arg(fixtures.join("SoundSystem.java"))
        .status()
        .unwrap();
    assert!(compile.success());
    let launch = |jar: &Path, args: &[&str]| {
        let run = jdk("java")
            .current_dir(dir)
            .arg("-cp")
            .arg(env::join_paths([jar, dir]).unwrap())
            .args(args)
            .status()
            .unwrap();
        assert!(run.success(), "{}", args[0]);
    };
    launch(
        &helper,
        &[
            "io.github.lunixsudo.selene.AlphaResources",
            "Player",
            "0",
            "--assetsDir",
            "Test instance/resources",
        ],
    );
    launch(
        &helper,
        &[
            "io.github.lunixsudo.selene.AlphaResources",
            "--assetsDir",
            "../resources",
        ],
    );
    launch(
        &entry,
        &[
            "io.github.lunixsudo.selene.SoundReload",
            "net.minecraft.launchwrapper.Launch",
            "--tweakClass",
            "Example",
        ],
    );
}
