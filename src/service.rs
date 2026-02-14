use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const PLIST_LABEL: &str = "com.keycast";
const LOG_STDOUT: &str = "/tmp/keycast.out.log";
const LOG_STDERR: &str = "/tmp/keycast.err.log";

pub fn home_dir() -> PathBuf {
    PathBuf::from(env::var("HOME").expect("HOME not set"))
}

fn app_path() -> PathBuf {
    home_dir().join(".local/bin/Keycast.app")
}

fn bin_path() -> PathBuf {
    app_path().join("Contents/MacOS/keycast")
}

fn plist_path() -> PathBuf {
    home_dir().join("Library/LaunchAgents/com.keycast.plist")
}

fn install_binary() {
    let app = app_path();
    let bin = bin_path();

    // Create app bundle structure
    fs::create_dir_all(bin.parent().unwrap()).expect("Failed to create app bundle structure");

    // Copy current binary to install location
    let current_exe = env::current_exe().expect("Failed to get current executable path");
    fs::copy(&current_exe, &bin).expect("Failed to copy binary");

    // Make executable
    Command::new("chmod")
        .args(["+x", bin.to_str().unwrap()])
        .status()
        .expect("Failed to chmod");

    // Write Info.plist for the app bundle
    let info_plist = app.join("Contents/Info.plist");
    let info_plist_content = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>keycast</string>
    <key>CFBundleIdentifier</key>
    <string>com.keycast</string>
    <key>CFBundleName</key>
    <string>Keycast</string>
    <key>CFBundleVersion</key>
    <string>1.0</string>
    <key>LSUIElement</key>
    <true/>
</dict>
</plist>
"#;
    fs::write(&info_plist, info_plist_content).expect("Failed to write Info.plist");

    // Sign the app bundle
    Command::new("codesign")
        .args(["-f", "-s", "-", app.to_str().unwrap()])
        .status()
        .expect("Failed to codesign");
}

pub fn cmd_setup() {
    let bin = bin_path();
    let plist = plist_path();

    install_binary();

    // Create LaunchAgents directory if needed
    if let Some(parent) = plist.parent() {
        fs::create_dir_all(parent).expect("Failed to create LaunchAgents directory");
    }

    // Write launchd plist
    let plist_content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardOutPath</key>
    <string>{}</string>
    <key>StandardErrorPath</key>
    <string>{}</string>
</dict>
</plist>
"#,
        PLIST_LABEL,
        bin.display(),
        LOG_STDOUT,
        LOG_STDERR
    );

    fs::write(&plist, plist_content).expect("Failed to write plist");

    println!("Installed app bundle to {}", app_path().display());
    println!("Created plist at {}", plist.display());
    println!();
    println!("Add Keycast.app to System Settings > Privacy & Security > Accessibility");
}

pub fn cmd_start() {
    let plist = plist_path();
    if !plist.exists() {
        cmd_setup();
    } else {
        install_binary();
    }

    let status = Command::new("launchctl")
        .args(["load", plist.to_str().unwrap()])
        .status()
        .expect("Failed to run launchctl");

    if !status.success() {
        eprintln!("Failed to start service.");
        std::process::exit(1);
    }
}

pub fn cmd_stop() {
    let plist = plist_path();
    if !plist.exists() {
        eprintln!("Plist not found. Nothing to disable.");
        std::process::exit(1);
    }

    let status = Command::new("launchctl")
        .args(["unload", plist.to_str().unwrap()])
        .status()
        .expect("Failed to run launchctl");

    if !status.success() {
        eprintln!("Failed to disable service.");
        std::process::exit(1);
    }
}

pub fn cmd_status() {
    let output = Command::new("launchctl")
        .args(["list", PLIST_LABEL])
        .output()
        .expect("Failed to run launchctl");

    if output.status.success() {
        println!("Service is running.");
        println!("{}", String::from_utf8_lossy(&output.stdout));
    } else {
        println!("Service is not running.");
    }
}

pub fn cmd_logs(follow: bool, lines: u32) {
    let n = format!("-n{}", lines);
    let mut args = vec![n.as_str(), LOG_STDOUT, LOG_STDERR];
    if follow {
        args.insert(0, "-f");
    }

    let status = Command::new("tail")
        .args(&args)
        .status()
        .expect("Failed to run tail");

    if !status.success() {
        std::process::exit(1);
    }
}
