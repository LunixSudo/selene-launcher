use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    const SOURCES: [&str; 6] = [
        "src/loader/ClassicClient.java",
        "src/loader/AlphaResources.java",
        "src/loader/SoundReload.java",
        "src/loader/ForgeSound.java",
        "src/loader/compile-only/ITweaker.java",
        "src/loader/compile-only/LaunchClassLoader.java",
    ];
    for source in SOURCES {
        println!("cargo::rerun-if-changed={source}");
    }
    println!("cargo::rerun-if-env-changed=JAVA_HOME");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let compile = tool("javac")
        .args([
            "--release",
            "8",
            "-proc:none",
            "-g:none",
            "-Xlint:-options",
            "-encoding",
            "UTF-8",
            "-d",
        ])
        .arg(&out)
        .args(SOURCES)
        .status()
        .expect("Install JDK 21 or 25 to build the classic client helpers");
    assert!(
        compile.success(),
        "Couldn't compile the classic client helpers"
    );

    // Old Forge tries to read every class on the command line as a mod. Its ASM
    // predates Java 8. Let Java resolve the helper through a manifest instead.
    fs::create_dir_all(out.join("META-INF")).unwrap();
    fs::write(
        out.join("META-INF/MANIFEST.MF"),
        "Manifest-Version: 1.0\r\nClass-Path: selene-classic.jar\r\n\r\n",
    )
    .unwrap();
    let package = |name: &str, entries: &[&str]| {
        let status = tool("jar")
            .current_dir(&out)
            .args([
                "--create",
                "--file",
                name,
                "--no-manifest",
                "--no-compress",
                "--date=2000-01-01T00:00:00Z",
            ])
            .args(entries)
            .status()
            .expect("Couldn't run the JDK jar tool");
        assert!(status.success(), "Couldn't package {name}");
    };
    package("classpath.jar", &["META-INF/MANIFEST.MF"]);
    package(
        "selene-classic.jar",
        &[
            "io/github/lunixsudo/selene/ClassicClient.class",
            "io/github/lunixsudo/selene/AlphaResources.class",
            "io/github/lunixsudo/selene/AlphaResources$Index.class",
            "io/github/lunixsudo/selene/AlphaResources$Sounds.class",
            "io/github/lunixsudo/selene/SoundReload.class",
            "io/github/lunixsudo/selene/ForgeSound.class",
        ],
    );
}

fn tool(name: &str) -> Command {
    let path = env::var_os("JAVA_HOME").map_or_else(
        || PathBuf::from(name),
        |home| PathBuf::from(home).join("bin").join(name),
    );
    Command::new(path)
}
