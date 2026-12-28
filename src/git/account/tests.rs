use super::*;

#[test]
fn the_accounts_are_read_the_active_one_first() {
    let said = "github.com\n  ✓ Logged in to github.com account ada (keyring)\n  - Active account: false\n  - Token: gho_****\n\n  \
                X Failed to log in to github.com account ada-pro (keyring)\n  - Active account: true\n  - The token in keyring is invalid.\n";
    assert_eq!(parse_known(said), ["ada-pro", "ada"]);
    assert!(parse_known("You are not logged into any GitHub hosts.").is_empty());
}

#[test]
fn addresses_on_github() {
    for (url, base) in [
        ("https://github.com/acme/site.git", "https://github.com/"),
        ("https://ada@github.com/acme/site", "https://ada@github.com/"),
        ("git@github.com:acme/site.git\n", "git@github.com:"),
        ("ssh://git@github.com/acme/site", "ssh://git@github.com/"),
        ("ssh://git@ssh.github.com:443/acme/site.git", "ssh://git@ssh.github.com:443/"),
    ] {
        assert_eq!(on_github(url), Some((base.into(), "acme/site".into())), "{url}");
    }
    for url in [
        "https://gitlab.com/acme/site",
        "https://notgithub.com/acme/site",
        "https://example.com/github.com/acme/site",
        "https://github.com/acme",
        "https://github.com/--x/site",
        "git@travail:acme/site.git",
        "/tmp/site",
    ] {
        assert_eq!(on_github(url), None, "{url}");
    }
}

#[test]
fn the_choice_is_kept_by_project() {
    let d = std::env::temp_dir().join(format!("orch-ghacc-{}", crate::model::new_id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("github-accounts.json");
    let ada = Account {
        login: "ada".into(),
        ..Default::default()
    };
    save(&f, "a", Some(ada.clone())).unwrap();
    save(&f, "b", Some(ada.clone())).unwrap();
    save(&f, "b", None).unwrap();
    let all = read(&f).unwrap().projects;
    assert_eq!(all.into_iter().collect::<Vec<_>>(), [("a".to_string(), ada)]);
    // Unreadable: an error, never the computer's account, and the file is left alone.
    std::fs::write(&f, "{").unwrap();
    assert!(read(&f).is_err() && save(&f, "a", None).is_err());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "{");
    let _ = std::fs::remove_dir_all(d);
}

/// With a stand-in `gh` that holds two accounts, `ada` being the computer's.
#[cfg(unix)]
mod with_two_accounts {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// As the real one: signed in to `ada` and `pro`; asked as an account it doesn't hold
    /// (`gone`), it answers with the active one's sign-in and says nothing. `pro` may push to
    /// acme/site, read acme/docs, and doesn't see the others.
    const GH: &str = r#"#!/bin/sh
here="${0%/*}"
me=ada
[ -n "$GH_CONFIG_DIR" ] && me=$(sed -n 's/^    user: "\(.*\)"/\1/p' "$GH_CONFIG_DIR/hosts.yml" 2>/dev/null)
[ -n "$GH_TOKEN$GITHUB_TOKEN" ] && me=env
echo "$me: $*" >> "$here/log"
case "$1 $2" in
"auth token")
  case "$6" in ada|pro) echo "secret-$6" ;; *) exit 1 ;; esac ;;
"auth status")
  printf 'github.com\n  ✓ Logged in to github.com account ada (keyring)\n  - Active account: true\n'
  printf '  ✓ Logged in to github.com account pro (keyring)\n  - Active account: false\n' ;;
"api user")
  if [ "$me" = pro ]; then echo '{"login":"pro","id":7,"name":"Ada Pro","email":null}'
  else echo '{"login":"ada","id":1,"name":"Ada","email":"ada@example.com"}'; fi ;;
