//! The address of the user's own server.

use std::net::IpAddr;

use reqwest::Url;

use crate::Fault;

/// Where a request goes, and whether that is this PC.
#[derive(Clone, Debug)]
pub struct Address {
    base: Url,
    pub on_this_pc: bool,
}

impl Address {
    /// Reads what the user typed: `localhost:11434`, `http://…/v1`. Without a
    /// path it is `/v1`, where Ollama and LM Studio answer.
    ///
    /// Plain http is only for this PC and the home network: elsewhere the
    /// key and the conversation would travel in the open.
    pub fn read(typed: &str) -> Result<Self, Fault> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Err(Fault::BadAddress);
        }
        let full = if typed.contains("://") {
            typed.to_owned()
        } else if near(typed) {
            format!("http://{typed}")
        } else {
            format!("https://{typed}")
        };
        let mut base = Url::parse(&full).map_err(|_| Fault::BadAddress)?;
        let host = base.host_str().ok_or(Fault::BadAddress)?.to_owned();
        // A name and password in the address would end up in logs.
        if !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
        {
            return Err(Fault::BadAddress);
        }
        match base.scheme() {
            "https" => {}
            "http" if home(&host) => {}
            "http" => return Err(Fault::NotSecure),
            _ => return Err(Fault::BadAddress),
        }
        if base.path() == "/" {
            base.set_path("/v1");
        }
        Ok(Self {
            on_this_pc: this_pc(&host),
            base,
        })
    }

    pub(crate) fn join(&self, path: &str) -> String {
        format!("{}/{path}", self.base.as_str().trim_end_matches('/'))
    }
}

/// Whether what was typed without a scheme names a machine nearby.
fn near(typed: &str) -> bool {
    Url::parse(&format!("http://{typed}"))
        .ok()
        .and_then(|url| url.host_str().map(home))
        .unwrap_or(false)
}

fn ip(host: &str) -> Option<IpAddr> {
    host.trim_matches(['[', ']']).parse().ok()
}

fn this_pc(host: &str) -> bool {
    host == "localhost" || ip(host).is_some_and(|ip| ip.is_loopback())
}

fn home(host: &str) -> bool {
    this_pc(host)
        || host.ends_with(".local")
        || match ip(host) {
            Some(IpAddr::V4(ip)) => ip.is_private() || ip.is_link_local(),
            Some(IpAddr::V6(ip)) => ip.is_unique_local() || ip.is_unicast_link_local(),
            None => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join(typed: &str) -> Result<String, Fault> {
        Address::read(typed).map(|address| address.join("models"))
    }

    #[test]
    fn what_people_type_becomes_an_address() {
        for (typed, full) in [
            ("localhost:11434", "http://localhost:11434/v1/models"),
            (
                " http://127.0.0.1:1234/ ",
                "http://127.0.0.1:1234/v1/models",
            ),
            (
                "http://192.168.1.7:11434/v1",
                "http://192.168.1.7:11434/v1/models",
            ),
            (
                "ai.example.com/api/v1/",
                "https://ai.example.com/api/v1/models",
            ),
            ("[::1]:8080", "http://[::1]:8080/v1/models"),
        ] {
            assert_eq!(join(typed).as_deref(), Ok(full), "{typed}");
        }
        assert!(Address::read("localhost:1").unwrap().on_this_pc);
        assert!(!Address::read("192.168.1.7:1").unwrap().on_this_pc);
    }

    #[test]
    fn a_key_never_travels_in_the_open() {
        assert_eq!(join("http://ai.example.com/v1"), Err(Fault::NotSecure));
        assert_eq!(join("http://8.8.8.8"), Err(Fault::NotSecure));
        // Not this PC, whatever it starts with.
        assert_eq!(join("http://localhost.example.com"), Err(Fault::NotSecure));
        assert_eq!(join("http://127.0.0.1.example.com"), Err(Fault::NotSecure));
        for typed in [
            "",
            "ftp://localhost",
            "https://me:secret@example.com",
            "https://a.b/?k=1",
            "http://",
            "/",
        ] {
            assert_eq!(join(typed), Err(Fault::BadAddress), "{typed}");
        }
    }
}
