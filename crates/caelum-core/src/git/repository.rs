//! Only send portable Git addresses to the host. In particular, reject local
//! paths, remote helpers, HTTP credentials and signed URLs.

pub(crate) fn valid(address: &str) -> bool {
    if address.len() > 2048
        || address.contains(|c: char| c.is_whitespace() || c.is_control())
        || address.contains(['?', '#', '\\'])
    {
        return false;
    }
    if let Some((host, path)) = address.strip_prefix("git@").and_then(|s| s.split_once(':')) {
        return valid_host(host) && valid_path(path);
    }
    let Ok(url) = reqwest::Url::parse(address) else {
        return false;
    };
    let scheme = match url.scheme() {
        "https" => "https://",
        "ssh" if matches!(url.username(), "" | "git") => "ssh://",
        _ => return false,
    };
    let Some((authority, path)) = address.strip_prefix(scheme).and_then(|s| s.split_once('/'))
    else {
        return false;
    };
    let authority = if scheme == "ssh://" {
        authority.strip_prefix("git@").unwrap_or(authority)
    } else {
        authority
    };
    !authority.contains('@')
        && url.password().is_none()
        && url.host_str().is_some_and(valid_host)
        && valid_path(path)
}

fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with('-')
        && host
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._".contains(&c))
}

fn valid_path(path: &str) -> bool {
    path.trim_end_matches('/').split('/').all(|part| {
        !matches!(part, "" | "." | "..")
            && part
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._~+".contains(&c))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_credential_free_network_remotes_are_portable() {
        for address in [
            "git@github.com:org/repo.git",
            "git@work-git:group/sub/repo",
            "ssh://git@git.example.com:2222/group/repo.git",
            "https://git.example.com:443/group/repo.git/",
        ] {
            assert!(valid(address), "{address}");
        }
        for address in [
            "/tmp/repo",
            "../relative",
            "file:///tmp/repo",
            "ext::ssh example",
            "https://token@github.com/org/repo",
            "https://name:secret@host/repo",
            "https://example.org/repo?token=secret",
            "https://example.org/repo#key",
            "http://example.org/org/repo",
            "ssh://git:secret@host/owner/repo",
            "git@-option:repo",
            "git@host:../repo",
            "git@host:repo\nnext",
            "git@host:repo;id",
            "ssh://git@host/%0a",
            "https://host/",
        ] {
            assert!(!valid(address), "{address}");
        }
    }
}
