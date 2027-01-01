//! Which server an address signs in to.
//!
//! An address at a well-known provider only ever uses that provider's own
//! server. So a mistake elsewhere cannot hand its password to another one.

use crate::filter::under;

/// Why there is no server to sign in to. Each message can be shown to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum HostError {
    /// Not a well-known provider, and no server was given.
    #[error(
        "JobHelm does not know the mail server for this address. Choose \"Another provider\" and enter it by hand. Your mail provider's help pages list it as the IMAP server."
    )]
    Unknown,
    /// The given server belongs to someone else.
    #[error(
        "That mail server does not belong to the provider of this address, so JobHelm did not send it your password. Leave the server name empty, and JobHelm uses the right one."
    )]
    NotTheirs,
    /// Microsoft only accepts its own sign-in page.
    #[error(
        "Microsoft no longer accepts app passwords for Outlook and Hotmail addresses, so JobHelm cannot connect them yet. You can still add and move applications yourself."
    )]
    Microsoft,
}

struct Provider {
    /// What comes after the @ in its addresses.
    addresses: &'static [&'static str],
    /// Its IMAP server.
    host: &'static str,
    /// The domains that its servers are under.
    servers: &'static [&'static str],
}

const PROVIDERS: &[Provider] = &[
    Provider {
        addresses: &["gmail.com", "googlemail.com"],
        host: "imap.gmail.com",
        servers: &["gmail.com", "googlemail.com"],
    },
    Provider {
        addresses: &["icloud.com", "me.com", "mac.com"],
        host: "imap.mail.me.com",
        servers: &["me.com", "icloud.com"],
    },
    Provider {
        // Yahoo Japan is another company, with a server of its own.
        addresses: &[
            "yahoo.com",
            "yahoo.ca",
            "yahoo.co.id",
            "yahoo.co.in",
            "yahoo.co.uk",
            "yahoo.com.ar",
            "yahoo.com.au",
            "yahoo.com.br",
            "yahoo.com.mx",
            "yahoo.com.ph",
            "yahoo.com.sg",
            "yahoo.de",
            "yahoo.es",
            "yahoo.fr",
            "yahoo.ie",
            "yahoo.in",
            "yahoo.it",
            "ymail.com",
            "rocketmail.com",
        ],
        host: "imap.mail.yahoo.com",
        servers: &["yahoo.com"],
    },
    Provider {
        addresses: &["aol.com"],
        host: "imap.aol.com",
        servers: &["aol.com"],
    },
    Provider {
        addresses: &["fastmail.com", "fastmail.fm"],
        host: "imap.fastmail.com",
        servers: &["fastmail.com"],
    },
    Provider {
        addresses: &["zoho.com", "zohomail.com"],
        host: "imap.zoho.com",
        // Accounts live in the region where they were opened.
        servers: &["zoho.com", "zoho.eu", "zoho.in", "zoho.com.au"],
    },
    Provider {
        addresses: &["gmx.com"],
        host: "imap.gmx.com",
        servers: &["gmx.com", "gmx.net"],
    },
    Provider {
        addresses: &["gmx.de", "gmx.net", "gmx.at", "gmx.ch"],
        host: "imap.gmx.net",
        servers: &["gmx.com", "gmx.net"],
    },
    Provider {
        addresses: &["web.de"],
        host: "imap.web.de",
        servers: &["web.de"],
    },
];

const MICROSOFT: &[&str] = &[
    "outlook.com",
    "hotmail.com",
    "hotmail.co.uk",
    "live.com",
    "msn.com",
];

/// The IMAP server for an address: the one given, or that of a well-known
/// provider when `given` is empty.
pub fn choose_host(address: &str, given: &str) -> Result<String, HostError> {
    let domain = address
        .trim()
        .rsplit_once('@')
        .map_or_default(|(_, domain)| domain.to_lowercase());
    if MICROSOFT.contains(&domain.as_str()) {
        return Err(HostError::Microsoft);
    }
    let given = given.trim();
    let provider = PROVIDERS
        .iter()
        .find(|provider| provider.addresses.contains(&domain.as_str()));
    match provider {
        Some(provider) if given.is_empty() => Ok(provider.host.to_owned()),
        Some(provider) if !under(&given.to_lowercase(), provider.servers) => {
            Err(HostError::NotTheirs)
        }
        None if given.is_empty() => Err(HostError::Unknown),
        _ => Ok(given.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn well_known_servers_are_found() {
        for (address, host) in [
            ("Ana@Gmail.com ", Ok("imap.gmail.com")),
            ("ana@icloud.com", Ok("imap.mail.me.com")),
            ("ana@yahoo.co.uk", Ok("imap.mail.yahoo.com")),
            ("ana@yahoo.co.in", Ok("imap.mail.yahoo.com")),
            ("ana@maplewood.example", Err(HostError::Unknown)),
            ("ana@gmail.com.maplewood.example", Err(HostError::Unknown)),
            ("gmail.com", Err(HostError::Unknown)),
        ] {
            assert_eq!(choose_host(address, " "), host.map(str::to_owned));
        }
    }

    #[test]
    fn a_password_only_goes_to_the_provider_of_its_address() {
        for (address, given) in [
            ("ana@gmail.com", "imap.work.example"),
            ("ana@gmail.com", "imap.gmail.com.work.example"),
            ("ana@gmail.com", "notgmail.com"),
            ("ana@gmail.com", "127.0.0.1"),
            ("ANA@ICLOUD.COM", "imap.gmail.com"),
        ] {
            assert_eq!(choose_host(address, given), Err(HostError::NotTheirs));
        }
        for given in ["", "imap.work.example", "outlook.office365.com"] {
            let refused = choose_host("ana@hotmail.com", given);
            assert_eq!(refused, Err(HostError::Microsoft));
        }
        for (address, given) in [
            ("ana@gmail.com", "IMAP.Gmail.com"),
            ("ana@gmail.com", "imap.googlemail.com"),
            ("ana@zoho.com", "imap.zoho.eu"),
            ("ana@work.example", "imap.gmail.com"),
            ("ana@work.example", "mail.work.example"),
        ] {
            assert_eq!(choose_host(address, given).as_deref(), Ok(given));
        }
    }

    /// The form hides the server's name for these addresses, so each one must
    /// have a server here, or the reason why it has none.
    #[test]
    fn every_domain_the_form_recognises_has_a_server() {
        let form = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../web/src/app/mail-domains.json"
        ));
        let domains: HashMap<String, String> = serde_json::from_str(form).unwrap();
        assert!(!domains.is_empty());
        for (domain, provider) in domains {
            let found = choose_host(&format!("ana@{domain}"), "");
            if provider == "outlook" {
                assert_eq!(found, Err(HostError::Microsoft), "{domain}");
            } else {
                assert!(found.is_ok(), "{domain}");
            }
        }
    }
}