"api repos/acme/site") [ "$me" = pro ] && echo true || { echo 'gh: Not Found (HTTP 404)' >&2; exit 1; } ;;
"api repos/acme/docs") echo false ;;
"api "*) echo 'gh: Not Found (HTTP 404)' >&2; exit 1 ;;
esac
"#;

    struct Desk {
        dir: PathBuf,
        path: String,
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Desk {
        fn new() -> Desk {
            let dir = std::env::temp_dir().join(format!("orch-gh2-{}", crate::model::new_id()));
            std::fs::create_dir_all(dir.join("repo")).unwrap();
            let gh = dir.join("gh");
            std::fs::write(&gh, GH).unwrap();
            std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = format!("{}:{}", dir.display(), super::super::path());
            let d = Desk { dir, path };
            super::super::super::git(&d.repo(), &["init", "-q", "-b", "main"]).unwrap();
            d
        }

        fn repo(&self) -> PathBuf {
            self.dir.join("repo")
        }

        fn origin(&self, url: &str) {
            let git = |args: &[&str]| super::super::super::git(&self.repo(), args);
            let _ = git(&["remote", "remove", "origin"]);
            git(&["remote", "add", "origin", url]).unwrap();
        }

        fn who(&self, login: &str) -> Who {
            let a = Account {
                login: login.into(),
                name: "Ada \"la\" Pro".into(),
                email: "pro@example.com".into(),
            };
            let toward = owner_of(&self.path, &self.repo());
            Who::on(&self.dir.join("accounts"), &self.path, &a, &toward).unwrap()
        }

        fn log(&self) -> String {
            std::fs::read_to_string(self.dir.join("log")).unwrap_or_default()
        }
    }

    #[test]
    fn a_project_takes_an_account_gh_holds() {
        let d = Desk::new();
        let (file, root) = (d.dir.join("choices.json"), d.dir.join("accounts"));
        assert_eq!(known_on(&d.path).unwrap(), ["ada", "pro"]);
        let choose = |login| choose_in(&file, &root, &d.path, "p", login);
        choose(Some("pro")).unwrap();
        let kept = || read(&file).unwrap().projects.remove("p");
        let pro = kept().unwrap();
        assert_eq!(pro.name, "Ada Pro");
        assert_eq!(pro.email, "7+pro@users.noreply.github.com");
        // Signed out: refused, and the choice made before stays.
        assert!(choose(Some("gone")).unwrap_err().contains("gh auth login"));
        assert!(choose(Some("--x")).is_err());
        assert_eq!(kept(), Some(pro));
        choose(None).unwrap();
        assert_eq!(kept(), None);
        // Nothing here holds a token.
        for f in std::fs::read_dir(root.join("gh-pro")).unwrap() {
            let text = std::fs::read_to_string(f.unwrap().path()).unwrap();
            assert!(!text.contains("secret"), "{text}");
        }
        assert!(!std::fs::read_to_string(&file).unwrap().contains("secret"));
    }

    #[test]
    fn a_push_without_access_is_refused_before_it_starts() {
        let d = Desk::new();
        let push = |url: &str, login: &str| {
            d.origin(url);
            d.who(login).may_push(&d.repo())
        };
        assert_eq!(push("https://github.com/acme/site.git", "pro"), Ok(Some("acme/site".into())));
        assert_eq!(push("git@github.com:acme/site.git", "pro"), Ok(Some("acme/site".into())));
        let no = push("https://github.com/acme/site.git", "ada").unwrap_err();
        assert!(no.contains("« ada »") && no.contains("acme/site"), "{no}");
        let read_only = push("https://github.com/acme/docs.git", "pro").unwrap_err();
        assert!(read_only.contains("peut lire"), "{read_only}");
        assert!(push("https://github.com/acme/site.git", "gone").unwrap_err().contains("gone"));
        // Not on GitHub: the account has no say.
        assert_eq!(push("https://gitlab.com/acme/site.git", "pro"), Ok(None));
        // The whole button: nothing is pushed.
        d.origin("https://github.com/acme/docs.git");
        let r = super::super::super::push(&d.who("pro"), d.repo().to_str().unwrap(), false);
        assert_eq!(r.unwrap_err(), read_only);
        // The computer's account is asked nothing.
        let before = d.log();
        assert_eq!(Who::computer(&d.path).may_push(&d.repo()), Ok(None));
        assert_eq!(d.log(), before);
    }

    /// What git would sign in with, and where it would go, over https and SSH.
    #[test]
    fn git_signs_in_as_the_account_chosen() {
        let d = Desk::new();
        let filled = |who: &Who| {
            let ask = "printf 'protocol=https\\nhost=github.com\\n\\n' | git credential fill";
            who.run(&d.repo(), "sh", &["-c", ask])
        };
        let said = filled(&d.who("pro")).unwrap();
        assert!(said.contains("username=pro") && said.contains("password=secret-pro"), "{said}");
        // Signed out: nobody else's sign-in in its place.
        assert!(filled(&d.who("gone")).is_err());

        for url in ["git@github.com:acme/site.git", "ssh://git@github.com/acme/site.git"] {
            d.origin(url);
            // The repository itself sends https to SSH, as some people's settings do.
            let mine = ["config", "url.git@github.com:.insteadOf", "https://github.com/"];
            super::super::super::git(&d.repo(), &mine).unwrap();
            let who = d.who("pro");
            for args in [&["remote", "get-url", "origin"][..], &["remote", "get-url", "--push", "origin"]] {
                let to = who.git(&d.repo(), args).unwrap();
                assert_eq!(to.trim(), "https://github.com/acme/site.git", "{url} {args:?}");
            }
        }
    }

    #[test]
    fn commits_are_the_account_s_unless_the_repository_says_otherwise() {
        let d = Desk::new();
        let by = |who: &Who| {
            let commit = ["-c", "commit.gpgsign=false", "commit", "-q", "--allow-empty", "-m", "é"];
            who.git(&d.repo(), &commit).unwrap();
            let said = who.git(&d.repo(), &["log", "-1", "--format=%an <%ae>"]).unwrap();
            said.trim().to_string()
        };
        assert_eq!(by(&d.who("pro")), "Ada \"la\" Pro <pro@example.com>");
        for (k, v) in [("user.name", "Bob"), ("user.email", "bob@example.com")] {
            super::super::super::git(&d.repo(), &["config", k, v]).unwrap();
        }
        assert_eq!(by(&d.who("pro")), "Bob <bob@example.com>");
    }

    #[test]
    fn a_session_never_works_as_another_account() {
        let d = Desk::new();
        assert!(session_vars(&Who::computer(&d.path)).unwrap().is_empty());
        let home = |who: &Who| {
            let vars = session_vars(who).unwrap();
            vars.into_iter().find(|(k, _)| *k == "GH_CONFIG_DIR").unwrap().1
        };
        assert!(home(&d.who("pro")).ends_with("gh-pro"));
        // Signed out: a folder without any account, so that gh asks to sign in.
        let none = PathBuf::from(home(&d.who("gone")));
        assert_eq!(std::fs::read_dir(none).unwrap().count(), 0);
        // A token exported around doesn't go before the account.
        let who = d.who("pro");
        let ask = "GH_CONFIG_DIR=\"$GH_CONFIG_DIR\" gh api user";
        assert!(who.run(&d.repo(), "sh", &["-c", ask]).unwrap().contains("\"pro\""));
    }

    #[test]
    fn a_repository_is_created_with_the_project_s_account() {
        let d = Desk::new();
        let folder = d.repo();
        std::fs::write(folder.join("a.txt"), "x").unwrap();
        super::super::super::git(&folder, &["config", "commit.gpgsign", "false"]).unwrap();
        let r =super::super::super::create_github(&d.who("pro"), folder.to_str().unwrap(), "acme", "neuf", true);
        assert!(r.unwrap().contains("acme/neuf"));
        assert!(d.log().contains("pro: repo create acme/neuf --private"), "{}", d.log());
        let r = super::super::super::create_github(&d.who("gone"), folder.to_str().unwrap(), "acme", "neuf", true);
        assert!(r.unwrap_err().contains("gone"));
        assert!(!d.log().contains("gone: repo create"));
    }
}
