use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    const SOURCE: &str = "src/loader/ClassicClient.java";
    println!("cargo::rerun-if-changed={SOURCE}");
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
        .arg(SOURCE)
        .status()
        .expect("Install JDK 21 or 25 to build the ModLoader client");
    assert!(compile.success(), "Couldn't compile {SOURCE}");

    // Keep the JAR identical when only the build date or time zone changes.
    let package = tool("jar")
        .current_dir(out)
        .args([
            "--create",
            "--file",
            "selene-classic.jar",
            "--no-manifest",
            "--no-compress",
            "--date=2000-01-01T00:00:00Z",
            "io/github/lunixsudo/selene/ClassicClient.class",
        ])
        .status()
        .expect("Couldn't run the JDK jar tool");
    assert!(package.success(), "Couldn't package ClassicClient");
}

fn tool(name: &str) -> Command {
    let path = env::var_os("JAVA_HOME").map_or_else(
        || PathBuf::from(name),
        |home| PathBuf::from(home).join("bin").join(name),
    );
    Command::new(path)
}
