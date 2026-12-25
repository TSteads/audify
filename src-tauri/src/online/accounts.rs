//! The connected accounts: app registrations, tokens and signed requests.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::oauth::{self, Client, RefreshError, Tokens};
use super::{http, secrets, soundcloud, spotify, youtube, RemoteList, Service};
use crate::db::{now_ms, Db};
use crate::error::{Error, Result};

/// A client ID built into the app, set when building an official release.
fn built_in(service: Service) -> Option<&'static str> {
    match service {
        Service::Spotify => option_env!("AUDIFY_SPOTIFY_CLIENT_ID"),
        // These also need a secret, which must not be put in an app.
        Service::Soundcloud | Service::Youtube => None,
    }
    .filter(|id| !id.is_empty())
}

/// The part that is only ever stored encrypted.
#[derive(Default, Serialize, Deserialize)]
struct Sealed {
    secret: Option<String>,
    access: Option<String>,
    refresh: Option<String>,
    expires_at: i64,
}

#[derive(Default)]
struct Record {
    client_id: String,
    sealed: Sealed,
    name: Option<String>,
    url: Option<String>,
    image_url: Option<String>,
}

/// What the interface may know about an account.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub service: Service,
    pub name: &'static str,
    /// An app registration is known, so signing in is possible.
    pub ready: bool,
    pub built_in: bool,
    pub client_id: String,
    pub needs_secret: bool,
    pub redirect_uri: String,
    pub connecting: bool,
    pub connected: bool,
    pub user: Option<String>,
    pub user_url: Option<String>,
    pub image_url: Option<String>,
}

pub struct Profile {
    pub name: String,
    pub url: Option<String>,
    pub image_url: Option<String>,
}

pub struct Accounts {
    db: Arc<Db>,
    /// The sign-in that is waiting for the browser, if any.
    connecting: Mutex<Option<(Service, Arc<AtomicBool>)>>,
    /// Refresh tokens can only be used once, so renewing happens one at a time.
    renewing: Mutex<()>,
}

impl Accounts {
    pub fn new(db: Arc<Db>) -> Self {
        Self { db, connecting: Mutex::new(None), renewing: Mutex::new(()) }
    }

    fn load(&self, service: Service) -> Result<Record> {
        let row = self
            .db
            .lock()
            .query_row(
                "SELECT client_id, sealed, name, url, image_url FROM accounts WHERE service = ?",
                [service.key()],
                |r| {
                    Ok((
                        Record {
                            client_id: r.get(0)?,
                            sealed: Sealed::default(),
                            name: r.get(2)?,
                            url: r.get(3)?,
                            image_url: r.get(4)?,
                        },
                        r.get::<_, Vec<u8>>(1)?,
                    ))
                },
            )
            .optional()?;
        let Some((mut record, sealed)) = row else { return Ok(Record::default()) };
        // Copied to another PC or user, the details cannot be read: sign in again.
        match secrets::decrypt(&sealed) {
            Ok(data) => record.sealed = serde_json::from_slice(&data).unwrap_or_default(),
            Err(error) => log::warn!("{}: {error}", service.key()),
        }
        Ok(record)
    }

    fn save(&self, service: Service, record: &Record) -> Result<()> {
        let sealed = secrets::encrypt(&serde_json::to_vec(&record.sealed)?)?;
        self.db.lock().execute(
            "INSERT OR REPLACE INTO accounts (service, client_id, sealed, name, url, image_url)
             VALUES (?, ?, ?, ?, ?, ?)",
            params![
                service.key(),
                record.client_id,
                sealed,
                record.name,
                record.url,
                record.image_url
            ],
        )?;
        Ok(())
    }

    fn client(service: Service, record: &Record) -> Option<Client> {
        if !record.client_id.is_empty() {
            let secret = record.sealed.secret.clone();
            if service.needs_secret() && secret.is_none() {
                return None;
            }
            return Some(Client { id: record.client_id.clone(), secret });
        }
        built_in(service).map(|id| Client { id: id.into(), secret: None })
    }

    pub fn view(&self, service: Service) -> Result<AccountView> {
        let record = self.load(service)?;
        Ok(AccountView {
            service,
            name: service.name(),
            ready: Self::client(service, &record).is_some(),
            built_in: record.client_id.is_empty() && built_in(service).is_some(),
            needs_secret: service.needs_secret(),
            redirect_uri: oauth::redirect_uri(oauth::PORT),
            connecting: self.connecting.lock().as_ref().is_some_and(|(s, _)| *s == service),
            connected: record.sealed.access.is_some(),
            client_id: record.client_id,
            user: record.name,
            user_url: record.url,
            image_url: record.image_url,
        })
    }

