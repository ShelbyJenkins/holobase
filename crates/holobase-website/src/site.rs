use crate::page::Page;
use dioxus::prelude::VirtualDom;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The finished website, in the folder where `dx` builds it.
pub struct Site {
    pub folder: PathBuf,
}

impl Site {
    const CRATE: &str = env!("CARGO_MANIFEST_DIR");

    pub fn build() -> io::Result<Self> {
        let folder = Path::new(Self::CRATE).join("target/dx/holobase-website/release/web/public");
        // `dx` leaves the files of earlier builds there.
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        let built = Command::new("dx")
            .args(["build", "--web", "--release"])
            .current_dir(Self::CRATE)
            .env_remove("CARGO_TARGET_DIR")
            .status()
            .expect("`dx`, the Dioxus CLI, should be installed");
        assert!(built.success(), "`dx build` failed");

        let site = Self { folder };
        site.write_page()?;
        site.blank_paths()?;
        // Without it, GitHub Pages runs Jekyll over the files.
        fs::write(site.folder.join(".nojekyll"), "")?;
        Ok(site)
    }

    /// Replaces the branch `gh-pages`, which GitHub Pages serves, with one commit.
    pub fn publish(&self) {
        let source = self.git(&["rev-parse", "--short", "HEAD"]);
        self.git(&["add", "--all"]);
        let tree = self.git(&["write-tree"]);
        let message = format!("Publish website from {source}");
        let commit = self.git(&["commit-tree", &tree, "-m", &message]);
        let branch = format!("{commit}:refs/heads/gh-pages");
        self.git(&["push", "--quiet", "--force", "origin", &branch]);
    }

    fn write_page(&self) -> io::Result<()> {
        const EMPTY: &str = r#"<div id="written"></div>"#;

        let path = self.folder.join("index.html");
        let html = fs::read_to_string(&path)?;
        assert!(html.contains(EMPTY), "no empty place for the page");

        let mut page = VirtualDom::new(Page);
        page.rebuild_in_place();
        let page = dioxus::ssr::render(&page);
        let written = format!(r#"<div id="written">{page}</div>"#);
        fs::write(path, html.replace(EMPTY, &written))
    }

    /// The browser's program holds folder paths of this computer. They are blanked at the
    /// same length, because the file refers to its contents by position.
    fn blank_paths(&self) -> io::Result<()> {
        let home = env::home_dir().expect("a home folder");
        for file in fs::read_dir(self.folder.join("assets"))? {
            let path = file?.path();
            if path.extension().is_none_or(|kind| kind != "wasm") {
                continue;
            }
            let mut program = fs::read(&path)?;
            for private in [Path::new(Self::CRATE), &home] {
                let private = private.as_os_str().as_encoded_bytes();
                for start in 0..=program.len() - private.len() {
                    let bytes = &mut program[start..][..private.len()];
                    if bytes.eq_ignore_ascii_case(private) {
                        bytes.fill(b'.');
                    }
                }
            }
            fs::write(path, program)?;
        }
        Ok(())
    }

    /// Git with the folder as its files and a staging area beside it, so that the checkout
    /// stays as it is.
    fn git(&self, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .args(["-c", "core.autocrlf=false", "--work-tree"])
            .arg(&self.folder)
            .args(arguments)
            .current_dir(Self::CRATE)
            .env(
                "GIT_INDEX_FILE",
                self.folder.with_file_name("gh-pages.index"),
            )
            .stderr(Stdio::inherit())
            .output()
            .expect("git should be installed");
        assert!(output.status.success(), "`git {}` failed", arguments[0]);
        String::from_utf8(output.stdout)
            .expect("git answers in UTF-8")
            .trim_end()
            .to_owned()
    }
}