    pub fn views(&self) -> Result<Vec<AccountView>> {
        Service::ALL.into_iter().map(|s| self.view(s)).collect()
    }

    pub fn is_connected(&self, service: Service) -> bool {
        self.load(service).is_ok_and(|r| r.sealed.access.is_some())
    }

    /// Stores the app registration the user made at the service.
    pub fn configure(&self, service: Service, id: &str, secret: Option<&str>) -> Result<()> {
        let id = id.trim();
        let secret = secret.map(str::trim).filter(|s| !s.is_empty());
        if id.is_empty() {
            return Err(Error::msg("Please enter the client ID"));
        }
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) {
            return Err(Error::msg("That does not look like a client ID"));
        }
        if service.needs_secret() && secret.is_none() {
            return Err(Error::msg("Please enter the client secret as well"));
        }
        self.save(
            service,
            &Record {
                client_id: id.into(),
                sealed: Sealed { secret: secret.map(String::from), ..Default::default() },
                ..Default::default()
            },
        )
    }

    /// Signs in through the browser. Blocks until that is finished.
    pub fn connect(
        &self,
        service: Service,
        open_browser: &dyn Fn(&str) -> Result<()>,
        changed: &dyn Fn(),
    ) -> Result<()> {
        let mut record = self.load(service)?;
        let client = Self::client(service, &record)
            .ok_or_else(|| Error::msg(format!("{} has not been set up yet", service.name())))?;
        let cancel = Arc::new(AtomicBool::new(false));
        if let Some((_, earlier)) = self.connecting.lock().replace((service, cancel.clone())) {
            earlier.store(true, Ordering::Release);
        }
        changed();
        let result = oauth::sign_in(service, &client, &cancel, open_browser);
        {
            let mut connecting = self.connecting.lock();
            if connecting.as_ref().is_some_and(|(_, flag)| Arc::ptr_eq(flag, &cancel)) {
                *connecting = None;
            }
        }
        store_tokens(&mut record, result?);
        self.save(service, &record)?;

        let profile = match service {
            Service::Spotify => spotify::profile(self),
            Service::Soundcloud => soundcloud::profile(self),
            Service::Youtube => youtube::profile(self),
        };
        match profile {
            Ok(profile) => {
                let mut record = self.load(service)?;
                record.name = Some(profile.name);
                record.url = profile.url;
                record.image_url = profile.image_url;
                self.save(service, &record)
            }
            Err(error) => {
                // A sign-in that cannot be used is worse than none.
                self.forget(service)?;
                Err(error)
            }
        }
    }

    pub fn cancel_connecting(&self) {
        if let Some((_, cancel)) = self.connecting.lock().as_ref() {
            cancel.store(true, Ordering::Release);
        }
    }

    /// Ends the connection. Returns false when the service could not be told,
    /// in which case the user can still withdraw access on its website.
    pub fn disconnect(&self, service: Service) -> Result<bool> {
        let revoked = match service {
            // Spotify offers no way to do this for the user.
            Service::Spotify => false,
            Service::Soundcloud => self
                .token(service)
                .and_then(|token| {
                    http::post_empty(
                        "https://api.soundcloud.com/disconnect",
                        &format!("OAuth {token}"),
                    )
                })
                .is_ok_and(|answer| answer.status.is_success()),
            // Withdrawing the refresh token ends everything given with it.
            Service::Youtube => self
                .load(service)
                .and_then(|record| {
                    let token = record.sealed.refresh.or(record.sealed.access).unwrap_or_default();
                    http::post_form("https://oauth2.googleapis.com/revoke", &[("token", &token)])
                })
                .is_ok_and(|answer| answer.status.is_success()),
        };
        self.forget(service)?;
        Ok(revoked)
    }

    /// Deletes the sign-in but keeps the app registration.
    fn forget(&self, service: Service) -> Result<()> {
        let record = self.load(service)?;
        self.save(
            service,
            &Record {
                client_id: record.client_id,
                sealed: Sealed { secret: record.sealed.secret, ..Default::default() },
                ..Default::default()
            },
        )
    }

    fn token(&self, service: Service) -> Result<String> {
        let _guard = self.renewing.lock();
        let record = self.load(service)?;
        let Some(access) = record.sealed.access.clone() else {
            return Err(Error::msg(format!("Please connect {} first", service.name())));
        };
        if record.sealed.expires_at > now_ms() + 60_000 {
            return Ok(access);
        }
        self.renew(service, record)
    }

    fn renew(&self, service: Service, mut record: Record) -> Result<String> {
        let again =
            || Error::msg(format!("Your {} sign-in has expired. Please connect again.", service.name()));
        let (Some(client), Some(refresh)) =
            (Self::client(service, &record), record.sealed.refresh.clone())
        else {
            self.forget(service)?;
            return Err(again());
        };
        match oauth::refresh(service, &client, &refresh) {
            Ok(tokens) => {
                let access = tokens.access.clone();
                store_tokens(&mut record, tokens);
                self.save(service, &record)?;
                Ok(access)
            }
            Err(RefreshError::Expired) => {
                self.forget(service)?;
                Err(again())
            }
            Err(RefreshError::Other(error)) => Err(error),
        }
    }

    /// Fetches from a service's API, renewing the sign-in when needed.
    pub fn get(&self, service: Service, url: &str, stop: &dyn Fn() -> bool) -> Result<Value> {
        let scheme = match service {
            Service::Spotify | Service::Youtube => "Bearer",
            Service::Soundcloud => "OAuth",
        };
        let token = self.token(service)?;
        let mut answer = http::get(url, Some(&format!("{scheme} {token}")), stop)?;
        if answer.status.as_u16() == 401 {
            let token = {
                let _guard = self.renewing.lock();
                let record = self.load(service)?;
                match &record.sealed.access {
                    // Another request has renewed it in the meantime.
                    Some(access) if *access != token => access.clone(),
                    _ => self.renew(service, record)?,
                }
            };
            answer = http::get(url, Some(&format!("{scheme} {token}")), stop)?;
        }
        if answer.status.is_success() {
            return Ok(answer.body);
        }
        log::warn!("{} answered {}", service.key(), answer.status);
        Err(Error::msg(match answer.status.as_u16() {
            401 => format!("{} did not accept the sign-in. Please connect again.", service.name()),
            403 => format!(
                "{} does not allow this for your account. {}",
                service.name(),
                match service {
                    Service::Spotify =>
                        "The owner of the client ID needs Spotify Premium, and other people have to be \
                         added under User Management in the Spotify dashboard.",
                    Service::Soundcloud => "The owner may have made it private.",
                    Service::Youtube => match youtube::reason(&answer.body) {
                        Some("quotaExceeded" | "dailyLimitExceeded" | "rateLimitExceeded") =>
                            "Your key has reached its limit for today. Please try again tomorrow.",
                        Some("accessNotConfigured") =>
                            "Please turn on the YouTube Data API v3 for your Google project.",
                        _ => "Please connect again and allow Audify to view your YouTube account.",
                    },
                }
            ),
            404 => format!(
                "{} does not share this. It may be private, deleted, or made by {} itself.",
                service.name(),
                service.name()
            ),
            status => format!("{} answered with error {status}", service.name()),
        }))
    }

    pub fn lists(&self, service: Service) -> Result<Vec<RemoteList>> {
        match service {
            Service::Spotify => spotify::lists(self),
            Service::Soundcloud => soundcloud::lists(self),
            Service::Youtube => youtube::lists(self),
        }
    }
}

fn store_tokens(record: &mut Record, tokens: Tokens) {
    record.sealed.access = Some(tokens.access);
    record.sealed.refresh = tokens.refresh;
    record.sealed.expires_at = tokens.expires_at;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registrations_are_checked_and_stored_encrypted() {
        let db = Arc::new(Db::in_memory());
        let accounts = Accounts::new(db.clone());
        assert!(!accounts.view(Service::Soundcloud).unwrap().ready);
        assert!(accounts.configure(Service::Soundcloud, "abc", None).is_err());
        assert!(accounts.configure(Service::Spotify, "not an id!", None).is_err());
        accounts.configure(Service::Youtube, "1-a_b.apps.googleusercontent.com", Some("s")).unwrap();
        accounts.configure(Service::Soundcloud, " abc ", Some("very-secret")).unwrap();
        let view = accounts.view(Service::Soundcloud).unwrap();
        assert!(view.ready && !view.connected);
        assert_eq!(view.client_id, "abc");
        let sealed: Vec<u8> =
            db.lock().query_row("SELECT sealed FROM accounts WHERE service = 'soundcloud'", [], |r| r.get(0)).unwrap();
        assert!(!sealed.windows(11).any(|w| w == b"very-secret"));
        assert!(accounts.get(Service::Soundcloud, "https://x", &|| false).is_err());
    }
}
